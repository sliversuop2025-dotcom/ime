//! 自己从按键串里切音节的后端（雾凇 + Songyan）下的全拼候选。
//! 和九宫格一样，每个候选带着自己的拼音，选词按它消耗按键。

use std::collections::HashSet;

use super::{
    COMMON_WEIGHT, Candidate, ENGLISH_COMPLETIONS, ENGLISH_TOKENS, Engine, MIXED_COMPLETIONS, MIXED_KEYS, PAIR_READY,
    PERSONAL_CAP, PERSONAL_WEIGHT, Ranking, has_context, pairs,
};
use crate::lattice::Hit;
use crate::segment::Unit;
use crate::sounds;

/// 整句最多列几条。
const SENTENCES: usize = 5;
/// 几个字母以上的英文单词才往前提，再短的多半是简拼。
const ENGLISH_LETTERS: usize = 3;
/// 带简拼的首选平均每个音节低于这个分，就是硬凑的中文（pytest -> 培养特色体）。
const FORCED: f32 = -9.0;

/// 切分里每个音节结束在第几个字母。
fn boundaries(units: &[Unit], keys: &str, sounds: u32, out: &mut HashSet<usize>) {
    let lengths = sounds::lengths(units, keys, sounds).unwrap_or_else(|| units.iter().map(|u| u.text.len()).collect());
    let mut at = 0;
    for n in lengths {
        at += n;
        out.insert(at);
    }
}

impl Engine {
    pub(super) fn refresh_keys(&mut self) {
        let context = self.full_context();
        let lattice = self.decode(&context);
        let segs = self.segmenter.segment(&self.keys);
        let best: Vec<Unit> = lattice.sentences.first().map(|h| h.units.clone()).unwrap_or_default();
        // 预编辑和纠错按切分器的读法走；解码器可能把末尾音节当成没打完的另一个音节。
        self.units = segs.first().cloned().unwrap_or_else(|| best.clone());
        // 模糊音打出来的可能不是合法音节（fong），切分器拼不全，以解码器的为准。
        let whole = |units: &[Unit]| !units.is_empty() && units.iter().all(|u| u.kind == 'f');
        if self.sounds != 0 && whole(&best) && !whole(&self.units) {
            self.units = best.clone();
        }

        let mut out: Vec<(Candidate, Vec<Unit>)> = Vec::new();
        if self.units.is_empty() {
            // 切不出拼音时多半在打英文：原文在前，后面是补全。
            out.push((Candidate { text: self.keys.clone(), units: 0, source: "raw", keys: 0 }, Vec::new()));
            if self.chosen.is_empty() && self.keys.len() >= 2 {
                let typed = self.keys.clone();
                let words = self.english_words(&context, &typed, ENGLISH_COMPLETIONS, ENGLISH_TOKENS);
                out.extend(words.into_iter().map(|text| (Candidate { text, units: 0, source: "en", keys: 0 }, Vec::new())));
            }
            (self.candidates, self.spellings) = out.into_iter().unzip();
            self.apply_corrections();
            self.suggest_fix();
            return;
        }
        let units = self.units.clone();

        // 1. 个人记录，规则和 Feather 后端一致。
        let prev2: String = context.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
        let mut learned = self.history.lookup_ranked(&units, &prev2);
        learned.extend(self.history.lookup_prefix(&units, 6));
        let previous = self.previous_word();
        let follows = |text: &str| previous.as_deref().is_some_and(|p| self.history.pair_weight(p, text) >= PAIR_READY);
        learned.sort_by_key(|(e, _)| !follows(&e.text));
        let fresh = !has_context(&context);
        let single = units.len() == 1 && units[0].kind == 'f';
        let mut ranking = Ranking::new(&context, COMMON_WEIGHT);
        let mut contested: Vec<(String, bool)> = Vec::new();
        for (e, w) in &learned {
            let chars = e.text.chars().count();
            let ready = (chars >= 2 && follows(&e.text))
                || (chars >= 3 && *w >= 0.9)
                || ((chars == 2 || (chars == 1 && single)) && e.count >= 2 && *w >= 1.5);
            let entry_units = pairs(&units[..chars.min(units.len())]);
            if chars > units.len() || !self.model.text_matches(&e.text, &entry_units) {
                continue;
            }
            if chars == units.len() {
                let bonus = (PERSONAL_WEIGHT * (*w as f32).ln_1p()).min(PERSONAL_CAP);
                ranking.personal.entry(e.text.clone()).or_insert(bonus);
            }
            let pinned = fresh || chars >= 3 || follows(&e.text) || e.prev2 == prev2;
            if ready && pinned {
                if !out.iter().any(|(c, _)| c.text == e.text) {
                    out.push((Candidate { text: e.text.clone(), units: chars, source: "user", keys: 0 }, units[..chars].to_vec()));
                }
            } else if chars == units.len() && !contested.iter().any(|(t, _)| *t == e.text) {
                contested.push((e.text.clone(), ready));
            }
        }

        // 2. 整句。顺序就是解码器的打分顺序，个人选过的再加分。
        // 已经在个人词表里的，搜索时加过分了。
        let user_words = &self.user_words;
        let personal = |h: &Hit| {
            let extra = ranking.personal.get(&h.text).filter(|_| !user_words.contains(&h.text));
            h.score + extra.copied().unwrap_or(0.0)
        };
        let mut sentences: Vec<&Hit> = lattice.sentences.iter().collect();
        sentences.sort_by(|a, b| personal(b).total_cmp(&personal(a)));
        for hit in sentences.into_iter().take(SENTENCES) {
            if !out.iter().any(|(c, _)| c.text == hit.text) {
                let source = if ranking.personal.contains_key(&hit.text) { "user" } else { "sentence" };
                out.push((Candidate { text: hit.text.clone(), units: hit.units.len(), source, keys: hit.keys }, hit.units.clone()));
            }
        }
        for (text, _) in contested.iter().filter(|(_, ready)| *ready) {
            if !out.iter().any(|(c, _)| c.text == *text) {
                out.push((Candidate { text: text.clone(), units: units.len(), source: "user", keys: 0 }, units.clone()));
            }
        }
        // 这串字母也可能是英文：原文和补全排在整句后面。前面没有汉字候选时不加。
        if !out.is_empty()
            && self.chosen.is_empty()
            && MIXED_KEYS.contains(&self.keys.len())
            && self.keys.bytes().all(|b| b.is_ascii_alphabetic())
        {
            let typed = self.keys.clone();
            let words = self.english_words(&context, &typed, MIXED_COMPLETIONS, 1);
            out.push((Candidate { text: typed, units: 0, source: "raw", keys: 0 }, Vec::new()));
            out.extend(words.into_iter().map(|text| (Candidate { text, units: 0, source: "en", keys: 0 }, Vec::new())));
        }

        // 3. 开头的词和单字。只给停在音节边界上的，免得把打全的 ni 当成只打了 n。
        let letters = self.keys.replace('\'', "");
        let mut ends = HashSet::new();
        for seg in segs.iter().chain(std::iter::once(&best)) {
            boundaries(seg, &letters, self.sounds, &mut ends);
        }
        let mut words: Vec<(Candidate, Vec<Unit>)> = Vec::new();
        let mut chars: Vec<(Candidate, Vec<Unit>)> = Vec::new();
        for hit in &lattice.openings {
            if !ends.contains(&hit.keys) || hit.text.chars().count() != hit.units.len() {
                continue;
            }
            let (target, source) = if hit.units.len() >= 2 { (&mut words, "word") } else { (&mut chars, "char") };
            target.push((Candidate { text: hit.text.clone(), units: hit.units.len(), source, keys: hit.keys }, hit.units.clone()));
        }
        // 个人记录里的短词和单字插到同类前面，单字不越过模型首选。
        for (e, w) in learned.iter().filter(|(e, _)| e.text.chars().count() <= units.len()) {
            let n = e.text.chars().count();
            if n == units.len() && out.iter().any(|(c, _)| c.text == e.text) {
                continue;
            }
            let target = if n >= 2 { &mut words } else { &mut chars };
            if *w >= 1.0 && !target.iter().any(|(c, _)| c.text == e.text) && n < units.len() {
                let at = if n >= 2 { 0 } else { 1.min(target.len()) };
                target.insert(at, (Candidate { text: e.text.clone(), units: n, source: "user", keys: 0 }, units[..n].to_vec()));
            }
        }
        for (candidate, spelled) in words.into_iter().chain(chars) {
            if !out.iter().any(|(o, _)| o.text == candidate.text && o.units == candidate.units) {
                out.push((candidate, spelled));
            }
        }
        if out.is_empty() {
            out.push((Candidate { text: self.keys.clone(), units: 0, source: "raw", keys: 0 }, Vec::new()));
        }
        (self.candidates, self.spellings) = out.into_iter().unzip();
        self.prefer_common_chars();
        self.apply_corrections();
        self.suggest_fix();
        let forced = lattice.sentences.first().is_some_and(|h| h.score < FORCED * h.units.len() as f32);
        self.promote_english(&best, forced);
    }

    /// 打的像英文，而中文要靠简拼才凑得出来时，把原文提前。
    /// `best` 是解码器首选的读法，`forced` 表示它是硬凑的。
    fn promote_english(&mut self, best: &[Unit], forced: bool) {
        if !self.chosen.is_empty() || self.keys.len() < ENGLISH_LETTERS {
            return;
        }
        let known = self.model.is_english(&self.keys);
        // 词表里没有的只看中文是不是硬凑的。也可能是打错了，前两位有纠错时让给纠错。
        if !known && (!forced || self.candidates.iter().take(2).any(|c| c.source == "fix")) {
            return;
        }
        let Some((_, head)) = best.split_last() else { return };
        // 只有末尾没打完时，多半是中文刚打到一半（bug -> 不过），放第二个。
        let target = if known && head.iter().any(|u| u.kind != 'f') {
            0
        } else if best.iter().any(|u| u.kind != 'f') {
            1
        } else {
            return;
        };
        if let Some(at) = self.candidates.iter().position(|c| c.source == "raw").filter(|&at| at > target) {
            let raw = self.candidates.remove(at);
            self.candidates.insert(target, raw);
            let spelled = self.spellings.remove(at);
            self.spellings.insert(target, spelled);
        }
    }
}
