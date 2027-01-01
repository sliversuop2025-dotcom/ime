//! 输入会话：按键 -> 拼音缓冲 -> 候选，以及选词、翻页、上屏和个人词频的应用。

mod habit;
mod keys_input;
mod t9_input;
mod typing;

use std::collections::{HashMap, HashSet};
use std::ops::{Range, RangeInclusive};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;

use crate::backend::Backend;
use crate::freq;
use crate::history::{History, parse_units, unit_key};
use crate::journal::Journal;
use crate::lattice::{Hit, Lattice};
use crate::model::Model;
use crate::sounds;
use crate::segment::{Segmenter, Unit};
use crate::songyan::Songyan;
use habit::{Finished, Learned, Pick};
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
/// 多少个字母的串才纠错：太短猜不准，上限是解码器一次能接的键数。
const FIX_LETTERS: RangeInclusive<usize> = 4..=64;
/// 超过这么多字母，整段最多当作按错两处。
const ONE_ERROR_LETTERS: usize = 10;
/// 纠错搜索每组保留的路径数。
const FIX_WIDTH: usize = 6;
/// 最多给几个纠错候选。
const MAX_FIXES: usize = 2;
/// 纠错比原读法高出这么多才排第一，不低于第二个数时排第二，再低就不给。
const FIX_LEAD: f32 = 2.0;
const FIX_CLOSE: f32 = -3.0;
/// 原读法里每个只打了声母或没打完的音节扣的分。
const FIX_SHORT_COST: f32 = 1.0;
/// 纠错结果平均每个字的分低于它就是硬凑的。
const FIX_FLOOR: f32 = -12.5;
/// 第二个纠错和第一个最多差这么多。
const FIX_SPREAD: f32 = 4.0;
/// 靠模糊音才读得成的单字，按常用程度排时扣的分：`li` 先出“里”再出“你”。
const BLURRED_CHAR: f32 = 3.0;
/// 上屏后联想几个词。
const ASSOCIATIONS: usize = 8;
/// 打英文时最多给几个补全，每个词最多几个 token。
const ENGLISH_COMPLETIONS: usize = 5;
const ENGLISH_TOKENS: usize = 3;
/// 能切成拼音的串顺带给几个英文补全。这时只给词表里的整词，免得出现拼凑的单词。
const MIXED_COMPLETIONS: usize = 2;
/// 多长的拼音串才顺带给原文和英文。
const MIXED_KEYS: RangeInclusive<usize> = 3..=16;
/// 更长的串不做英文补全。
const MAX_ENGLISH_KEYS: usize = 24;
/// 用提交文字末尾几个字认出光标有没有挪走。
const ANCHOR_CHARS: usize = 8;
/// 全拼第一次选字时，同样长的词先列几个，然后列几个单字，剩下的词接在后面。
const LEADING_WORDS: usize = 4;
const LEADING_CHARS: usize = 8;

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

/// 补全词沿用打过的大小写。全小写打的专有名词（iPhone）保留模型的写法。
fn match_case(typed: &str, word: &str) -> String {
    let n = typed.len();
    let Some(head) = word.get(..n) else { return word.to_string() };
    if typed.bytes().any(|b| b.is_ascii_uppercase()) || head.get(1..) == typed.get(1..) {
        format!("{typed}{}", &word[n..])
    } else {
        word.to_string()
    }
}

/// 拼音和按键是不是同一批字母，只是顺序不同。
fn same_letters(keys: &str, units: &[Unit]) -> bool {
    let mut typed: Vec<u8> = keys.bytes().filter(u8::is_ascii_lowercase).collect();
    let mut spelled: Vec<u8> = units.iter().flat_map(|u| u.text.bytes()).collect();
    typed.sort_unstable();
    spelled.sort_unstable();
    typed == spelled
}

/// 当前这句话里有没有可参考的汉字。空白处和句号之后不算。
fn has_context(context: &str) -> bool {
    context.rsplit(['。', '！', '？', '!', '?', '…', '\n']).next().is_some_and(|s| s.chars().any(is_han))
}

#[derive(Clone, Debug)]
pub struct EngineOptions {
    pub threads: usize,
    pub beam: usize,
    /// 九宫格每个按键位置保留的路径数。
    pub width: usize,
    pub learning: bool,
    /// 记不记输入日志。没有记录文件路径时无效。
    pub journal: bool,
    /// 上屏后要不要联想下一个词。
    pub association: bool,
    /// 电脑的实体键盘：中文模式下出中文标点，打到一半敲连字符等按英文处理。
    pub hardware_keyboard: bool,
}

impl Default for EngineOptions {
    fn default() -> Self {
        // beam 6 时，10 个音节的逐键 p95 能落到 50 ms 以内，这几句首选和 beam 8 相同。
        // 手机上解码慢得多，束宽收到 4：45 句和打错字母的测试结果与 6 相同，26 键快约一成。
        let beam = if cfg!(target_os = "android") { 4 } else { 6 };
        Self { threads: 4, beam, width: 10, learning: true, journal: true, association: true, hardware_keyboard: false }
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
    /// 用掉几个按键（不算分隔符）；0 表示就是它拼音的字母数。
    pub keys: usize,
}

impl Candidate {
    /// 用掉几个按键，`units` 是它的拼音。
    fn consumed(&self, units: &[Unit]) -> usize {
        if self.keys > 0 { self.keys } else { units.iter().map(|u| u.text.len()).sum() }
    }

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
    /// 没有预编辑文字，候选是上屏后联想的下一个词。
    pub associating: bool,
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
    model: Box<dyn Backend>,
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
    /// 纠错和习惯候选自己的正确拼音。
    fixed: HashMap<String, Vec<Unit>>,
    typing: Typing,
    /// 和 `chosen` 对应的选词经过。
    picks: Vec<Pick>,
    /// 刚结束、等上屏时结算的组合。
    pending: Option<Finished>,
    journal: Option<Journal>,
    /// 正在处理输入法自己发的按键。
    auto: bool,
    /// 正在替用户按首选收尾。
    forcing: bool,
    generation: Arc<AtomicU64>,
    /// 九宫格模式，见 `t9_input`。
    t9: bool,
    /// 九宫格和自己切音节的后端里每个候选的拼音，和 `candidates` 一一对应。
    spellings: Vec<Vec<Unit>>,
    syllables: Vec<String>,
    /// 英文键盘模式：字母组成单词，不做拼音。
    english: bool,
    /// `candidates` 里是联想词。
    associating: bool,
    /// 这次上屏的是联想词，上屏后不再接着联想。
    from_association: bool,
    /// 引出联想的那段文字的末尾。
    anchor: String,
    /// 后面还有按键在排队，这次只记按键不解码。见 `handle_queued`。
    defer: bool,
    /// 按键串变了，候选还没重算。
    stale: bool,
    /// 正在用这份结果出草稿：不调用打分模型，纠错和英文补全留到定稿。
    drafting: Option<Lattice>,
    /// 最近一次草稿的候选和拼音。用户点的可能是草稿里的词，定稿里不一定还有。
    draft: Vec<(Candidate, Vec<Unit>)>,
    /// 打开了哪些模糊音，见 `sounds`。
    sounds: u32,
    /// 后端手里的个人词表是哪一版记录做的；空表示没有给过，或者学习关着。
    personal: Option<u64>,
    /// 后端个人词表里的词，它们在搜索里已经加过分。
    user_words: HashSet<String>,
}

impl Engine {
    pub fn open(model_dir: &Path, history_path: Option<&Path>, options: EngineOptions) -> Result<Self> {
        // 目录里有雾凇词表就用雾凇 + Songyan，否则是知意 Feather。
        let model: Box<dyn Backend> = if Songyan::found_in(model_dir) {
            Box::new(Songyan::load(model_dir)?)
        } else {
            Box::new(Model::load(model_dir, options.threads)?)
        };
        let segmenter = Segmenter::new(model.units());
        let history = match (options.learning, history_path) {
            (true, Some(p)) => History::open(p)?,
            _ => History::in_memory(),
        };
        let journal = history_path.map(|p| Journal::open(p.with_file_name("events.jsonl")));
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
            picks: Vec::new(),
            pending: None,
            journal,
            auto: false,
            forcing: false,
            generation: Arc::new(AtomicU64::new(0)),
            t9: false,
            spellings: Vec::new(),
            syllables: Vec::new(),
            english: false,
            associating: false,
            from_association: false,
            anchor: String::new(),
            defer: false,
            stale: false,
            drafting: None,
            draft: Vec::new(),
            sounds: 0,
            personal: None,
            user_words: HashSet::new(),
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
        if self.model.decodes_keys() {
            let _ = self.model.lattice("", "nihao", self.options.width, None);
            self.model.reset_cache();
            return;
        }
        let _ = self.model.compose("", &units, 2, 1, false, None);
        let _ = self.model.first_tokens("", &units, 4);
    }

    /// 应用返回的光标前文字。组合中它会带上未上屏的拼音，空串表示读不到，这两种情况沿用引擎自己记的上文。
    pub fn set_context(&mut self, context: &str) {
        if self.composing() || context.is_empty() {
            return;
        }
        // 光标挪到别处了，联想作废。
        if self.associating && !context.trim_end().ends_with(self.anchor.trim_end()) {
            self.reset();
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

    /// 候选栏里有没有东西可选。
    fn listing(&self) -> bool {
        self.composing() || self.associating
    }

    /// 切换英文键盘模式。切换时放弃正在输入的内容。
    pub fn set_english(&mut self, on: bool) {
        if self.english != on {
            self.reset();
            self.english = on;
        }
    }

    /// 联想期间只有选词和收起这类按键留着联想，其他按键先收起再照常处理。
    fn keeps_association(&self, key: &Key) -> bool {
        match key {
            Key::Space | Key::Escape | Key::Pick(..) | Key::Expand | Key::ToggleLearning => true,
            // 九宫格里数字是拼音键，不用来选词。
            Key::Char(c) if !self.t9 => c.to_digit(10).is_some_and(|d| self.index_in_row(digit_index(d)).is_some()),
            _ => false,
        }
    }

    /// 上屏之后按光标前文字联想下一个词：末尾是汉字联想中文，是英文字母联想英文。
    fn associate(&mut self, committed: &str) {
        let tail = self.context.trim_end_matches(' ');
        let english = match tail.chars().next_back() {
            Some(c) if is_han(c) && tail.len() == self.context.len() => false,
            Some(c) if c.is_ascii_alphabetic() => true,
            _ => return,
        };
        let context = self.context.clone();
        let Ok(words) = self.model.next_words(&context, english, "", ASSOCIATIONS, usize::MAX) else { return };
        self.reset();
        self.candidates = words
            .into_iter()
            .filter(|w| w.text.chars().all(is_han) || w.text.chars().any(|c| c.is_ascii_alphabetic()))
            .map(|w| Candidate { text: w.text, units: 0, source: "assoc", keys: 0 })
            .collect();
        self.associating = !self.candidates.is_empty();
        let skip = committed.chars().count().saturating_sub(ANCHOR_CHARS);
        self.anchor = committed.chars().skip(skip).collect();
    }

    /// 选中联想词时实际上屏的文字：英文词和前文之间补空格。
    fn association_commit(&self, word: &str) -> String {
        if word.chars().next().is_some_and(is_han) {
            return word.to_string();
        }
        let lead = if self.context.chars().next_back().is_some_and(|c| !c.is_whitespace()) { " " } else { "" };
        let trail = if self.english { " " } else { "" };
        format!("{lead}{word}{trail}")
    }

    /// 打到一半的英文原样上屏，`next` 接在后面。
    fn commit_word(&mut self, next: char) -> String {
        let mut text: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect::<String>() + &self.keys;
        self.finish(text.clone(), Vec::new(), "word", false);
        text.push(next);
        self.reset();
        text
    }

    /// 按上文补全英文单词，只给和原文不同的词。
    fn english_words(&mut self, context: &str, typed: &str, limit: usize, max_tokens: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if self.drafting.is_some() || typed.len() > MAX_ENGLISH_KEYS || !typed.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'') {
            return out;
        }
        // 多要两个，去掉和原文相同的之后还够。
        let Ok(list) = self.model.next_words(context, true, typed, limit + 2, max_tokens) else { return out };
        for s in list {
            let word = match_case(typed, &s.text);
            if !word.eq_ignore_ascii_case(typed) && !out.iter().any(|w| w.eq_ignore_ascii_case(&word)) {
                out.push(word);
                if out.len() == limit {
                    break;
                }
            }
        }
        out
    }

    /// 英文模式的候选：打过的原文在前，后面是补全。
    fn refresh_english(&mut self) {
        self.units.clear();
        let typed = self.keys.clone();
        let context = self.full_context();
        self.candidates.push(Candidate { text: typed.clone(), units: 0, source: "raw", keys: 0 });
        let words = self.english_words(&context, &typed, ENGLISH_COMPLETIONS, ENGLISH_TOKENS);
        self.candidates.extend(words.into_iter().map(|text| Candidate { text, units: 0, source: "en", keys: 0 }));
    }

    /// 本次组合敲过的全部按键。
    fn typed(&self) -> String {
        self.raw_parts.concat() + &self.keys
    }

    /// 记下退格、Esc 这些改动，用来认出打错和删掉改选。
    fn observe(&mut self, key: &Key) {
        if self.auto {
            self.typing.interrupt();
            return;
        }
        let composing = self.composing();
        match key {
            Key::Backspace if composing => self.typing.erase_composing(self.typed(), self.shown()),
            Key::Backspace => self.observe_erase(),
            Key::Escape if composing => self.typing.discard(self.typed(), self.shown()),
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
            associating: self.associating,
            learning: self.options.learning,
            expanded: self.expanded,
            grid: if self.expanded { rows.iter().skip(grid_first).take(GRID_ROWS).map(slice).collect() } else { Vec::new() },
            grid_first,
        }
    }

    /// 这个按键是否只改按键串，用不到当前候选。
    fn edits_only(&self, key: &Key) -> bool {
        match key {
            Key::Backspace => true,
            Key::Char(c) if self.english => c.is_ascii_alphabetic() || *c == '\'',
            Key::Char(c) if self.t9 => matches!(c, '1'..='9' | '\''),
            Key::Char(c) => c.is_ascii_lowercase() || *c == '\'',
            _ => false,
        }
    }

    /// 和 `handle` 相同。`more` 表示后面还有按键在排队：打字和退格只记按键，
    /// 候选留到最后一个键再算，连打时不会越积越慢。此时返回的候选不可用。
    pub fn handle_queued(&mut self, key: Key, more: bool) -> KeyResult {
        self.defer = more && self.edits_only(&key);
        let mut result = self.handle(key);
        self.defer = false;
        if !more && self.stale {
            self.flush();
            result.snapshot = self.snapshot();
        }
        result
    }

    /// 手机上分两步出候选的第一步：和 `handle_queued` 相同，但打字和退格先给不等打分模型的草稿。
    /// 之后 `drafted` 为真，要再调用一次 `settle_draft` 拿定稿；这期间来了别的按键就不用调。
    pub fn handle_draft(&mut self, key: Key, more: bool) -> KeyResult {
        if more || self.english || !self.edits_only(&key) {
            return self.handle_queued(key, more);
        }
        self.defer = true;
        let mut result = self.handle(key);
        self.defer = false;
        if self.stale {
            self.show_draft();
            result.snapshot = self.snapshot();
        }
        result
    }

    /// 现在的候选是草稿。
    pub fn drafted(&self) -> bool {
        self.stale && !self.draft.is_empty()
    }

    /// 第二步：算出定稿。
    pub fn settle_draft(&mut self) -> KeyResult {
        self.flush();
        KeyResult { handled: true, commit: None, snapshot: self.snapshot() }
    }

    fn show_draft(&mut self) {
        self.sync_personal();
        let context = self.full_context();
        self.drafting = self.model.draft(&context, &self.keys);
        // 给不出草稿时直接算定稿。
        let ready = self.drafting.is_some();
        self.refresh();
        self.drafting = None;
        if ready {
            self.draft = self.candidates.iter().cloned().zip(self.spellings.iter().cloned()).collect();
            self.stale = true;
        }
    }

    /// 提前算好打这个键之后的结果，不改动当前输入。手指按下但还不确定算不算数时用。
    pub fn prepare(&mut self, c: char) {
        let types = if self.t9 { matches!(c, '2'..='9') } else { c.is_ascii_lowercase() };
        if !types || self.english || !self.model.decodes_keys() {
            return;
        }
        self.sync_personal();
        let context = self.full_context();
        let keys = format!("{}{c}", self.keys);
        let _ = self.model.lattice(&context, &keys, self.options.width, None);
    }

    /// 这次刷新用的解码结果：出草稿时是现成的，否则现算。
    fn decode(&mut self, context: &str) -> Lattice {
        if let Some(lattice) = &mut self.drafting {
            return std::mem::take(lattice);
        }
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let cancel = Some((self.generation.as_ref(), generation));
        self.model.lattice(context, &self.keys, self.options.width, cancel).unwrap_or_default()
    }

    /// 补算排队期间没解码的按键。
    fn flush(&mut self) {
        if self.stale {
            self.defer = false;
            self.refresh();
        }
    }

    /// 输入法自己发的按键（切换应用、切换布局时收尾），不当作用户的习惯。
    pub fn handle_auto(&mut self, key: Key) -> KeyResult {
        self.auto = true;
        let result = self.handle(key);
        self.auto = false;
        result
    }

    pub fn handle(&mut self, key: Key) -> KeyResult {
        // 选词、翻页这类操作看的是候选，先补上。
        if !self.edits_only(&key) {
            self.flush();
        }
        self.draft.clear();
        if self.associating && !self.keeps_association(&key) {
            self.reset();
        }
        if !self.english {
            self.observe(&key);
        }
        let how = match key {
            Key::Backspace => Some("backspace"),
            Key::Escape => Some("escape"),
            _ => None,
        };
        let dropping = how.filter(|_| !self.auto && !self.english && self.composing());
        let t9_result = if self.t9 && !self.english { self.t9_key(&key) } else { None };
        let result = match t9_result {
            Some(result) => result,
            None => self.press(key),
        };
        if let Some(how) = dropping
            && !self.composing()
            && result.commit.is_none()
        {
            self.log_abandon(how);
        }
        result
    }

    /// 除九宫格专有的按键以外的处理。
    fn press(&mut self, key: Key) -> KeyResult {
        let mut commit = None;
        let handled = match key {
            Key::Char(c)
                if self.typing_on_keyboard()
                    && self.composing()
                    && (starts_literal(c) || (self.literal() && (c.is_ascii_alphanumeric() || c == '\''))) =>
            {
                self.keys.push(c);
                self.refresh();
                true
            }
            Key::Char(c) if self.typing_on_keyboard() && !self.composing() && typed_punct(c, &self.context).is_some() => {
                commit = typed_punct(c, &self.context);
                true
            }
            Key::Char(c) if self.english && (c.is_ascii_alphabetic() || (c == '\'' && !self.keys.is_empty())) => {
                self.keys.push(c);
                self.refresh();
                true
            }
            Key::Char(c) if !self.english && (c.is_ascii_lowercase() || c == '\'') => {
                if c == '\'' && self.keys.is_empty() {
                    false
                } else {
                    self.keys.push(c);
                    self.refresh();
                    true
                }
            }
            Key::Char(c) if c.is_ascii_digit() && self.listing() => {
                let idx = digit_index(c.to_digit(10).unwrap_or_default());
                // 英文里数字常是单词的一部分（mp3），没有对应候选时和词一起上屏。
                commit = if self.english && !self.associating && self.index_in_row(idx).is_none() {
                    Some(self.commit_word(c))
                } else {
                    self.select(idx)
                };
                true
            }
            Key::Char(c) if self.english && self.composing() => {
                commit = Some(self.commit_word(c));
                true
            }
            Key::Char(c) if self.composing() => {
                // 其他可见字符：整段按首选上屏，这个字符接在后面，一起记进上文。
                let mut text = self.commit_first();
                if let Some(done) = self.pending.as_mut() {
                    done.end = "punct";
                }
                if self.typing_on_keyboard() {
                    // 可见字符都由输入法上屏，放给应用的话会插在没上屏的拼音中间。
                    let before = format!("{}{text}", self.context);
                    match typed_punct(c, &before) {
                        Some(mark) => text.push_str(&mark),
                        None => text.push(c),
                    }
                    commit = Some(text);
                    true
                } else {
                    text.push(punct(c).unwrap_or(c));
                    commit = Some(text);
                    punct(c).is_some()
                }
            }
            Key::Char(c) => {
                // 交给应用的数字等也记进上文，读不到光标前文字时靠它认出 "3.14"。
                if self.typing_on_keyboard() {
                    self.context.push(c);
                }
                false
            }
            Key::Backspace if self.composing() => {
                if self.keys.is_empty() {
                    self.chosen.pop();
                    self.picks.pop();
                    if let Some(raw) = self.raw_parts.pop() {
                        self.keys = raw;
                    }
                } else {
                    self.keys.pop();
                }
                self.refresh();
                true
            }
            Key::Space if self.listing() => {
                commit = self.select(self.highlight);
                true
            }
            Key::Enter if self.composing() => {
                let raw: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect::<String>() + &self.keys;
                self.finish(raw.clone(), Vec::new(), "enter", false);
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
            Key::Escape if self.listing() => {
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
            Key::Expand if self.listing() => {
                self.expanded = !self.expanded && self.rows().len() > 1;
                true
            }
            Key::Pick(row, idx) if self.listing() => {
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
                        Some(units) if matches!(c.source, "fix" | "habit") => units.clone(),
                        _ if self.model.decodes_keys() => {
                            self.index_in_row(self.highlight).and_then(|i| self.spellings.get(i).cloned()).unwrap_or_default()
                        }
                        _ => self.units[..c.units.min(self.units.len())].to_vec(),
                    };
                    self.history.delete(&units, &c.text);
                    self.history.forget_inputs(&self.keys, &unit_key(&units), &c.text);
                    self.log_forget(&self.keys.clone(), &c.text, &unit_key(&units));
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
        let from_association = self.from_association;
        self.from_association = false;
        if let Some(text) = &commit {
            if let Some(mut done) = self.pending.take() {
                if self.auto {
                    done.end = "auto";
                }
                self.settle(done, text.chars().count());
            }
            self.context.push_str(text);
            let keep: String = self.context.chars().rev().take(64).collect::<Vec<_>>().into_iter().rev().collect();
            self.context = keep;
            // 打字上屏后联想一次；选中联想词后停住，不再推荐后续的词。
            if self.options.association && !from_association && !self.composing() {
                self.associate(text);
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
        self.picks.clear();
        self.spellings.clear();
        self.syllables.clear();
        self.page = 0;
        self.highlight = 0;
        self.expanded = false;
        self.associating = false;
        self.anchor.clear();
        self.stale = false;
        self.draft.clear();
    }

    /// 把整段按首选上屏。首选可能只覆盖前几个音节，要接着选剩下的部分。
    fn commit_first(&mut self) -> String {
        self.forcing = true;
        let mut committed = None;
        while committed.is_none() && self.index_in_row(0).is_some() {
            committed = self.select(0);
        }
        self.forcing = false;
        committed.unwrap_or_else(|| {
            // 剩余拼音已经退格删光，只剩之前选出的部分。
            let text: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect();
            self.finish(text.clone(), Vec::new(), "punct", false);
            self.reset();
            text
        })
    }

    /// 选当前页第 idx 个候选。返回需要上屏的文字（整段完成时）。
    fn select(&mut self, idx: usize) -> Option<String> {
        let index = self.index_in_row(idx)?;
        self.select_at(index)
    }

    fn select_at(&mut self, index: usize) -> Option<String> {
        let c = self.candidates.get(index)?.clone();
        if self.associating {
            let text = self.association_commit(&c.text);
            if !self.auto {
                self.log_association(index, &c.text);
            }
            self.reset();
            self.typing.interrupt();
            self.from_association = true;
            self.last_word = Some(c.text);
            return Some(text);
        }
        let shown = self.shown();
        self.draft.clear();
        if c.units == 0 {
            // 原文和英文候选：直接上屏。英文键盘选词后带一个空格。
            let mut raw: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect::<String>() + &c.text;
            self.add_pick(self.keys.clone(), &c, String::new(), index, shown);
            self.finish(raw.clone(), Vec::new(), "select", true);
            if self.english {
                raw.push(' ');
            }
            self.reset();
            return Some(raw);
        }
        let fixed = if matches!(c.source, "fix" | "habit") { self.fixed.get(&c.text).cloned() } else { None };
        let is_fix = fixed.is_some();
        let used: Vec<Unit> = match fixed {
            Some(units) => units,
            None if self.t9 || self.model.decodes_keys() => self.spellings.get(index)?.clone(),
            None => self.units[..c.units.min(self.units.len())].to_vec(),
        };
        // 消耗掉这些单位对应的按键，分隔符一起去掉。九宫格里一个字母同样对应一个按键。
        // 纠错和习惯候选的拼音和按键可能对不上，它们总是吃掉全部按键。
        let consumed = c.consumed(&used);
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
        if c.source == "fix" && self.options.learning {
            self.history.record_input(&self.keys, &c.text, &unit_key(&used), true);
        }
        let rest = self.keys[cut..].trim_start_matches('\'').to_string();
        let segment = self.keys[..self.keys.len() - rest.len()].to_string();
        self.add_pick(segment.clone(), &c, unit_key(&used), index, shown);
        self.chosen.push((c.text.clone(), used));
        self.raw_parts.push(segment);
        self.keys = rest;
        if self.keys.is_empty() {
            let text: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect();
            let all_units: Vec<Unit> = self.chosen.iter().flat_map(|(_, u)| u.iter().cloned()).collect();
            let mut records = Vec::new();
            if self.options.learning {
                let prev2: String = self.context.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
                // 整段和每个分次选出的部分都记下来。
                let mut prev_word = self.previous_word();
                self.history.record(&all_units, &text, &prev2, prev_word.as_deref());
                records.push(Learned { units: all_units, text: text.clone(), prev_word: prev_word.clone() });
                if self.chosen.len() > 1 {
                    let mut before = prev2;
                    for (t, u) in &self.chosen {
                        self.history.record(u, t, &before, prev_word.as_deref());
                        records.push(Learned { units: u.clone(), text: t.clone(), prev_word });
                        before = t.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
                        prev_word = Some(t.clone());
                    }
                }
            }
            self.last_word = self.chosen.last().map(|(t, _)| t.clone());
            self.finish(text.clone(), records, "select", true);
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
            self.stale = false;
            return;
        }
        self.stale = self.defer;
        if self.stale {
            return;
        }
        if self.english {
            self.refresh_english();
            return;
        }
        if self.literal() {
            self.units.clear();
            self.spellings.clear();
            self.syllables.clear();
            self.candidates.push(Candidate { text: self.keys.clone(), units: 0, source: "raw", keys: 0 });
            return;
        }
        self.sync_personal();
        if self.t9 {
            self.refresh_t9();
        } else if self.model.decodes_keys() {
            self.refresh_keys();
        } else {
            self.refresh_pinyin();
        }
        self.apply_habits();
    }

    /// 个人记录变过，就把新的个人词表和常按错的键交给自己搜词的后端。
    fn sync_personal(&mut self) {
        if !self.model.decodes_keys() {
            return;
        }
        let wanted = self.options.learning.then(|| self.history.version());
        if self.personal == wanted {
            return;
        }
        let (words, slips) =
            if wanted.is_some() { (self.history.user_words(), self.history.slips()) } else { (Vec::new(), Vec::new()) };
        self.user_words = words.iter().map(|w| w.text.clone()).collect();
        self.model.set_user_words(&words);
        self.model.set_slips(&slips);
        self.personal = wanted;
    }

    /// 打开哪些模糊音，每一位的意思见 `sounds`。
    pub fn set_sounds(&mut self, flags: u32) {
        if self.sounds != flags {
            self.sounds = flags;
            self.model.set_sounds(flags);
        }
    }

    /// 按引擎切出的拼音组候选（Feather 后端的全拼）。
    fn refresh_pinyin(&mut self) {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let segs = self.segmenter.segment(&self.keys);
        let Some(units) = segs.first().cloned() else {
            // 切不出拼音时多半在打英文：原文在前，后面是补全。
            self.units.clear();
            self.candidates.push(Candidate { text: self.keys.clone(), units: 0, source: "raw", keys: 0 });
            if self.chosen.is_empty() && self.keys.len() >= 2 {
                let typed = self.keys.clone();
                let context = self.full_context();
                let words = self.english_words(&context, &typed, ENGLISH_COMPLETIONS, ENGLISH_TOKENS);
                self.candidates.extend(words.into_iter().map(|text| Candidate { text, units: 0, source: "en", keys: 0 }));
            }
            self.apply_corrections();
            self.suggest_fix();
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
            if chars > units.len() || !self.model.text_matches(&e.text, &entry_units) {
                continue;
            }
            if chars == units.len() {
                let bonus = (PERSONAL_WEIGHT * (*w as f32).ln_1p()).min(PERSONAL_CAP);
                ranking.personal.entry(e.text.clone()).or_insert(bonus);
            }
            let pinned = fresh || chars >= 3 || follows(&e.text) || e.prev2 == prev2;
            if ready && pinned {
                if !out.iter().any(|c| c.text == e.text) {
                    out.push(Candidate { text: e.text.clone(), units: chars, source: "user", keys: 0 });
                }
            } else if chars == units.len() && !contested.iter().any(|(t, _)| *t == e.text) {
                contested.push((e.text.clone(), ready));
            }
        }

        // 2. 模型整句。超过一次能处理的长度时，只解码开头一段，用户选完后继续。
        let cancel = Some((self.generation.as_ref(), generation));
        let window = &units[..units.len().min(self.model.max_slots())];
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
            if alt.len() <= self.model.max_slots() {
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
                        self.model.char_allows(ch, window[start + i].kind, &window[start + i].text)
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
                out.push(Candidate { text: s.text.clone(), units: window.len(), source: learned_source(&s.text), keys: 0 });
            }
        }
        // 比分没进前几名的个人记录也要选得到。
        for (text, _) in contested.iter().filter(|(_, ready)| *ready) {
            if !out.iter().any(|c| c.text == *text) {
                out.push(Candidate { text: text.clone(), units: units.len(), source: "user", keys: 0 });
            }
        }
        // 这串字母也可能是英文：原文和补全排在整句后面。前面没有汉字候选时不加，免得占了首选。
        if !out.is_empty()
            && self.chosen.is_empty()
            && MIXED_KEYS.contains(&self.keys.len())
            && self.keys.bytes().all(|b| b.is_ascii_alphabetic())
        {
            let typed = self.keys.clone();
            let words = self.english_words(&context, &typed, MIXED_COMPLETIONS, 1);
            out.push(Candidate { text: typed, units: 0, source: "raw", keys: 0 });
            out.extend(words.into_iter().map(|text| Candidate { text, units: 0, source: "en", keys: 0 }));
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
                words.push(Candidate { text, units: n, source: "word", keys: 0 });
            } else {
                chars.push(Candidate { text, units: 1, source: "char", keys: 0 });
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
                target.insert(at, Candidate { text: e.text.clone(), units: n, source: "user", keys: 0 });
            }
        }
        for c in words.into_iter().chain(chars) {
            if !out.iter().any(|o| o.text == c.text && o.units == c.units) {
                out.push(c);
            }
        }
        if out.is_empty() {
            out.push(Candidate { text: self.keys.clone(), units: 0, source: "raw", keys: 0 });
        }
        self.candidates = out;
        self.prefer_common_chars();
        self.apply_corrections();
        self.suggest_fix();
    }

    /// 让单字好选。
    /// 按键本来能读成完整音节时，拆开硬凑的词（`gang` 当成 gan g 的“尴尬”）排到单字后面。
    /// 全拼里同音词很多时（`lishi`），先列几个词就轮到常用单字，其余的词再往后。
    /// 分次选字时，剩下的单字按本身常不常用排，不按和刚选出的字连得顺不顺排：
    /// `gangge` 选了“刚”之后，“哥”要排在“给”“跟”和简拼词前面。
    /// 以前也是接在同一个字词后面选的单字排最前；在别处选过的只加一点分，压不过常用得多的字。
    fn prefer_common_chars(&mut self) {
        let aligned = self.t9 || self.model.decodes_keys();
        let letters = self.keys.bytes().filter(|&b| b != b'\'').count();
        // 开头连续的完整音节一共占多少个字母。
        let readable: usize = match sounds::lengths(&self.units, &self.keys.replace('\'', ""), self.sounds) {
            Some(lengths) => self.units.iter().zip(lengths).take_while(|(u, _)| u.kind == 'f').map(|(_, n)| n).sum(),
            None => self.units.iter().take_while(|u| u.kind == 'f').map(|u| u.text.len()).sum(),
        };
        // 每个候选：(是否用掉全部按键, 是不是硬凑的词, 单字时的 (字, 拼音单位))。
        let shapes: Vec<(bool, bool, Option<(char, &Unit)>)> = self
            .candidates
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let units: &[Unit] = if aligned {
                    self.spellings.get(i).map_or(&[], Vec::as_slice)
                } else {
                    &self.units[..c.units.min(self.units.len())]
                };
                let consumed = c.consumed(units);
                let covers = if aligned { consumed == letters } else { c.units == self.units.len() };
                let forced = c.source == "word" && !covers && consumed <= readable && units.iter().any(|u| u.kind != 'f');
                let mut chars = c.text.chars();
                let single = match (chars.next(), chars.next(), units) {
                    (Some(ch), None, [unit]) => Some((ch, unit)),
                    _ => None,
                };
                (covers, forced, single)
            })
            .collect();
        // 有读全的单字时，没打完的读法（ge 当成 gei 的“给”）不往前提。
        let has_full = shapes.iter().any(|(covers, _, single)| *covers && single.is_some_and(|(_, u)| u.kind == 'f'));
        let previous = self.chosen.last().map(|(text, _)| text.as_str());
        // 还没选过字时的分组：0 整句和靠前的词，1 靠前的单字，2 其余的词，3 其余的单字。
        // 九宫格的单字混着好几种读法，靠前的不一定是要的，不提。
        let interleave = !self.t9 && self.model.decodes_keys() && self.units.first().is_some_and(|u| u.kind == 'f');
        let mut seen: HashMap<usize, usize> = HashMap::new();
        let opening: Vec<u8> = self
            .candidates
            .iter()
            .zip(&shapes)
            .map(|(c, &(_, forced, _))| {
                let (limit, early, late) = match c.source {
                    "word" if interleave && !forced => (LEADING_WORDS, 0, 2),
                    "char" if interleave => (LEADING_CHARS, 1, 3),
                    _ => return 0,
                };
                let count = seen.entry(c.units).or_default();
                *count += 1;
                if *count <= limit { early } else { late }
            })
            .collect();
        // (分组, 组内的分)。0 个人记录，1 正好读这个音的单字，2 其他，3 只用掉一部分按键的单字，4 硬凑的词。
        let ranks: Vec<(u8, f32)> = self
            .candidates
            .iter()
            .zip(&shapes)
            .zip(opening)
            .map(|((c, &(covers, forced, single)), opening)| {
                if forced {
                    return (4, 0.0);
                }
                let Some(previous) = previous else { return (opening, 0.0) };
                let blurred = |u: &Unit| self.sounds != 0 && !self.t9 && u.kind == 'f' && !self.keys.starts_with(&u.text);
                let common = |(ch, u): (char, &Unit)| {
                    self.model.commonness(ch, u.kind, &u.text) - if blurred(u) { BLURRED_CHAR } else { 0.0 }
                };
                match single {
                    Some(s) if covers && (!has_full || s.1.kind == 'f') => {
                        let pair = self.history.pair_weight(previous, &c.text) as f32;
                        if pair > 0.0 { (0, pair) } else { (1, common(s) + self.personal_bonus(&c.text, s.1)) }
                    }
                    None if c.source == "user" && covers => (0, f32::INFINITY),
                    Some(_) if c.source == "user" => (3, f32::INFINITY),
                    Some(s) if c.source == "char" => (3, common(s)),
                    _ => (2, 0.0),
                }
            })
            .collect();
        let mut order: Vec<usize> = (0..self.candidates.len()).collect();
        order.sort_by(|&a, &b| ranks[a].0.cmp(&ranks[b].0).then_with(|| ranks[b].1.total_cmp(&ranks[a].1)));
        self.candidates = order.iter().map(|&i| self.candidates[i].clone()).collect();
        if aligned {
            self.spellings = order.iter().map(|&i| self.spellings[i].clone()).collect();
        }
    }

    /// 这个单字按这个读音选过的次数折成的加分。
    fn personal_bonus(&self, text: &str, unit: &Unit) -> f32 {
        let found = self.history.lookup(std::slice::from_ref(unit));
        let weight = found.iter().find(|(e, _)| e.text == text).map_or(0.0, |(_, w)| *w as f32);
        (PERSONAL_WEIGHT * weight.ln_1p()).min(PERSONAL_CAP)
    }

    /// 当前拼音是不是全由完整音节组成。
    fn well_formed(&self) -> bool {
        !self.units.is_empty() && self.units.iter().all(|u| u.kind == 'f')
    }

    /// 把一个纠错或习惯候选放到第 `at` 位；它本来更靠前时留在原处。
    fn insert_candidate(&mut self, at: usize, text: &str, units: Vec<Unit>, source: &'static str) {
        let aligned = self.t9 || self.model.decodes_keys();
        let at = match self.candidates.iter().position(|c| c.text == text) {
            Some(found) => {
                self.candidates.remove(found);
                if aligned {
                    self.spellings.remove(found);
                }
                at.min(found)
            }
            None => at.min(self.candidates.len()),
        };
        self.candidates.insert(at, Candidate { text: text.to_string(), units: units.len(), source, keys: 0 });
        if aligned {
            self.spellings.insert(at, units.clone());
        }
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
            self.insert_candidate(at, &input.text, parse_units(&input.pinyin), "fix");
        }
    }

    /// 把末两个字母换回来后是不是全由完整音节组成。
    fn tail_swapped(&self) -> bool {
        let mut bytes = self.keys.clone().into_bytes();
        let n = bytes.len();
        if n < 2 {
            return false;
        }
        bytes.swap(n - 2, n - 1);
        String::from_utf8(bytes)
            .ok()
            .and_then(|keys| self.segmenter.segment(&keys).into_iter().next())
            .is_some_and(|units| units.iter().all(|u| u.kind == 'f'))
    }

    /// 第一次打错、还没有记录时，允许按错键再解一遍，把更像话的读法给出来。
    fn suggest_fix(&mut self) {
        let letters = self.keys.bytes().filter(u8::is_ascii_lowercase).count();
        if self.drafting.is_some() {
            return;
        }
        if !FIX_LETTERS.contains(&letters)
            || !self.keys.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'')
            || !self.history.corrections(&self.keys).is_empty()
        {
            return;
        }
        // 全是声母的简拼不纠错。
        if !self.units.is_empty() && self.units.iter().all(|u| u.kind != 'f') {
            return;
        }
        let fragments = self.units.split_last().is_some_and(|(_, head)| head.iter().any(|u| u.kind != 'f'));
        // 只有最后一个音节没打完时多半还在打字，只认字母打反。
        // n、g 是韵尾，打反很常见（jintain）；别的字母要换回末两位能拼通才看，并且不抢首位。
        let typing_next = !fragments && self.units.last().is_some_and(|u| u.kind != 'f');
        let nasal = self.keys.ends_with(['n', 'g']);
        if typing_next && !nasal && !self.tail_swapped() {
            return;
        }
        let context = self.full_context();
        let generation = self.generation.load(Ordering::Relaxed);
        let cancel = Some((self.generation.as_ref(), generation));
        let original = self
            .candidates
            .iter()
            .find(|c| c.units > 0 && c.units == self.units.len())
            .map(|c| c.text.clone());
        let budget = if letters <= ONE_ERROR_LETTERS { 1 } else { 2 };
        let Ok(lattice) = self.model.fuzzy(&context, &self.keys, FIX_WIDTH, budget, cancel) else { return };
        let ranking = Ranking::new(&context, COMMON_WEIGHT);
        let value = |h: &Hit| h.score + ranking.bonus(&h.text, h.units.len());
        // 原读法的分：搜索里一处不改的最好结果，和现在的首选，取高的那个。
        let mut plain = lattice.sentences.iter().filter(|h| h.errors == 0).map(&value).max_by(f32::total_cmp);
        if let Some(text) = &original
            && let Ok(scores) = self.model.lm_score(&context, std::slice::from_ref(text))
        {
            let short = self.units.iter().filter(|u| u.kind != 'f').count();
            let score = scores[0] + ranking.bonus(text, self.units.len()) - FIX_SHORT_COST * short as f32;
            plain = Some(plain.map_or(score, |p| p.max(score)));
        }
        let mut fixes: Vec<(f32, &Hit)> = lattice
            .sentences
            .iter()
            .filter(|h| h.errors > 0 && Some(&h.text) != original.as_ref())
            // 末尾还在打字时只认字母打反：别的改法等于把刚敲的字母扔掉。
            .filter(|h| !typing_next || same_letters(&self.keys, &h.units))
            .map(|h| (value(h), h))
            .filter(|(v, h)| *v >= FIX_FLOOR * h.units.len() as f32)
            .collect();
        fixes.sort_by(|a, b| b.0.total_cmp(&a.0));
        let Some(&(best, _)) = fixes.first() else { return };
        // 打不成拼音的串没有原读法，纠错直接排第一。
        let gain = plain.map_or(f32::INFINITY, |p| best - p);
        if gain < FIX_CLOSE {
            return;
        }
        // 拼不成拼音、又是某个英文单词开头的串（devi）多半在打英文，纠错词排到最后。
        let english = self.units.is_empty()
            && self.model.next_words(&context, true, &self.keys, 1, 1).is_ok_and(|words| !words.is_empty());
        let at = if english {
            self.candidates.len()
        } else if gain >= FIX_LEAD && (!typing_next || nasal) {
            0
        } else {
            1
        };
        let chosen: Vec<(String, Vec<Unit>)> = fixes
            .iter()
            .take_while(|(v, _)| *v >= best - FIX_SPREAD && plain.is_none_or(|p| *v - p >= FIX_CLOSE))
            .take(MAX_FIXES)
            .map(|(_, h)| (h.text.clone(), h.units.clone()))
            .collect();
        for (offset, (text, units)) in chosen.into_iter().enumerate() {
            self.insert_candidate(at + offset, &text, units, "fix");
        }
    }

    fn full_context(&self) -> String {
        let chosen: String = self.chosen.iter().map(|(t, _)| t.as_str()).collect();
        format!("{}{}", self.context, chosen)
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    /// 清空个人记录和输入日志。
    pub fn clear_history(&mut self) {
        self.history.clear();
        self.typing.clear();
        if let Some(journal) = &self.journal {
            journal.clear();
        }
    }

    pub fn set_journal(&mut self, on: bool) {
        self.options.journal = on;
    }

    /// 多个应用共用一个引擎进程时（Windows），请求方换了就丢掉组合中的内容和上文。
    pub fn switch_client(&mut self, client: u64) {
        if self.client != client {
            self.client = client;
            self.reset();
            self.clear_context();
        }
    }

    pub fn set_association(&mut self, on: bool) {
        self.options.association = on;
        if !on && self.associating {
            self.reset();
        }
    }

    pub fn set_hardware_keyboard(&mut self, on: bool) {
        self.options.hardware_keyboard = on;
    }

    /// 实体键盘上的中文输入。
    fn typing_on_keyboard(&self) -> bool {
        self.options.hardware_keyboard && !self.english && !self.t9
    }

    /// 打到一半的内容里有连字符、大写字母等，整段按英文处理。
    fn literal(&self) -> bool {
        self.typing_on_keyboard() && self.keys.chars().any(starts_literal)
    }

    /// 换了应用后，之前的上文和上一个词都不再有效。
    pub fn clear_context(&mut self) {
        if self.associating {
            self.reset();
        }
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

/// 数字键对应当前行第几个候选，`0` 是第十个。
fn digit_index(digit: u32) -> usize {
    if digit == 0 { 9 } else { digit as usize - 1 }
}

fn pairs(units: &[Unit]) -> Vec<(char, String)> {
    units.iter().map(|u| (u.kind, u.text.clone())).collect()
}

/// 出现在拼音中间说明在打英文。
fn starts_literal(c: char) -> bool {
    c.is_ascii_uppercase() || "-_/@+=#&".contains(c)
}

/// 实体键盘打出的标点换成什么，`before` 是它前面的文字。不是标点时为空。
fn typed_punct(c: char, before: &str) -> Option<String> {
    // 小数、千分位和时间里的符号保持英文。
    if matches!(c, '.' | ',' | ':') && before.ends_with(|last: char| last.is_ascii_digit()) {
        return Some(c.to_string());
    }
    // 引号按前文里还有没有没配上的左引号决定。
    let quote = |open: char, close: char| if before.rfind(open) > before.rfind(close) { close } else { open };
    Some(match c {
        '"' => quote('“', '”').to_string(),
        '\'' => quote('‘', '’').to_string(),
        '[' => "【".to_string(),
        ']' => "】".to_string(),
        '^' => "……".to_string(),
        '_' => "——".to_string(),
        _ => punct(c)?.to_string(),
    })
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
