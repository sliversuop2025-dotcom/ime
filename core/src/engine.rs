//! 输入会话：按键 -> 拼音缓冲 -> 候选，以及选词、翻页、上屏和个人词频的应用。

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;

use crate::history::History;
use crate::model::Model;
use crate::segment::{Segmenter, Unit};

pub const PAGE_SIZE: usize = 9;

#[derive(Clone, Debug)]
pub struct EngineOptions {
    pub threads: usize,
    /// 是否用语言模型重排整句。按键路径上默认关闭，停顿后再算。
    pub rerank: bool,
    pub beam: usize,
    pub learning: bool,
}

impl Default for EngineOptions {
    fn default() -> Self {
        // beam 6 时，10 个音节的逐键 p95 能落到 50 ms 以内，这几句首选和 beam 8 相同。
        Self { threads: 4, rerank: false, beam: 6, learning: true }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    Space,
    Enter,
    Escape,
    PageDown,
    PageUp,
    Left,
    Right,
    DeleteCandidate,
    ToggleLearning,
}

#[derive(Clone, Debug, Default)]
pub struct Candidate {
    pub text: String,
    /// 这个候选对应的拼音单位数。
    pub units: usize,
    pub source: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// 显示用的拼音，音节之间加空格。
    pub preedit: String,
    pub candidates: Vec<Candidate>,
    pub page: usize,
    pub pages: usize,
    /// 当前页里高亮的候选，从 0 开始。
    pub highlight: usize,
    pub composing: bool,
    pub learning: bool,
}

#[derive(Clone, Debug, Default)]
pub struct KeyResult {
    /// 这次按键是否被输入法吃掉。
    pub handled: bool,
    /// 需要上屏的文字。
    pub commit: Option<String>,
    pub snapshot: Snapshot,
}

pub struct Engine {
    model: Model,
    segmenter: Segmenter,
    history: History,
    options: EngineOptions,
    keys: String,
    context: String,
    candidates: Vec<Candidate>,
    page: usize,
    highlight: usize,
    units: Vec<Unit>,
    /// 本次组合里已经选出的部分：(文字, 单位)。
    chosen: Vec<(String, Vec<Unit>)>,
    generation: Arc<AtomicU64>,
}

impl Engine {
    pub fn open(model_dir: &Path, history_path: Option<&Path>, options: EngineOptions) -> Result<Self> {
        let model = Model::load(model_dir, options.threads)?;
        let segmenter = Segmenter::new(&model.vocab.units);
        let history = match (options.learning, history_path) {
            (true, Some(p)) => History::open(p)?,
            _ => History::in_memory(),
        };
        let mut engine = Self {
            model,
            segmenter,
            history,
            options,
            keys: String::new(),
            context: String::new(),
            candidates: Vec::new(),
            page: 0,
            highlight: 0,
            units: Vec::new(),
            chosen: Vec::new(),
            generation: Arc::new(AtomicU64::new(0)),
        };
        engine.warmup();
        Ok(engine)
    }

    /// 先跑一次短句，避免第一次按键碰上冷启动。
    fn warmup(&mut self) {
        let units = [
            Unit { kind: 'f', text: "ni".into() },
            Unit { kind: 'f', text: "hao".into() },
        ];
        let _ = self.model.compose("", &units, 2, 1, false, None);
        let _ = self.model.first_tokens("", &units, 4);
    }

    pub fn set_context(&mut self, context: &str) {
        let tail: String = context.chars().rev().take(64).collect::<Vec<_>>().into_iter().rev().collect();
        self.context = tail;
    }

    pub fn composing(&self) -> bool {
        !self.keys.is_empty() || !self.chosen.is_empty()
    }

    pub fn snapshot(&self) -> Snapshot {
        let pages = self.candidates.len().div_ceil(PAGE_SIZE).max(1);
        let start = self.page * PAGE_SIZE;
        let preedit = self.units.iter().map(|u| u.text.as_str()).collect::<Vec<_>>().join(" ");
        let chosen: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect();
        Snapshot {
            preedit: if chosen.is_empty() { preedit } else { format!("{chosen} {preedit}") },
            candidates: self.candidates.iter().skip(start).take(PAGE_SIZE).cloned().collect(),
            page: self.page,
            pages,
            highlight: self.highlight,
            composing: self.composing(),
            learning: self.options.learning,
        }
    }

    pub fn handle(&mut self, key: Key) -> KeyResult {
        let mut commit = None;
        let handled = match key {
            Key::Char(c) if c.is_ascii_lowercase() || c == '\'' => {
                if c == '\'' && self.keys.is_empty() {
                    false
                } else {
                    self.keys.push(c);
                    self.refresh();
                    true
                }
            }
            Key::Char(c) if c.is_ascii_digit() && self.composing() => {
                let idx = if c == '0' { 9 } else { c.to_digit(10).unwrap() as usize - 1 };
                commit = self.select(idx);
                true
            }
            Key::Char(c) if self.composing() => {
                // 其他可见字符：先上屏首选，再把这个字符交给应用。
                commit = self.select(0);
                let mut r = self.finish(commit);
                if let Some(t) = r.commit.as_mut() {
                    t.push(punct(c).unwrap_or(c));
                }
                r.handled = punct(c).is_some();
                return r;
            }
            Key::Char(_) => false,
            Key::Backspace if self.composing() => {
                if self.keys.is_empty() {
                    if let Some((text, units)) = self.chosen.pop() {
                        self.keys = units.iter().map(|u| u.text.as_str()).collect();
                        let _ = text;
                    }
                } else {
                    self.keys.pop();
                }
                self.refresh();
                true
            }
            Key::Space if self.composing() => {
                commit = self.select(self.highlight);
                true
            }
            Key::Enter if self.composing() => {
                let raw: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect::<String>() + &self.keys;
                self.reset();
                commit = Some(raw);
                true
            }
            Key::Escape if self.composing() => {
                self.reset();
                true
            }
            Key::PageDown if self.composing() => {
                if (self.page + 1) * PAGE_SIZE < self.candidates.len() {
                    self.page += 1;
                    self.highlight = 0;
                }
                true
            }
            Key::PageUp if self.composing() => {
                self.page = self.page.saturating_sub(1);
                self.highlight = 0;
                true
            }
            Key::Left if self.composing() => {
                self.highlight = self.highlight.saturating_sub(1);
                true
            }
            Key::Right if self.composing() => {
                let n = self.snapshot_page_len();
                if self.highlight + 1 < n {
                    self.highlight += 1;
                }
                true
            }
            Key::DeleteCandidate if self.composing() => {
                if let Some(c) = self.candidates.get(self.page * PAGE_SIZE + self.highlight).cloned() {
                    let units = self.units[..c.units.min(self.units.len())].to_vec();
                    self.history.delete(&units, &c.text);
                    self.refresh();
                }
                true
            }
            Key::ToggleLearning => {
                self.options.learning = !self.options.learning;
                true
            }
            _ => false,
        };
        self.finish_with(handled, commit)
    }

    fn finish(&mut self, commit: Option<String>) -> KeyResult {
        self.finish_with(true, commit)
    }

    fn finish_with(&mut self, handled: bool, commit: Option<String>) -> KeyResult {
        if let Some(text) = &commit {
            self.context.push_str(text);
            let keep: String = self.context.chars().rev().take(64).collect::<Vec<_>>().into_iter().rev().collect();
            self.context = keep;
        }
        KeyResult { handled, commit, snapshot: self.snapshot() }
    }

    fn reset(&mut self) {
        self.keys.clear();
        self.units.clear();
        self.candidates.clear();
        self.chosen.clear();
        self.page = 0;
        self.highlight = 0;
    }

    fn snapshot_page_len(&self) -> usize {
        let start = self.page * PAGE_SIZE;
        self.candidates.len().saturating_sub(start).min(PAGE_SIZE)
    }

    /// 选当前页第 idx 个候选。返回需要上屏的文字（整段完成时）。
    fn select(&mut self, idx: usize) -> Option<String> {
        let c = self.candidates.get(self.page * PAGE_SIZE + idx)?.clone();
        if c.units == 0 {
            // 原文候选：直接上屏按键。
            let raw: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect::<String>() + &c.text;
            self.reset();
            return Some(raw);
        }
        let take = c.units.min(self.units.len());
        let used: Vec<Unit> = self.units[..take].to_vec();
        self.chosen.push((c.text.clone(), used));
        // 消耗掉这些单位对应的按键，分隔符一起去掉。
        let consumed: usize = self.units[..take].iter().map(|u| u.text.len()).sum();
        let mut seen = 0;
        let mut cut = 0;
        for (i, ch) in self.keys.char_indices() {
            if seen == consumed {
                break;
            }
            if ch != '\'' {
                seen += 1;
            }
            cut = i + ch.len_utf8();
        }
        self.keys = self.keys[cut..].trim_start_matches('\'').to_string();
        if self.keys.is_empty() {
            let text: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect();
            let all_units: Vec<Unit> = self.chosen.iter().flat_map(|(_, u)| u.iter().cloned()).collect();
            if self.options.learning {
                let prev2: String = self.context.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
                // 整段和每个分次选出的部分都记下来。
                self.history.record(&all_units, &text, &prev2, None);
                if self.chosen.len() > 1 {
                    let mut before = prev2.clone();
                    let mut prev_word: Option<String> = None;
                    for (t, u) in &self.chosen {
                        self.history.record(u, t, &before, prev_word.as_deref());
                        before = t.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
                        prev_word = Some(t.clone());
                    }
                }
            }
            self.reset();
            return Some(text);
        }
        self.refresh();
        None
    }

    /// 重新计算候选。
    pub fn refresh(&mut self) {
        self.page = 0;
        self.highlight = 0;
        self.candidates.clear();
        if self.keys.is_empty() {
            self.units.clear();
            return;
        }
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let segs = self.segmenter.segment(&self.keys);
        let Some(units) = segs.first().cloned() else {
            // 切不出拼音时只显示原文，空格上屏字母。
            self.units.clear();
            self.candidates.push(Candidate { text: self.keys.clone(), units: 0, source: "raw" });
            return;
        };
        self.units = units.clone();
        let context = self.full_context();
        let mut out: Vec<Candidate> = Vec::new();

        // 1. 个人记录：三字以上选过一次、两字选过两次即可排到最前。
        //    只打了前几个音节时，之前选过的长词也会提示出来。
        let prev2: String = context.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
        let mut learned = self.history.lookup_ranked(&units, &prev2);
        learned.extend(self.history.lookup_prefix(&units, 6));
        for (e, w) in &learned {
            let chars = e.text.chars().count();
            let ready = (chars >= 3 && *w >= 0.9) || (chars == 2 && e.count >= 2 && *w >= 1.5);
            let entry_units = if chars == units.len() { pairs(&units) } else { pairs(&units[..chars.min(units.len())]) };
            if ready && chars <= units.len() && self.model.vocab.text_matches(&e.text, &entry_units) {
                if !out.iter().any(|c| c.text == e.text) {
                    out.push(Candidate { text: e.text.clone(), units: chars, source: "user" });
                }
            }
        }

        // 2. 模型整句。超过一次能处理的长度时，只解码开头一段，用户选完后继续。
        let cancel = Some((self.generation.as_ref(), generation));
        let mut sentences: Vec<(String, f32)> = Vec::new();
        let window = &units[..units.len().min(self.model.vocab.max_slots)];
        if let Ok(list) = self.model.compose(&context, window, self.options.beam, 8, self.options.rerank, cancel) {
            sentences = list.into_iter().map(|s| (s.text, s.score)).collect();
        }
        // 另一种切法只在明显更好（高出 1 分以上）时才换到首位，并且只取它最好的一句。
        if let Some(alt) = segs.get(1) {
            if alt.len() <= self.model.vocab.max_slots {
                if let Ok(list) = self.model.compose(&context, alt, self.options.beam, 1, self.options.rerank, cancel) {
                    if let Some(best) = list.first() {
                        let primary = sentences.first().map(|s| s.1).unwrap_or(f32::NEG_INFINITY);
                        // 差得远的另一种切法直接丢掉，免得候选里出现不成话的句子。
                        if best.score > primary + 1.0 && !sentences.iter().any(|(t, _)| *t == best.text) {
                            sentences.insert(0, (best.text.clone(), best.score));
                        }
                    }
                }
            }
        }
        // 长句里如果夹着以前选过的词，把这几个字固定住再解码一次，和个人词对得上就采用。
        if window.len() > 2 {
            if let Some((start, text)) = learned.iter().find_map(|(e, w)| {
                let n = e.text.chars().count();
                if n < 2 || n >= window.len() || *w < 0.9 {
                    return None;
                }
                let chars: Vec<char> = e.text.chars().collect();
                (0..=window.len() - n).find_map(|start| {
                    let fits = chars.iter().enumerate().all(|(i, &ch)| {
                        self.model.vocab.char_allows(ch, window[start + i].kind, &window[start + i].text)
                    });
                    fits.then_some((start, e.text.clone()))
                })
            }) {
                let mut force = vec![None; window.len()];
                for (i, ch) in text.chars().enumerate() {
                    force[start + i] = Some(ch);
                }
                if let Ok(list) = self.model.compose_forced(&context, window, self.options.beam, 1, false, cancel, Some(&force)) {
                    if let Some(best) = list.first() {
                        let primary = sentences.first().map(|s| s.1).unwrap_or(f32::NEG_INFINITY);
                        if best.text.contains(&text) && best.score + 2.0 >= primary && !sentences.iter().any(|(t, _)| *t == best.text) {
                            sentences.insert(0, (best.text.clone(), best.score));
                        }
                    }
                }
            }
        }
        for (text, _) in sentences.iter().take(5) {
            if !out.iter().any(|c| c.text == *text) {
                out.push(Candidate { text: text.clone(), units: window.len(), source: "sentence" });
            }
        }

        // 3. 开头的词和单字，取自第一步解码。
        if let Ok(tokens) = self.model.first_tokens(&context, &units, 40) {
            let mut words: Vec<Candidate> = Vec::new();
            let mut chars: Vec<Candidate> = Vec::new();
            for t in tokens {
                let n = t.text.chars().count();
                if n >= 2 {
                    words.push(Candidate { text: t.text, units: n, source: "word" });
                } else {
                    chars.push(Candidate { text: t.text, units: 1, source: "char" });
                }
            }
            // 个人记录里的短词和单字按权重插到同类前面，单字不越过模型首选。
            for (e, w) in learned.iter().filter(|(e, _)| e.text.chars().count() <= units.len()) {
                let n = e.text.chars().count();
                if n == units.len() && out.iter().any(|c| c.text == e.text) {
                    continue;
                }
                let target = if n >= 2 { &mut words } else { &mut chars };
                if *w >= 1.0 && !target.iter().any(|c| c.text == e.text) && n < units.len() {
                    let at = if n >= 2 { 0 } else { 1.min(target.len()) };
                    target.insert(at, Candidate { text: e.text.clone(), units: n, source: "user" });
                }
            }
            for c in words.into_iter().chain(chars) {
                if !out.iter().any(|o| o.text == c.text && o.units == c.units) {
                    out.push(c);
                }
            }
        }
        if out.is_empty() {
            out.push(Candidate { text: self.keys.clone(), units: 0, source: "raw" });
        }
        self.candidates = out;
    }

    fn full_context(&self) -> String {
        let chosen: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect();
        format!("{}{}", self.context, chosen)
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// 停顿后调用：用语言模型重排当前整句候选。
    pub fn rerank_now(&mut self) {
        if self.units.is_empty() {
            return;
        }
        let context = self.full_context();
        let generation = self.generation.load(Ordering::Relaxed);
        let cancel = Some((self.generation.as_ref(), generation));
        if let Ok(list) = self.model.compose(&context, &self.units, self.options.beam, 8, true, cancel) {
            let user: Vec<Candidate> = self.candidates.iter().filter(|c| c.source == "user" && c.units == self.units.len()).cloned().collect();
            let rest: Vec<Candidate> = self.candidates.iter().filter(|c| !(c.source == "sentence")).cloned().collect();
            let mut out = user;
            for s in list.iter().take(5) {
                if !out.iter().any(|c| c.text == s.text) {
                    out.push(Candidate { text: s.text.clone(), units: self.units.len(), source: "sentence" });
                }
            }
            for c in rest {
                if !out.iter().any(|o| o.text == c.text && o.units == c.units) {
                    out.push(c);
                }
            }
            self.candidates = out;
            self.page = 0;
        }
    }
}

fn pairs(units: &[Unit]) -> Vec<(char, String)> {
    units.iter().map(|u| (u.kind, u.text.clone())).collect()
}

/// 中文标点。
pub fn punct(c: char) -> Option<char> {
    Some(match c {
        ',' => '，',
        '.' => '。',
        '?' => '？',
        '!' => '！',
        ';' => '；',
        ':' => '：',
        '(' => '（',
        ')' => '）',
        '\\' => '、',
        '<' => '《',
        '>' => '》',
        _ => return None,
    })
}
