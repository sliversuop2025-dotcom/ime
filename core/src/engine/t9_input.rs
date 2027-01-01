//! 九宫格输入。按键串里字母是用户选定的读音，数字 2-9 待定，`'` 是音节边界，
//! 音节怎么切、每个数字是哪个字母由语言模型在读音约束下决定。
//! 同时提供移动端按序号选词的接口。

use super::{Candidate, Engine, Key, KeyResult, PAIR_READY};
use crate::history::{Entry, unit_key};
use crate::lattice::Hit;
use crate::segment::Unit;
use crate::t9::{Pattern, to_digits};

/// 再长的输入不再接收数字。
const MAX_KEYS: usize = 48;
const MAX_SYLLABLES: usize = 16;

/// 一个候选和它对应的拼音。
type Spelled = (Candidate, Vec<Unit>);

fn spelling(units: &[Unit]) -> String {
    units.iter().map(|u| u.text.as_str()).collect()
}

fn add(out: &mut Vec<Spelled>, text: &str, units: &[Unit], source: &'static str) {
    if !out.iter().any(|(c, _)| c.text == text) {
        out.push((Candidate { text: text.to_string(), units: units.len(), source, keys: 0 }, units.to_vec()));
    }
}

impl Engine {
    pub fn t9(&self) -> bool {
        self.t9
    }

    /// 切换九宫格。切换时放弃正在输入的内容。
    pub fn set_t9(&mut self, on: bool) {
        if self.t9 == on {
            return;
        }
        self.reset();
        self.t9 = on;
        self.model.reset_cache();
    }

    pub fn set_learning(&mut self, on: bool) {
        self.options.learning = on;
    }

    /// 当前全部候选，不分页。
    pub fn all_candidates(&self) -> &[Candidate] {
        &self.candidates
    }

    /// 九宫格里开头还没确定的那个音节有哪些读法。
    pub fn syllables(&self) -> &[String] {
        &self.syllables
    }

    /// 按 `all_candidates` 里的序号选词。
    pub fn select_index(&mut self, index: usize) -> KeyResult {
        self.flush();
        self.typing.other_key(self.composing());
        let commit = self.select_at(index);
        self.finish_with(true, commit)
    }

    /// 选用户在屏幕上点到的词。点的时候可能还是草稿，之后顺序变了，所以认文字，`index` 只用来分清同样的字。
    /// 现在的候选里和草稿里都没有这个词时什么也不选。
    pub fn select_shown(&mut self, index: usize, text: &str) -> KeyResult {
        self.flush();
        let place = |list: &mut dyn Iterator<Item = &Candidate>| {
            let same: Vec<usize> = list.enumerate().filter(|(_, c)| c.text == text).map(|(i, _)| i).collect();
            same.iter().copied().find(|&i| i == index).or(same.first().copied())
        };
        if let Some(at) = place(&mut self.candidates.iter()) {
            return self.select_index(at);
        }
        let Some(at) = place(&mut self.draft.iter().map(|(c, _)| c)) else {
            return self.finish_with(true, None);
        };
        // 放到末尾再选，记录里看得出它不是现在的首选。
        let (candidate, units) = self.draft.swap_remove(at);
        self.candidates.push(candidate);
        self.spellings.push(units);
        self.select_index(self.candidates.len() - 1)
    }

    /// 把开头还没确定的数字认作这个读法。
    pub fn pick_syllable(&mut self, syllable: &str) -> KeyResult {
        self.draft.clear();
        let at = self.first_digit();
        let end = at.map(|at| at + syllable.len());
        if let (Some(at), Some(end)) = (at, end) {
            if self.t9 && self.keys.get(at..end).is_some_and(|d| d == to_digits(syllable)) {
                let rest = self.keys[end..].trim_start_matches('\'');
                self.keys = format!("{}{syllable}'{rest}", &self.keys[..at]);
                self.refresh();
            }
        }
        self.flush();
        self.finish_with(true, None)
    }

    fn first_digit(&self) -> Option<usize> {
        self.keys.bytes().position(|b| b.is_ascii_digit())
    }

    /// 九宫格下和全拼不同的按键；返回 None 的按通常方式处理。
    pub(super) fn t9_key(&mut self, key: &Key) -> Option<KeyResult> {
        let mut commit = None;
        match key {
            Key::Char(c @ '2'..='9') => {
                if self.keys.len() < MAX_KEYS {
                    self.keys.push(*c);
                    self.refresh();
                }
            }
            Key::Char('1' | '\'') if self.composing() => {
                if !self.keys.is_empty() && !self.keys.ends_with('\'') {
                    self.keys.push('\'');
                    self.refresh();
                }
            }
            Key::Char('0') if self.composing() => {}
            Key::Backspace if self.composing() => self.t9_backspace(),
            Key::Enter if self.composing() => {
                // “确定”上屏当前显示的拼音。
                let chosen: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect();
                let text = chosen + &spelling(&self.units);
                self.finish(text.clone(), Vec::new(), "enter", false);
                commit = Some(text);
                self.reset();
            }
            Key::DeleteCandidate if self.composing() => {
                if let Some(index) = self.index_in_row(self.highlight) {
                    let text = self.candidates[index].text.clone();
                    let units = self.spellings.get(index).cloned().unwrap_or_default();
                    self.history.delete(&units, &text);
                    let key = self.habit_key(&self.keys);
                    self.history.forget_inputs(&key, &unit_key(&units), &text);
                    self.log_forget(&key, &text, &unit_key(&units));
                    self.refresh();
                }
            }
            _ => return None,
        }
        Some(self.finish_with(true, commit))
    }

    fn t9_backspace(&mut self) {
        if self.keys.is_empty() {
            // 撤回上一次选词，按键退回数字。
            self.picks.pop();
            self.raw_parts.pop();
            if let Some((_, units)) = self.chosen.pop() {
                self.keys = to_digits(&spelling(&units));
            }
        } else if self.keys.strip_suffix('\'').is_some_and(|k| k.ends_with(|c: char| c.is_ascii_alphabetic())) {
            // 刚选定的读法退回数字。
            let locked = &self.keys[..self.keys.len() - 1];
            let start = locked.rfind(|c: char| !c.is_ascii_alphabetic()).map_or(0, |i| i + 1);
            self.keys = format!("{}{}", &locked[..start], to_digits(&locked[start..]));
        } else {
            self.keys.pop();
        }
        self.refresh();
    }

    /// 左栏的读法：完整音节在前（长的优先），然后是单个声母。
    fn syllable_options(&self) -> Vec<String> {
        let Some(at) = self.first_digit() else { return Vec::new() };
        let segment = self.keys[at..].split('\'').next().unwrap_or_default();
        let pattern = Pattern::new(segment);
        let mut full: Vec<&str> = Vec::new();
        let mut letters: Vec<&str> = Vec::new();
        for unit in self.model.units() {
            let (kind, text) = unit.split_at(unit.len().min(2));
            if pattern.matches(0, text).is_none() {
                continue;
            }
            // ng、hm 这类叹词不放进左栏。
            if kind == "f:" && text.len() > 1 && text.contains(|c| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'v')) {
                full.push(text);
            }
            if text.len() == 1 && (segment.len() == 1 || !matches!(text, "a" | "e" | "o")) {
                letters.push(text);
            }
        }
        full.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
        letters.sort_unstable();
        letters.dedup();
        full.into_iter().chain(letters).take(MAX_SYLLABLES).map(str::to_string).collect()
    }

    /// 个人记录里能用开头若干按键打出来的词。
    fn learned_by_keys(&self) -> Vec<(Entry, f64, Vec<Unit>)> {
        let pattern = Pattern::new(&self.keys);
        self.history.scan(|entry| {
            let mut at = pattern.skip(0);
            let mut units = Vec::new();
            for part in entry.key.split(' ') {
                let syllable = part.trim_end_matches('*');
                at = pattern.skip(pattern.matches(at, syllable)?);
                let kind = if part.ends_with('*') { 'p' } else { 'f' };
                units.push(Unit { kind, text: syllable.to_string() });
            }
            (entry.text.chars().count() == units.len()).then_some(units)
        })
    }

    pub(super) fn refresh_t9(&mut self) {
        self.syllables = self.syllable_options();
        let context = self.full_context();
        let lattice = self.decode(&context);
        let whole = Pattern::new(&self.keys).len();
        let best: Vec<Unit> = lattice.sentences.first().map(|h| h.units.clone()).unwrap_or_default();
        self.units = if best.is_empty() { vec![Unit { kind: 'p', text: self.keys.clone() }] } else { best.clone() };

        let mut out: Vec<Spelled> = Vec::new();
        // 1. 个人记录，规则和全拼一致。
        let previous = self.previous_word();
        let mut learned = self.learned_by_keys();
        let follows = |text: &str| previous.as_deref().is_some_and(|p| self.history.pair_weight(p, text) >= PAIR_READY);
        learned.sort_by_key(|(e, _, _)| !follows(&e.text));
        let covered = |units: &[Unit]| units.iter().map(|u| u.text.len()).sum::<usize>();
        let typed = self.keys.bytes().filter(|&b| b != b'\'').count().min(whole);
        for (entry, weight, units) in &learned {
            let chars = units.len();
            let ready = (chars >= 2 && follows(&entry.text))
                || (chars >= 3 && *weight >= 0.9)
                || (chars == 2 && entry.count >= 2 && *weight >= 1.5);
            if ready && covered(units) == typed {
                add(&mut out, &entry.text, units, "user");
            }
        }
        // 2. 整句。
        for hit in lattice.sentences.iter().take(5) {
            add(&mut out, &hit.text, &hit.units, "sentence");
        }
        // 3. 开头的词和单字：先按首选读法，再补其他读法。
        let mut words: Vec<Spelled> = Vec::new();
        let mut chars: Vec<Spelled> = Vec::new();
        for (entry, weight, units) in &learned {
            if *weight >= 1.0 && covered(units) < typed {
                let target = if units.len() >= 2 { &mut words } else { &mut chars };
                add(target, &entry.text, units, "user");
            }
        }
        let window = &best[..best.len().min(self.model.max_slots())];
        let same_reading: Vec<Hit> = self
            .model
            .first_tokens(&context, window, 24)
            .unwrap_or_default()
            .into_iter()
            .map(|s| {
                let n = s.text.chars().count();
                Hit { text: s.text, units: window[..n.min(window.len())].to_vec(), score: s.score, errors: 0, keys: 0 }
            })
            .collect();
        for hit in same_reading.iter().chain(&lattice.openings) {
            if hit.text.chars().count() != hit.units.len() {
                continue;
            }
            let (target, source) = if hit.units.len() >= 2 { (&mut words, "word") } else { (&mut chars, "char") };
            add(target, &hit.text, &hit.units, source);
        }
        for (candidate, units) in words.into_iter().chain(chars) {
            if !out.iter().any(|(c, _)| c.text == candidate.text) {
                out.push((candidate, units));
            }
        }
        if out.is_empty() {
            out.push((Candidate { text: self.keys.clone(), units: 0, source: "raw", keys: 0 }, Vec::new()));
        }
        (self.candidates, self.spellings) = out.into_iter().unzip();
        self.prefer_common_chars();
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::engine::EngineOptions;

    fn engine() -> Engine {
        let dir = std::env::var_os("PIME_MODEL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/feather/onnx"));
        let mut engine = Engine::open(&dir, None, EngineOptions::default()).unwrap();
        engine.set_t9(true);
        engine
    }

    fn press(engine: &mut Engine, keys: &str) -> KeyResult {
        let mut last = KeyResult::default();
        for c in keys.chars() {
            last = engine.handle(Key::Char(c));
        }
        last
    }

    #[test]
    fn digits_become_sentences() {
        let mut engine = engine();
        let result = press(&mut engine, "64426");
        assert_eq!(result.snapshot.preedit, "ni hao");
        assert_eq!(engine.all_candidates()[0].text, "你好");
        assert_eq!(&engine.syllables()[..4], ["mi", "ni", "m", "n"]);
        let committed = engine.handle(Key::Space);
        assert_eq!(committed.commit.as_deref(), Some("你好"));
        assert!(!engine.composing());
    }

    #[test]
    fn picking_a_syllable_and_undoing_it() {
        let mut engine = engine();
        press(&mut engine, "64426");
        let picked = engine.pick_syllable("mi");
        assert!(picked.snapshot.preedit.starts_with("mi "));
        for _ in 0..3 {
            engine.handle(Key::Backspace);
        }
        assert_eq!(engine.keys, "mi'");
        engine.handle(Key::Backspace);
        assert_eq!(engine.keys, "64");
        engine.handle(Key::Backspace);
        engine.handle(Key::Backspace);
        assert!(!engine.composing());
    }

    #[test]
    fn partial_selection_keeps_the_rest_and_learns() {
        let mut engine = engine();
        press(&mut engine, "64426");
        let index = engine.all_candidates().iter().position(|c| c.units == 1).unwrap();
        let first = engine.select_index(index);
        assert!(first.commit.is_none());
        assert_eq!(engine.keys, "426");
        let done = engine.select_index(0);
        let word = done.commit.unwrap();
        assert_eq!(word.chars().count(), 2);
        // 整词和两次分别选出的部分各记一条；两字词要选过两次才排到最前。
        assert_eq!(engine.history_len(), 3);
        engine.clear_context();
        press(&mut engine, "64426");
        let index = engine.all_candidates().iter().position(|c| c.text == word).unwrap();
        engine.select_index(index);
        engine.clear_context();
        press(&mut engine, "64426");
        assert_eq!(engine.all_candidates()[0].text, word);
        assert_eq!(engine.all_candidates()[0].source, "user");
    }

    #[test]
    fn enter_commits_the_spelling_and_punctuation_commits_first() {
        let mut engine = engine();
        press(&mut engine, "64426");
        assert_eq!(engine.handle(Key::Enter).commit.as_deref(), Some("nihao"));
        press(&mut engine, "64426");
        assert_eq!(engine.handle(Key::Char(',')).commit.as_deref(), Some("你好，"));
    }
}
