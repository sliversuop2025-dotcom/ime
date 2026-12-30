//! 输入会话：按键 -> 拼音缓冲 -> 候选，以及选词、翻页、上屏和个人词频的应用。

mod t9_input;
mod typing;

use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;

use crate::freq;
use crate::history::{History, parse_units, unit_key};
use crate::model::Model;
use crate::segment::{Segmenter, Unit};
use typing::Typing;

/// 候选窗每行的列数。短词占一列，长句按长度占多列。
pub const COLUMNS: usize = 7;
/// 展开后最多同时显示的行数。
pub const GRID_ROWS: usize = 5;
/// 一个词接在上一个词后面的权重达到这个值（约选过两次）就提到最前。
const PAIR_READY: f64 = 1.5;
/// 常用度在排序分里占的权重。
const COMMON_WEIGHT: f32 = 0.5;
/// 没有上文、只打一个音节时模型没什么可依据的，常用度占得更重。
const SOLO_WEIGHT: f32 = 1.5;
/// 个人选择在排序分里的权重和上限。上限保证它压不过明确的上下文。
const PERSONAL_WEIGHT: f32 = 0.5;
const PERSONAL_CAP: f32 = 1.5;
/// 有上文时，最多给几个个人记录单独算模型分。
const PERSONAL_SCORED: usize = 3;
/// 超过这么多音节的整句只按模型分排，词典覆盖不到。
const COMMON_UNITS: usize = 4;
/// 一串键最多给出几个记住的改正。
const MAX_CORRECTIONS: usize = 3;
/// 交换相邻字母最多试几种读法。
const MAX_SWAPS: usize = 2;
/// 交换字母得到的句子要扣的分，扣完仍更高才排第一。
const SWAP_PENALTY: f32 = 2.0;
/// 扣分后比原句低出这么多就不给。
const SWAP_FLOOR: f32 = 6.0;

/// 整段候选的模型分和排序分。
struct Scored {
    text: String,
    model: f32,
    rank: f32,
}

/// 模型分之外的排序依据。
#[derive(Default)]
struct Ranking {
    /// 紧挨着的前几个汉字，用来认出和候选连成的常用词。
    tail: String,
    weight: f32,
    /// 个人选过的文字 -> 加分。
    personal: HashMap<String, f32>,
}

impl Ranking {
    fn new(context: &str, weight: f32) -> Self {
        let mut tail: Vec<char> = context.chars().rev().take_while(|&c| is_han(c)).take(3).collect();
        tail.reverse();
        Self { tail: tail.into_iter().collect(), weight, personal: HashMap::new() }
    }

    fn bonus(&self, text: &str, units: usize) -> f32 {
        let personal = self.personal.get(text).copied().unwrap_or(0.0);
        if units > COMMON_UNITS {
            return personal;
        }
        // 给定前文时这几个字有多常用：“审”后面的“核”按“审核”算。
        let common = freq::log_prob(&format!("{}{text}", self.tail)) - freq::log_prob(&self.tail);
        self.weight * common + personal
    }
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}')
}

/// 当前这句话里有没有可参考的汉字。空白处和句号之后不算。
fn has_context(context: &str) -> bool {
    context.rsplit(['。', '！', '？', '!', '?', '…', '\n']).next().is_some_and(|s| s.chars().any(is_han))
}

#[derive(Clone, Debug)]
pub struct EngineOptions {
    pub threads: usize,
    pub beam: usize,
    pub learning: bool,
}

impl Default for EngineOptions {
    fn default() -> Self {
        // beam 6 时，10 个音节的逐键 p95 能落到 50 ms 以内，这几句首选和 beam 8 相同。
        Self { threads: 4, beam: 6, learning: true }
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
    Up,
    Down,
    /// 展开或收起候选网格。
    Expand,
    /// 鼠标点选：（行，行内序号）。
    Pick(usize, usize),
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

impl Candidate {
    /// 在网格里占几列。按 16pt 字宽、64pt 列宽估算。
    pub fn span(&self) -> usize {
        (self.text.chars().count() * 16 + 30).div_ceil(64).clamp(1, COLUMNS)
    }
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
    pub expanded: bool,
    /// 展开时可见的几行；收起时为空。
    pub grid: Vec<Vec<Candidate>>,
    /// grid 第一行的行号。当前行是 page。
    pub grid_first: usize,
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
    /// 上一次上屏的最后一个词，用来记和查前后词搭配。
    last_word: Option<String>,
    /// 最近一次请求方的进程号。
    client: u64,
    candidates: Vec<Candidate>,
    page: usize,
    highlight: usize,
    expanded: bool,
    units: Vec<Unit>,
    /// 本次组合里已经选出的部分：(文字, 单位)。
    chosen: Vec<(String, Vec<Unit>)>,
    /// `chosen` 每一部分实际敲的按键。
    raw_parts: Vec<String>,
    /// 纠错候选自己的正确拼音。
    fixed: HashMap<String, Vec<Unit>>,
    typing: Typing,
    /// 正要上屏的这段敲过的按键。
    commit_keys: Option<String>,
    generation: Arc<AtomicU64>,
    /// 九宫格模式，见 `t9_input`。
    t9: bool,
    /// 九宫格里每个候选自己的拼音，和 `candidates` 一一对应。
    spellings: Vec<Vec<Unit>>,
    syllables: Vec<String>,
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
            last_word: None,
            client: 0,
            candidates: Vec::new(),
            page: 0,
            highlight: 0,
            expanded: false,
            units: Vec::new(),
            chosen: Vec::new(),
            raw_parts: Vec::new(),
            fixed: HashMap::new(),
            typing: Typing::default(),
            commit_keys: None,
            generation: Arc::new(AtomicU64::new(0)),
            t9: false,
            spellings: Vec::new(),
            syllables: Vec::new(),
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
        let _ = freq::log_prob("你好");
        let _ = self.model.compose("", &units, 2, 1, false, None);
        let _ = self.model.first_tokens("", &units, 4);
    }

    /// 应用返回的光标前文字。组合中它会带上未上屏的拼音，空串表示读不到，这两种情况沿用引擎自己记的上文。
    pub fn set_context(&mut self, context: &str) {
        if self.composing() || context.is_empty() {
            return;
        }
        let tail: String = context.chars().rev().take(64).collect::<Vec<_>>().into_iter().rev().collect();
        self.context = tail;
    }

    /// 紧挨在当前输入前面的那个词。移动过光标或插入过标点后就不算了。
    fn previous_word(&self) -> Option<String> {
        self.last_word.clone().filter(|w| self.context.ends_with(w.as_str()))
    }

    pub fn composing(&self) -> bool {
        !self.keys.is_empty() || !self.chosen.is_empty()
    }

    /// 本次组合敲过的全部按键。
    fn typed(&self) -> String {
        self.raw_parts.concat() + &self.keys
    }

    /// 记下退格、Esc 这些改动，用来认出打错的按键串。九宫格不做。
    fn observe(&mut self, key: &Key) {
        let composing = self.composing();
        match key {
            Key::Backspace if composing => self.typing.erase_composing(self.typed()),
            Key::Backspace => self.typing.erase_committed(),
            Key::Escape if composing => self.typing.discard(self.typed()),
            _ => self.typing.other_key(composing),
        }
    }

    /// 按列数把候选分行，每个元素是 candidates 里的一段下标。
    fn rows(&self) -> Vec<Range<usize>> {
        let mut rows = Vec::new();
        let (mut start, mut used) = (0, 0);
        for (i, c) in self.candidates.iter().enumerate() {
            let span = c.span();
            if used + span > COLUMNS {
                rows.push(start..i);
                (start, used) = (i, 0);
            }
            used += span;
        }
        if start < self.candidates.len() {
            rows.push(start..self.candidates.len());
        }
        rows
    }

    /// 当前行第 idx 个候选在 candidates 里的下标。
    fn index_in_row(&self, idx: usize) -> Option<usize> {
        let row = self.rows().get(self.page)?.clone();
        (idx < row.len()).then(|| row.start + idx)
    }

    /// 换到另一行，高亮留在原来的列上。
    fn move_to_row(&mut self, target: usize) {
        let rows = self.rows();
        let (Some(from), Some(to)) = (rows.get(self.page), rows.get(target)) else {
            return;
        };
        let column: usize = self.candidates[from.clone()].iter().take(self.highlight).map(Candidate::span).sum();
        let mut right = 0;
        let found = self.candidates[to.clone()].iter().position(|c| {
            right += c.span();
            right > column
        });
        self.highlight = found.unwrap_or(to.len() - 1);
        self.page = target;
    }

    pub fn snapshot(&self) -> Snapshot {
        let rows = self.rows();
        // 切不出拼音时显示原文。预编辑一旦为空，应用就认为组合结束了，回车会直接触发发送。
        let preedit = if self.units.is_empty() {
            self.keys.clone()
        } else {
            self.units.iter().map(|u| u.text.as_str()).collect::<Vec<_>>().join(" ")
        };
        let chosen: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect();
        let grid_first = self.page.saturating_sub(GRID_ROWS - 1).min(rows.len().saturating_sub(GRID_ROWS));
        let slice = |r: &Range<usize>| self.candidates[r.clone()].to_vec();
        Snapshot {
            preedit: if chosen.is_empty() { preedit } else { format!("{chosen} {preedit}") },
            candidates: rows.get(self.page).map(slice).unwrap_or_default(),
            page: self.page,
            pages: rows.len().max(1),
            highlight: self.highlight,
            composing: self.composing(),
            learning: self.options.learning,
            expanded: self.expanded,
            grid: if self.expanded { rows.iter().skip(grid_first).take(GRID_ROWS).map(slice).collect() } else { Vec::new() },
            grid_first,
        }
    }

    pub fn handle(&mut self, key: Key) -> KeyResult {
        if self.t9 {
            if let Some(result) = self.t9_key(&key) {
                return result;
            }
        }
        if !self.t9 {
            self.observe(&key);
        }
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
                // 其他可见字符：整段按首选上屏，这个字符接在后面，一起记进上文。
                let mut text = self.commit_first();
                text.push(punct(c).unwrap_or(c));
                commit = Some(text);
                punct(c).is_some()
            }
            Key::Char(_) => false,
            Key::Backspace if self.composing() => {
                if self.keys.is_empty() {
                    self.chosen.pop();
                    if let Some(raw) = self.raw_parts.pop() {
                        self.keys = raw;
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
                self.commit_keys = Some(self.typed());
                self.reset();
                commit = Some(raw);
                true
            }
            // 没在打字时的回车是换行或发送，之后算新的一段。输入框清空后读不到上文，要靠这里记下来。
            Key::Enter => {
                if !self.context.is_empty() && !self.context.ends_with('\n') {
                    self.context.push('\n');
                }
                false
            }
            Key::Escape if self.composing() => {
                self.reset();
                true
            }
            Key::PageDown if self.composing() => {
                if self.page + 1 < self.rows().len() {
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
            Key::Down if self.composing() => {
                if !self.expanded && self.rows().len() > 1 {
                    self.expanded = true;
                } else {
                    self.move_to_row(self.page + 1);
                }
                true
            }
            Key::Up if self.composing() => {
                if self.page == 0 {
                    self.expanded = false;
                } else {
                    self.move_to_row(self.page - 1);
                }
                true
            }
            Key::Expand if self.composing() => {
                self.expanded = !self.expanded && self.rows().len() > 1;
                true
            }
            Key::Pick(row, idx) if self.composing() => {
                if row < self.rows().len() {
                    self.page = row;
                    commit = self.select(idx);
                }
                true
            }
            Key::Left if self.composing() => {
                if self.highlight > 0 {
                    self.highlight -= 1;
                } else if self.page > 0 {
                    self.page -= 1;
                    self.highlight = self.rows()[self.page].len() - 1;
                }
                true
            }
            Key::Right if self.composing() => {
                let rows = self.rows();
                if self.highlight + 1 < rows.get(self.page).map_or(0, |r| r.len()) {
                    self.highlight += 1;
                } else if self.page + 1 < rows.len() {
                    self.page += 1;
                    self.highlight = 0;
                }
                true
            }
            Key::DeleteCandidate if self.composing() => {
                if let Some(c) = self.index_in_row(self.highlight).map(|i| self.candidates[i].clone()) {
                    let units = match self.fixed.get(&c.text) {
                        Some(units) if c.source == "fix" => units.clone(),
                        _ => self.units[..c.units.min(self.units.len())].to_vec(),
                    };
                    self.history.delete(&units, &c.text);
                    self.history.forget_inputs(&self.keys, &unit_key(&units), &c.text);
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

    fn finish_with(&mut self, handled: bool, commit: Option<String>) -> KeyResult {
        if let Some(text) = &commit {
            self.context.push_str(text);
            let keep: String = self.context.chars().rev().take(64).collect::<Vec<_>>().into_iter().rev().collect();
            self.context = keep;
            if let Some(keys) = self.commit_keys.take() {
                self.typing.committed(keys, text.chars().count());
            }
        }
        KeyResult { handled, commit, snapshot: self.snapshot() }
    }

    fn reset(&mut self) {
        self.keys.clear();
        self.units.clear();
        self.candidates.clear();
        self.chosen.clear();
        self.raw_parts.clear();
        self.fixed.clear();
        self.spellings.clear();
        self.syllables.clear();
        self.page = 0;
        self.highlight = 0;
        self.expanded = false;
    }

    /// 把整段按首选上屏。首选可能只覆盖前几个音节，要接着选剩下的部分。
    fn commit_first(&mut self) -> String {
        while self.index_in_row(0).is_some() {
            if let Some(text) = self.select(0) {
                return text;
            }
        }
        // 剩余拼音已经退格删光，只剩之前选出的部分。
        let text = self.chosen.iter().map(|(t, _)| t.as_str()).collect();
        self.reset();
        text
    }

    /// 选当前页第 idx 个候选。返回需要上屏的文字（整段完成时）。
    fn select(&mut self, idx: usize) -> Option<String> {
        let index = self.index_in_row(idx)?;
        self.select_at(index)
    }

    fn select_at(&mut self, index: usize) -> Option<String> {
        let c = self.candidates.get(index)?.clone();
        if c.units == 0 {
            // 原文候选：直接上屏按键。
            let raw: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect::<String>() + &c.text;
            self.commit_keys = Some(self.typed());
            self.reset();
            return Some(raw);
        }
        let fixed = if c.source == "fix" { self.fixed.get(&c.text).cloned() } else { None };
        let is_fix = fixed.is_some();
        let used: Vec<Unit> = match fixed {
            Some(units) => units,
            None if self.t9 => self.spellings.get(index)?.clone(),
            None => self.units[..c.units.min(self.units.len())].to_vec(),
        };
        // 消耗掉这些单位对应的按键，分隔符一起去掉。九宫格里一个字母同样对应一个按键。
        // 纠错候选的拼音和按键对不上，它总是吃掉全部按键。
        let consumed: usize = used.iter().map(|u| u.text.len()).sum();
        let mut seen = 0;
        let mut cut = 0;
        for (i, ch) in self.keys.char_indices() {
            if seen == consumed && !is_fix {
                break;
            }
            if ch != '\'' {
                seen += 1;
            }
            cut = i + ch.len_utf8();
        }
        if is_fix && self.options.learning {
            self.history.record_input(&self.keys, &c.text, &unit_key(&used), true);
        }
        self.chosen.push((c.text.clone(), used));
        let rest = self.keys[cut..].trim_start_matches('\'').to_string();
        self.raw_parts.push(self.keys[..self.keys.len() - rest.len()].to_string());
        self.keys = rest;
        if self.keys.is_empty() {
            let text: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect();
            let all_units: Vec<Unit> = self.chosen.iter().flat_map(|(_, u)| u.iter().cloned()).collect();
            let typed = self.typed();
            if self.options.learning {
                let prev2: String = self.context.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
                // 整段和每个分次选出的部分都记下来。
                let mut prev_word = self.previous_word();
                self.history.record(&all_units, &text, &prev2, prev_word.as_deref());
                if self.chosen.len() > 1 {
                    let mut before = prev2.clone();
                    for (t, u) in &self.chosen {
                        self.history.record(u, t, &before, prev_word.as_deref());
                        before = t.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
                        prev_word = Some(t.clone());
                    }
                }
                if !self.t9 {
                    let pinyin = unit_key(&all_units);
                    self.history.record_input(&typed, &text, &pinyin, false);
                    for typo in self.typing.take_typos(&typed) {
                        self.history.record_input(&typo, &text, &pinyin, true);
                    }
                }
            }
            self.last_word = self.chosen.last().map(|(t, _)| t.clone());
            self.commit_keys = Some(typed);
            self.reset();
            return Some(text);
        }
        self.refresh();
        None
    }

    /// 重新计算候选。一次算完，给出去的顺序不再变。
    pub fn refresh(&mut self) {
        self.page = 0;
        self.highlight = 0;
        self.expanded = false;
        self.candidates.clear();
        self.fixed.clear();
        if self.keys.is_empty() {
            self.units.clear();
            self.spellings.clear();
            self.syllables.clear();
            return;
        }
        if self.t9 {
            self.refresh_t9();
            return;
        }
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let segs = self.segmenter.segment(&self.keys);
        let Some(units) = segs.first().cloned() else {
            // 切不出拼音时只显示原文，空格上屏字母。
            self.units.clear();
            self.candidates.push(Candidate { text: self.keys.clone(), units: 0, source: "raw" });
            self.apply_corrections();
            self.suggest_swap();
            return;
        };
        self.units = units.clone();
        let context = self.full_context();
        let mut out: Vec<Candidate> = Vec::new();

        // 1. 个人记录：三字以上选过一次、单字和两字选过两次算数。
        //    没有上文时直接排最前；有上文时一两个字的选择要和上下文一起比分，
        //    除非就是在同样的前两个字、同一个前词后面选过的。
        let prev2: String = context.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
        let mut learned = self.history.lookup_ranked(&units, &prev2);
        learned.extend(self.history.lookup_prefix(&units, 6));
        // 常接在上一个词后面的记录排到最前，其余保持原顺序。
        let previous = self.previous_word();
        let follows = |text: &str| previous.as_deref().is_some_and(|p| self.history.pair_weight(p, text) >= PAIR_READY);
        learned.sort_by_key(|(e, _)| !follows(&e.text));
        let fresh = !has_context(&context);
        let single = units.len() == 1 && units[0].kind == 'f';
        let mut ranking = Ranking::new(&context, if fresh && single { SOLO_WEIGHT } else { COMMON_WEIGHT });
        // 要靠比分决定位置的个人记录：(文字, 是否够格一定出现在候选里)。
        let mut contested: Vec<(String, bool)> = Vec::new();
        for (e, w) in &learned {
            let chars = e.text.chars().count();
            let ready = (chars >= 2 && follows(&e.text))
                || (chars >= 3 && *w >= 0.9)
                || ((chars == 2 || (chars == 1 && single)) && e.count >= 2 && *w >= 1.5);
            let entry_units = if chars == units.len() { pairs(&units) } else { pairs(&units[..chars.min(units.len())]) };
            if chars > units.len() || !self.model.vocab.text_matches(&e.text, &entry_units) {
                continue;
            }
            if chars == units.len() {
                let bonus = (PERSONAL_WEIGHT * (*w as f32).ln_1p()).min(PERSONAL_CAP);
                ranking.personal.entry(e.text.clone()).or_insert(bonus);
            }
            let pinned = fresh || chars >= 3 || follows(&e.text) || e.prev2 == prev2;
            if ready && pinned {
                if !out.iter().any(|c| c.text == e.text) {
                    out.push(Candidate { text: e.text.clone(), units: chars, source: "user" });
                }
            } else if chars == units.len() && !contested.iter().any(|(t, _)| *t == e.text) {
                contested.push((e.text.clone(), ready));
            }
        }

        // 2. 模型整句。超过一次能处理的长度时，只解码开头一段，用户选完后继续。
        let cancel = Some((self.generation.as_ref(), generation));
        let window = &units[..units.len().min(self.model.vocab.max_slots)];
        let tokens = self.model.first_tokens(&context, &units, 40).unwrap_or_default();
        let mut pool: Vec<(String, f32)> = Vec::new();
        if let Ok(list) = self.model.compose(&context, window, self.options.beam, 8, false, cancel) {
            pool = list.into_iter().map(|s| (s.text, s.score)).collect();
        }
        // 束宽有限，常用字词可能没进整句结果，把一步就能写完整段的字词也放进来一起排。
        for t in tokens.iter().filter(|t| t.text.chars().count() == units.len()) {
            if !pool.iter().any(|(text, _)| *text == t.text) {
                pool.push((t.text.clone(), t.score));
            }
        }
        // 模型没写出来的个人记录单独算一次它在这个上文里的分，才能放在一起比。
        if window.len() == units.len() {
            for (text, _) in contested.iter().take(PERSONAL_SCORED) {
                if pool.iter().any(|(t, _)| t == text) {
                    continue;
                }
                let force: Vec<Option<char>> = text.chars().map(Some).collect();
                if let Ok(list) = self.model.compose_forced(&context, window, self.options.beam, 1, false, cancel, Some(&force))
                    && let Some(found) = list.into_iter().find(|s| s.text == *text)
                {
                    pool.push((found.text, found.score));
                }
            }
        }
        let mut sentences = rank_whole(window.len(), pool, &ranking);
        let best_model = |list: &[Scored]| list.iter().map(|s| s.model).fold(f32::NEG_INFINITY, f32::max);
        // 另一种切法只在明显更好（高出 1 分以上）时才换到首位，并且只取它最好的一句。
        if let Some(alt) = segs.get(1) {
            if alt.len() <= self.model.vocab.max_slots {
                if let Ok(list) = self.model.compose(&context, alt, self.options.beam, 1, false, cancel) {
                    let list = list.into_iter().map(|s| (s.text, s.score)).collect();
                    if let Some(best) = rank_whole(alt.len(), list, &ranking).into_iter().next() {
                        // 差得远的另一种切法直接丢掉，免得候选里出现不成话的句子。
                        if best.model > best_model(&sentences) + 1.0 && !sentences.iter().any(|s| s.text == best.text) {
                            sentences.insert(0, best);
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
                    let list = list.into_iter().map(|s| (s.text, s.score)).collect();
                    if let Some(best) = rank_whole(window.len(), list, &ranking).into_iter().next() {
                        if best.text.contains(&text)
                            && best.model + 2.0 >= best_model(&sentences)
                            && !sentences.iter().any(|s| s.text == best.text)
                        {
                            sentences.insert(0, best);
                        }
                    }
                }
            }
        }
        let learned_source = |text: &str| if ranking.personal.contains_key(text) { "user" } else { "sentence" };
        for s in sentences.iter().take(5) {
            if !out.iter().any(|c| c.text == s.text) {
                out.push(Candidate { text: s.text.clone(), units: window.len(), source: learned_source(&s.text) });
            }
        }
        // 比分没进前几名的个人记录也要选得到。
        for (text, _) in contested.iter().filter(|(_, ready)| *ready) {
            if !out.iter().any(|c| c.text == *text) {
                out.push(Candidate { text: text.clone(), units: units.len(), source: "user" });
            }
        }

        // 3. 开头的词和单字，取自第一步解码，常用的在前。
        let mut ranked: Vec<(f32, String)> = tokens
            .into_iter()
            .map(|t| (t.score + ranking.bonus(&t.text, t.text.chars().count()), t.text))
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut words: Vec<Candidate> = Vec::new();
        let mut chars: Vec<Candidate> = Vec::new();
        for (_, text) in ranked {
            let n = text.chars().count();
            if n >= 2 {
                words.push(Candidate { text, units: n, source: "word" });
            } else {
                chars.push(Candidate { text, units: 1, source: "char" });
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
        if out.is_empty() {
            out.push(Candidate { text: self.keys.clone(), units: 0, source: "raw" });
        }
        self.candidates = out;
        self.apply_corrections();
        self.suggest_swap();
    }

    /// 当前拼音是不是全由完整音节组成。
    fn well_formed(&self) -> bool {
        !self.units.is_empty() && self.units.iter().all(|u| u.kind == 'f')
    }

    /// 把一个纠错候选放到第 `at` 位；它本来更靠前时留在原处。
    fn insert_fix(&mut self, at: usize, text: &str, units: Vec<Unit>) {
        let at = match self.candidates.iter().position(|c| c.text == text) {
            Some(found) => {
                self.candidates.remove(found);
                at.min(found)
            }
            None => at.min(self.candidates.len()),
        };
        self.candidates.insert(at, Candidate { text: text.to_string(), units: units.len(), source: "fix" });
        self.fixed.insert(text.to_string(), units);
    }

    /// 这串键以前打错过就给出当时改成的文字。
    /// 本身是正常拼音的串要改过两次才给，并且排第二；打不成正常拼音的改过一次就排第一。
    fn apply_corrections(&mut self) {
        let (need, at) = if self.well_formed() { (2, 1) } else { (1, 0) };
        let mut found = self.history.corrections(&self.keys);
        found.retain(|i| i.fixes >= need);
        found.truncate(MAX_CORRECTIONS);
        // 倒着插，次数最多的最后插进去，排在最前。
        for input in found.iter().rev() {
            self.insert_fix(at, &input.text, parse_units(&input.pinyin));
        }
    }

    /// 交换一对相邻字母后能全部切成完整音节的读法。音节少的在前，同样多时靠后的交换在前。
    fn swapped_readings(&self) -> Vec<Vec<Unit>> {
        let bytes = self.keys.as_bytes();
        let mut found: Vec<Vec<Unit>> = Vec::new();
        for i in (0..bytes.len().saturating_sub(1)).rev() {
            if bytes[i] == bytes[i + 1] || bytes[i] == b'\'' || bytes[i + 1] == b'\'' {
                continue;
            }
            let mut swapped = self.keys.clone().into_bytes();
            swapped.swap(i, i + 1);
            let Ok(swapped) = String::from_utf8(swapped) else { continue };
            let Some(units) = self.segmenter.segment(&swapped).into_iter().next() else { continue };
            let clean = units.len() <= self.model.vocab.max_slots
                && units.iter().all(|u| u.kind == 'f' && !matches!(u.text.as_str(), "ng" | "hm" | "hng" | "m" | "n"));
            if clean && !found.contains(&units) {
                found.push(units);
            }
        }
        found.sort_by_key(Vec::len);
        found.truncate(MAX_SWAPS);
        found
    }

    /// 第一次打错、还没有记录时，试着把相邻字母换回来。
    fn suggest_swap(&mut self) {
        if self.well_formed() || !self.history.corrections(&self.keys).is_empty() {
            return;
        }
        let context = self.full_context();
        let generation = self.generation.load(Ordering::Relaxed);
        let cancel = Some((self.generation.as_ref(), generation));
        let mut readings: Vec<Vec<Unit>> = Vec::new();
        let mut texts: Vec<String> = Vec::new();
        for units in self.swapped_readings() {
            let Ok(list) = self.model.compose(&context, &units, self.options.beam, 8, false, cancel) else { continue };
            let list = list.into_iter().map(|s| (s.text, s.score)).collect();
            if let Some(best) = rank_whole(units.len(), list, &Ranking::new(&context, COMMON_WEIGHT)).into_iter().next() {
                texts.push(best.text);
                readings.push(units);
            }
        }
        if texts.is_empty() {
            return;
        }
        let original = self
            .candidates
            .iter()
            .find(|c| c.source != "raw" && c.units == self.units.len())
            .map(|c| c.text.clone());
        let mut all = texts.clone();
        all.extend(original.clone());
        let Ok(scores) = self.model.lm_score(&context, &all) else { return };
        let Some((best, score)) = scores.iter().take(texts.len()).enumerate().max_by(|a, b| a.1.total_cmp(b.1)) else {
            return;
        };
        let gain = match original {
            Some(_) => score - scores[texts.len()] - SWAP_PENALTY,
            None => f32::INFINITY,
        };
        if gain < -SWAP_FLOOR {
            return;
        }
        // 只有末尾一个字母没打完时，多半是下一个字刚开头，纠错只放第二。
        // n、g 是韵尾，打反很常见（jintain），不受这条限制。
        let typing_next = self.units.split_last().is_some_and(|(_, head)| head.iter().all(|u| u.kind == 'f'))
            && !self.keys.ends_with(['n', 'g']);
        let at = if gain > 0.0 && !typing_next { 0 } else { 1 };
        self.insert_fix(at, &texts[best], readings[best].clone());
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

    /// 多个应用共用一个引擎进程时（Windows），请求方换了就丢掉组合中的内容和上文。
    pub fn switch_client(&mut self, client: u64) {
        if self.client != client {
            self.client = client;
            self.reset();
            self.clear_context();
        }
    }

    /// 换了应用后，之前的上文和上一个词都不再有效。
    pub fn clear_context(&mut self) {
        self.context.clear();
        self.last_word = None;
        self.typing.clear();
    }
}

/// 给整段候选排序：模型分加常用度和个人选择。
fn rank_whole(units: usize, list: Vec<(String, f32)>, ranking: &Ranking) -> Vec<Scored> {
    let mut out: Vec<Scored> = list
        .into_iter()
        .map(|(text, score)| {
            let rank = score + ranking.bonus(&text, units);
            Scored { text, model: score, rank }
        })
        .collect();
    out.sort_by(|a, b| b.rank.total_cmp(&a.rank));
    out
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
