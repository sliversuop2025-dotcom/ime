//! 按按键位置分桶的束搜索：词表给出在每个位置结束的词，语法分和词频先剪枝，
//! 活下来的整段文字交给 Songyan 打分。全拼、九宫格和按错键共用同一套步骤，只是边不同。

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ffi::CString;

use anyhow::Result;

use super::dict::Dict;
use super::ffi::Scorer;
use crate::fuzzy;
use crate::lattice::{Hit, Lattice};
use crate::segment::Unit;
use crate::t9::{Pattern, initial_len, to_digits};

/// 最长的音节拼写，如 zhuang。
const LONGEST: usize = 6;
/// 每个起点保留的字典树位置。
const FRONTIER: usize = 3000;
/// 语法分和打分模型看到的上文字数。
const GRAMMAR_TAIL: usize = 8;
const CONTEXT_TAIL: usize = 64;
/// 一次最多解码多少个按键。
pub const MAX_KEYS: usize = 64;

/// 每个按键位置保留的路径数。
const WIDTH: usize = 8;
/// 一段按键最多查多少个词。
const WORDS: usize = 32;
/// 每个起点进入总排序的扩展数。
const QUOTA: usize = 48;
/// 每个按键交给打分模型的整段文字数。
const TOTAL: usize = 128;
/// 词频对数的权重。
const LAM: f32 = 0.2;
/// 语法分的权重。
const GAMMA: f32 = 0.3;
/// 打分之前比较扩展时按字数打的折扣。
const NU: f32 = 2.0;
/// 每用一个词条加的分。
const WORD: f32 = -2.0;
/// 只打声母的扣分。
const ABBREVIATION: f32 = -2.5;
/// 末尾音节还没打完的扣分。
const UNFINISHED: f32 = -3.0;
/// 按错键的搜索里只打声母的扣分，和 `lattice.rs` 一致。
const FIX_ABBREVIATION: f32 = -8.0;
/// 按错键的搜索每组保留的路径数，以及最后交给模型的条数。
const FIX_GROUP: usize = 16;
const FIX_SCORED: usize = 32;
/// 长句每多一个键都要给整句重新打分，耗时随长度涨。超过这么多键后，先只看词频：
/// 改过的读法要比原样的读法高出 `FIX_LONG_GAP` 才交给模型，否则当作没打错。
const FIX_LONG_KEYS: usize = 24;
const FIX_LONG_GAP: f32 = 2.0;
/// 按错键的搜索边多得多：每个起点的字典树位置和每段查的词都收窄，也不查语法分。
const FIX_FRONTIER: usize = 96;
const FIX_WORDS: usize = 8;
/// 开头候选里单字和词各打分多少个。
const OPENING_CHARS: usize = 64;
const OPENING_WORDS: usize = 32;
const SHOWN: usize = 10;

const ROOT: u32 = u32::MAX;

/// 走到某个字典树节点的一种打法。
#[derive(Clone, Copy)]
struct Match {
    node: u32,
    /// 词开始的位置。
    start: u16,
    /// 最后一个音节从哪个位置开始，以及前一段在那个位置表里的序号。
    from: u16,
    back: u32,
    /// 最后一个音节敲了几个字母。
    typed: u8,
    full: bool,
    errors: u8,
    /// 这个词里有没打完或只打声母的音节。
    short: bool,
    penalty: f32,
}

/// 从位置 `from` 读一个音节。
#[derive(Clone, Copy)]
struct Edge {
    from: usize,
    lo: u16,
    hi: u16,
    typed: u8,
    full: bool,
    errors: u8,
    penalty: f32,
}

#[derive(Clone, Default)]
struct Path {
    text: String,
    /// 打分模型的分加上 `prior`。
    score: f32,
    /// 词频、语法和扣分。
    prior: f32,
    /// 只有扣分部分。
    penalty: f32,
    units: Vec<Unit>,
    errors: u8,
    short: bool,
}

struct Extension {
    text: String,
    prior: f32,
    penalty: f32,
    estimate: f32,
    errors: u8,
    short: bool,
    complete: bool,
    /// (起点, 那个位置上的第几条路径)。
    parent: (u16, u32),
    last: Match,
}

#[derive(Default)]
struct Lane {
    frontiers: Vec<Vec<Match>>,
    buckets: Vec<Vec<Path>>,
}

impl Lane {
    fn new() -> Self {
        Self { frontiers: vec![Vec::new()], buckets: vec![vec![Path::default()]] }
    }
}

struct Weights {
    lam: f32,
    nu: f32,
    words: usize,
    grammar: bool,
}

#[derive(Default)]
pub struct Decoder {
    context: String,
    keys: String,
    t9: bool,
    lane: Lane,
    fix: FixCache,
}

/// 上一次纠错搜到的各个位置，下一键接着用。
#[derive(Default)]
struct FixCache {
    context: String,
    keys: String,
    budget: u8,
    lane: Lane,
}

fn descending(a: f32, b: f32) -> Ordering {
    b.total_cmp(&a)
}

pub fn tail(text: &str, chars: usize) -> &str {
    match text.char_indices().rev().nth(chars.saturating_sub(1)) {
        Some((at, _)) => &text[at..],
        None => text,
    }
}

/// 解码只看得到上文末尾这一段。
pub fn context_of(text: &str) -> &str {
    tail(text, CONTEXT_TAIL)
}

fn unit(dict: &Dict, m: &Match, syllable: u16) -> Unit {
    let spelling = dict.syllable(syllable);
    if m.full {
        Unit { kind: 'f', text: spelling.to_string() }
    } else {
        Unit { kind: 'p', text: spelling[..(m.typed as usize).min(spelling.len())].to_string() }
    }
}

/// 一个词从头到尾每个音节的读法。
fn units_of(dict: &Dict, lane: &Lane, last: &Match, out: &mut Vec<Unit>) {
    let from = out.len();
    let mut current = *last;
    loop {
        out.push(unit(dict, &current, dict.node(current.node).syllable));
        if current.back == ROOT {
            break;
        }
        current = lane.frontiers[current.from as usize][current.back as usize];
    }
    out[from..].reverse();
}

/// 沿着 `edges` 走到 `target` 的全部字典树位置。
fn advance(dict: &Dict, lane: &Lane, edges: &[Edge], budget: u8) -> Vec<Match> {
    let mut out = Vec::new();
    for edge in edges {
        let root = (!lane.buckets[edge.from].is_empty()).then(|| {
            let start = edge.from as u16;
            let m = Match { node: 0, start, from: start, back: ROOT, typed: 0, full: true, errors: 0, short: false, penalty: 0.0 };
            (ROOT, m)
        });
        let parents = lane.frontiers[edge.from].iter().enumerate().map(|(i, &m)| (i as u32, m));
        for (back, m) in parents.chain(root) {
            let errors = m.errors + edge.errors;
            let short = m.short || !edge.full;
            if errors > budget || (errors > 0 && short) {
                continue;
            }
            let node = dict.node(m.node);
            if node.children == 0 {
                continue;
            }
            dict.children(&node, edge.lo, edge.hi, |child, _| {
                out.push(Match {
                    node: child,
                    start: m.start,
                    from: edge.from as u16,
                    back,
                    typed: edge.typed,
                    full: edge.full,
                    errors,
                    short,
                    penalty: m.penalty + edge.penalty,
                });
            });
        }
    }
    out
}

/// 同一起点、错误数、节点只留扣分最少的打法，每个起点最多留 FRONTIER 个。
fn prune(dict: &Dict, matches: &mut Vec<Match>, cap: usize) {
    matches.sort_unstable_by(|a, b| {
        (a.start, a.errors, a.node).cmp(&(b.start, b.errors, b.node)).then(descending(a.penalty, b.penalty))
    });
    matches.dedup_by_key(|m| (m.start, m.errors, m.node));
    let mut out = Vec::with_capacity(matches.len());
    for group in matches.chunk_by(|a, b| (a.start, a.errors) == (b.start, b.errors)) {
        if group.len() <= cap {
            out.extend_from_slice(group);
            continue;
        }
        let mut ranked: Vec<(f32, Match)> = group.iter().map(|&m| (dict.node(m.node).best + m.penalty, m)).collect();
        ranked.select_nth_unstable_by(cap - 1, |a, b| descending(a.0, b.0));
        out.extend(ranked[..cap].iter().map(|&(_, m)| m));
    }
    *matches = out;
}

/// 一组打法里最好的词：(文字, 词频对数, 打法)，按词频加扣分从高到低。
fn words<'a>(dict: &'a Dict, group: &[Match], limit: usize) -> Vec<(&'a str, f32, Match)> {
    let mut ranked: Vec<(f32, Match)> = group.iter().map(|&m| (dict.node(m.node).best + m.penalty, m)).collect();
    ranked.sort_unstable_by(|a, b| descending(a.0, b.0));
    let mut best: Vec<(&str, f32, Match)> = Vec::with_capacity(limit + 1);
    let value = |w: &(&str, f32, Match)| w.1 + w.2.penalty;
    for (bound, m) in ranked {
        if best.len() == limit && bound <= value(&best[limit - 1]) {
            break;
        }
        let node = dict.node(m.node);
        for i in node.first_entry..node.first_entry + u32::from(node.entries) {
            let (text, lf) = dict.entry(i);
            let score = lf + m.penalty;
            if best.len() == limit && score <= value(&best[limit - 1]) {
                break;
            }
            if let Some(at) = best.iter().position(|w| w.0 == text) {
                if value(&best[at]) >= score {
                    continue;
                }
                best.remove(at);
            }
            let at = best.partition_point(|w| value(w) >= score);
            best.insert(at, (text, lf, m));
            best.truncate(limit);
        }
    }
    best
}

#[allow(clippy::too_many_arguments)]
fn extend(
    dict: &Dict,
    scorer: &Scorer,
    context: &str,
    lane: &Lane,
    matches: &[Match],
    complete: bool,
    budget: u8,
    weights: &Weights,
    out: &mut Vec<Extension>,
) {
    let grammar = weights.grammar && scorer.has_grammar();
    for group in matches.chunk_by(|a, b| (a.start, a.errors) == (b.start, b.errors)) {
        let start = group[0].start;
        let paths = &lane.buckets[start as usize];
        if paths.is_empty() {
            continue;
        }
        let found = words(dict, group, weights.words);
        if found.is_empty() {
            continue;
        }
        let terminated: Vec<CString> = if grammar {
            found.iter().map(|w| CString::new(w.0).unwrap_or_default()).collect()
        } else {
            Vec::new()
        };
        let mut span: Vec<Extension> = Vec::with_capacity(paths.len() * found.len());
        for (index, path) in paths.iter().enumerate() {
            let before = if grammar {
                let whole = format!("{context}{}", path.text);
                CString::new(tail(&whole, GRAMMAR_TAIL)).unwrap_or_default()
            } else {
                CString::default()
            };
            for (i, &(text, lf, last)) in found.iter().enumerate() {
                let errors = path.errors + last.errors;
                let short = path.short || last.short;
                if errors > budget || (errors > 0 && short) {
                    continue;
                }
                let gram = if grammar { scorer.grammar(&before, &terminated[i]) } else { 0.0 };
                let added = weights.lam * lf + GAMMA * gram + WORD + last.penalty;
                span.push(Extension {
                    text: format!("{}{text}", path.text),
                    prior: path.prior + added,
                    penalty: path.penalty + last.penalty,
                    estimate: path.score + added - weights.nu * text.chars().count() as f32,
                    errors,
                    short,
                    complete,
                    parent: (start, index as u32),
                    last,
                });
            }
        }
        span.sort_by(|a, b| descending(a.estimate, b.estimate));
        span.truncate(QUOTA);
        out.append(&mut span);
    }
}

fn path_of(dict: &Dict, lane: &Lane, e: Extension, lm: f32) -> Path {
    let mut units = lane.buckets[e.parent.0 as usize][e.parent.1 as usize].units.clone();
    units_of(dict, lane, &e.last, &mut units);
    Path { score: lm + e.prior, prior: e.prior, penalty: e.penalty, text: e.text, units, errors: e.errors, short: e.short }
}

/// 全拼或九宫格里结束在 `end` 的音节边。`partial` 为真时给没打完的末尾音节。
fn edges(dict: &Dict, keys: &str, end: usize, t9: bool, partial: bool) -> Vec<Edge> {
    let mut out = Vec::new();
    let pattern = Pattern::new(keys);
    for from in end.saturating_sub(LONGEST)..end {
        let span = &keys[from..end];
        if span.contains('\'') {
            continue;
        }
        let typed = span.len() as u8;
        let penalty = if partial { UNFINISHED } else { 0.0 };
        let edge = |lo: u16, hi: u16, full: bool, penalty: f32| Edge { from, lo, hi, typed, full, errors: 0, penalty };
        if t9 {
            // 左栏选定的字母和还没确定的数字混在一起：先按数字查，再逐键核对。
            let code = to_digits(span);
            let ids = if partial { dict.by_digit_prefix(&code) } else { dict.by_digits(&code) };
            for &id in ids {
                let spelling = &dict.syllable(id)[..span.len().min(dict.syllable(id).len())];
                if pattern.matches(from, spelling).is_some() {
                    out.push(edge(id, id + 1, !partial, penalty));
                }
            }
            continue;
        }
        if partial {
            let (lo, hi) = dict.starting_with(span);
            if lo < hi {
                out.push(edge(lo, hi, false, UNFINISHED));
            }
            continue;
        }
        if let Some(id) = dict.exact(span) {
            out.push(edge(id, id + 1, true, 0.0));
        }
        if span.len() == 1 || matches!(span, "zh" | "ch" | "sh") {
            let (lo, hi) = dict.starting_with(span);
            // 本身也是音节的字母（a、e、n）同样允许当声母，两种读法一起比。
            if lo < hi {
                out.push(edge(lo, hi, false, ABBREVIATION));
            }
        }
    }
    out
}

/// 按错键时每个节点（位置 * 2，最低位表示欠着一个字母）进来的边。
fn fuzzy_edges(dict: &Dict, keys: &str) -> Vec<Vec<Edge>> {
    let len = keys.len();
    let mut incoming: Vec<Vec<Edge>> = vec![Vec::new(); len * 2 + 2];
    for at in 0..len {
        if keys.as_bytes()[at] == b'\'' {
            continue;
        }
        let limit = keys[at..].find('\'').map_or(len, |i| at + i);
        for carried in 0..2 {
            if carried == 1 && at < 2 {
                continue;
            }
            for id in 0..dict.syllable_count() {
                let syllable = dict.syllable(id);
                let typed = if carried == 1 {
                    fuzzy::carried(keys, at, limit, keys.as_bytes()[at - 2], syllable).into_iter().collect()
                } else {
                    fuzzy::readings(keys, at, limit, syllable)
                };
                for t in typed {
                    // 只打声母要和声母长度一致，且后面还有按键。
                    let abbreviated = !t.full && t.end < len && t.spelling.len() == initial_len(syllable);
                    let penalty = if abbreviated { FIX_ABBREVIATION } else { t.penalty };
                    let target = t.end * 2 + usize::from(t.carries);
                    if target < incoming.len() {
                        incoming[target].push(Edge {
                            from: at * 2 + carried,
                            lo: id,
                            hi: id + 1,
                            typed: t.spelling.len() as u8,
                            full: t.full,
                            errors: u8::from(t.edited),
                            penalty,
                        });
                    }
                }
            }
        }
    }
    incoming
}

impl Decoder {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// 能用完全部按键的句子和开头的字词。同一段输入逐键推进时复用之前的位置。
    pub fn decode(&mut self, dict: &Dict, scorer: &mut Scorer, context: &str, keys: &str, t9: bool) -> Result<Lattice> {
        let context = context_of(context);
        let keys = &keys.trim_end_matches('\'')[..];
        let keys = &keys[..keys.len().min(MAX_KEYS)];
        if keys.is_empty() {
            return Ok(Lattice::default());
        }
        if self.lane.buckets.is_empty() || self.context != context || self.t9 != t9 {
            self.lane = Lane::new();
            self.keys.clear();
            self.context = context.to_string();
            self.t9 = t9;
        }
        scorer.set_context(context)?;
        let common = self.keys.bytes().zip(keys.bytes()).take_while(|(a, b)| a == b).count();
        // 最后一个位置总要重算，它决定给用户看的列表。
        let keep = common.min(keys.len() - 1);
        self.lane.frontiers.truncate(keep + 1);
        self.lane.buckets.truncate(keep + 1);
        self.keys.truncate(keep);
        let weights = Weights { lam: LAM, nu: NU, words: WORDS, grammar: true };
        let mut shown: Vec<Path> = Vec::new();
        let mut unfinished: Vec<Match> = Vec::new();
        for end in keep + 1..=keys.len() {
            let last = end == keys.len();
            if keys.as_bytes()[end - 1] == b'\'' {
                let frontier = self.lane.frontiers[end - 1].clone();
                let bucket = self.lane.buckets[end - 1].clone();
                self.lane.frontiers.push(frontier);
                self.lane.buckets.push(bucket);
                self.keys.push('\'');
                continue;
            }
            let mut complete = advance(dict, &self.lane, &edges(dict, keys, end, t9, false), 0);
            prune(dict, &mut complete, FRONTIER);
            let mut extensions = Vec::new();
            extend(dict, scorer, context, &self.lane, &complete, true, 0, &weights, &mut extensions);
            // 中间位置也带上没打完的读法，一次补几个键和逐键打的结果才一致。
            unfinished = advance(dict, &self.lane, &edges(dict, keys, end, t9, true), 0);
            prune(dict, &mut unfinished, FRONTIER);
            extend(dict, scorer, context, &self.lane, &unfinished, false, 0, &weights, &mut extensions);
            let mut paths = self.score(dict, scorer, extensions)?;
            paths.sort_by(|a, b| descending(a.0.score, b.0.score));
            if last {
                shown = paths.iter().take(SHOWN).map(|(p, _)| p.clone()).collect();
            }
            let bucket = paths.into_iter().filter(|(_, c)| *c).map(|(p, _)| p).take(WIDTH).collect();
            self.lane.frontiers.push(complete);
            self.lane.buckets.push(bucket);
            self.keys.push(keys.as_bytes()[end - 1] as char);
        }
        let openings = self.openings(dict, scorer, &unfinished)?;
        let sentences = shown.into_iter().map(|p| Hit { text: p.text, units: p.units, score: p.score, errors: 0 }).collect();
        Ok(Lattice { sentences, openings })
    }

    /// 给扩展打分，同一段文字只算一次，优先保留完整读法。
    fn score(&self, dict: &Dict, scorer: &mut Scorer, mut extensions: Vec<Extension>) -> Result<Vec<(Path, bool)>> {
        extensions.sort_by(|a, b| descending(a.estimate, b.estimate));
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut chosen: Vec<Extension> = Vec::new();
        for e in extensions {
            match seen.get(&e.text) {
                Some(&at) => {
                    if e.complete && !chosen[at].complete {
                        chosen[at] = e;
                    }
                }
                None if chosen.len() < TOTAL => {
                    seen.insert(e.text.clone(), chosen.len());
                    chosen.push(e);
                }
                None => {}
            }
        }
        let texts: Vec<&str> = chosen.iter().map(|e| e.text.as_str()).collect();
        let scores = scorer.score(&texts)?;
        Ok(chosen
            .into_iter()
            .zip(scores)
            .map(|(e, lm)| {
                let complete = e.complete;
                (path_of(dict, &self.lane, e, lm), complete)
            })
            .collect())
    }

    /// 从第一个按键起的单字和词：词在前（长的优先），单字在后。
    fn openings(&self, dict: &Dict, scorer: &mut Scorer, unfinished: &[Match]) -> Result<Vec<Hit>> {
        let mut found: HashMap<&str, (f32, Match, u16)> = HashMap::new();
        for (end, frontier) in self.lane.frontiers.iter().enumerate().skip(1) {
            add_openings(dict, frontier, end as u16, &mut found);
        }
        // 位置表第 0 项是开头，末尾位置是长度减一。多记一位会让没打完的读法盖掉读全的同一个字。
        add_openings(dict, unfinished, (self.lane.frontiers.len() - 1) as u16, &mut found);

        let mut words: Vec<(&str, f32, Match)> = Vec::new();
        let mut chars: Vec<(&str, f32, Match)> = Vec::new();
        for (text, (value, m, _)) in found {
            let list = if text.chars().nth(1).is_none() { &mut chars } else { &mut words };
            list.push((text, value, m));
        }
        for (list, limit) in [(&mut words, OPENING_WORDS), (&mut chars, OPENING_CHARS)] {
            list.sort_by(|a, b| descending(a.1, b.1).then_with(|| a.0.cmp(b.0)));
            list.truncate(limit);
        }
        words.append(&mut chars);
        let texts: Vec<&str> = words.iter().map(|w| w.0).collect();
        let scores = scorer.score(&texts)?;
        let mut out: Vec<Hit> = words
            .into_iter()
            .zip(scores)
            .map(|((text, value, m), lm)| {
                let mut units = Vec::new();
                units_of(dict, &self.lane, &m, &mut units);
                Hit { text: text.to_string(), units, score: lm + LAM * value, errors: 0 }
            })
            .collect();
        out.sort_by(|a, b| {
            let (x, y) = (a.units.len(), b.units.len());
            (x == 1).cmp(&(y == 1)).then(y.cmp(&x)).then(descending(a.score, b.score))
        });
        Ok(out)
    }

    /// 整段最多当作按错 `budget` 处的读法。中间不调用模型，只给最后活下来的整句打分。
    pub fn fuzzy(&mut self, dict: &Dict, scorer: &mut Scorer, context: &str, keys: &str, budget: u8) -> Result<Lattice> {
        let context = context_of(context);
        if keys.is_empty() || keys.len() > MAX_KEYS {
            return Ok(Lattice::default());
        }
        let incoming = fuzzy_edges(dict, keys);
        let total = keys.len() * 2;
        let weights = Weights { lam: 1.0, nu: 0.0, words: FIX_WORDS, grammar: false };
        let cache = &mut self.fix;
        // 缓存里和新串里都不是末尾的位置，进来的边完全一样，结果可以直接用。
        // 末尾位置带着没打完的读法，每次重算。
        let common = cache.keys.bytes().zip(keys.bytes()).take_while(|(a, b)| a == b).count();
        let keep = if cache.budget == budget && cache.context == context {
            common.min(cache.keys.len().saturating_sub(1)).min(keys.len() - 1)
        } else {
            0
        };
        if keep == 0 {
            cache.lane = Lane::new();
            // 节点 1 不存在（开头不欠字母）。
            cache.lane.frontiers.push(Vec::new());
            cache.lane.buckets.push(Vec::new());
            cache.context = context.to_string();
            cache.budget = budget;
        }
        cache.keys = keys.to_string();
        let lane = &mut cache.lane;
        lane.frontiers.truncate(keep * 2 + 2);
        lane.buckets.truncate(keep * 2 + 2);
        for node in keep * 2 + 2..=total {
            let at = node / 2;
            if node % 2 == 0 && keys.as_bytes()[at - 1] == b'\'' {
                let frontier = lane.frontiers[node - 2].clone();
                let bucket = lane.buckets[node - 2].clone();
                lane.frontiers.push(frontier);
                lane.buckets.push(bucket);
                continue;
            }
            let mut matches = advance(dict, lane, &incoming[node], budget);
            prune(dict, &mut matches, FIX_FRONTIER);
            let mut extensions = Vec::new();
            extend(dict, scorer, context, lane, &matches, true, budget, &weights, &mut extensions);
            extensions.sort_by(|a, b| descending(a.estimate, b.estimate));
            let mut kept = vec![0usize; usize::from(budget) + 1];
            let mut seen: HashMap<(String, u8), ()> = HashMap::new();
            let mut bucket = Vec::new();
            for e in extensions {
                let group = &mut kept[usize::from(e.errors)];
                if *group == FIX_GROUP || seen.insert((e.text.clone(), e.errors), ()).is_some() {
                    continue;
                }
                *group += 1;
                let prior = e.prior;
                let mut path = path_of(dict, lane, e, 0.0);
                path.score = prior;
                bucket.push(path);
            }
            lane.frontiers.push(matches);
            lane.buckets.push(bucket);
        }

        let mut plain = 0;
        let mut fixed = 0;
        let mut done: Vec<Path> = Vec::new();
        if keys.len() > FIX_LONG_KEYS {
            let best = |fixed: bool| {
                let priors = lane.buckets[total].iter().filter(|p| (p.errors > 0) == fixed).map(|p| p.prior);
                priors.max_by(f32::total_cmp)
            };
            // 原样读不通（没有不改的路径）时一定要看。
            if let (Some(plain), Some(fixed)) = (best(false), best(true))
                && fixed - plain < FIX_LONG_GAP
            {
                return Ok(Lattice::default());
            }
        }
        for path in &lane.buckets[total] {
            let count = if path.errors == 0 { &mut plain } else { &mut fixed };
            if *count < FIX_SCORED {
                *count += 1;
                done.push(path.clone());
            }
        }
        scorer.set_context(context)?;
        let texts: Vec<&str> = done.iter().map(|p| p.text.as_str()).collect();
        let scores = scorer.score(&texts)?;
        let mut sentences: Vec<Hit> = done
            .into_iter()
            .zip(scores)
            .map(|(p, lm)| Hit { score: lm + p.penalty, text: p.text, units: p.units, errors: p.errors })
            .collect();
        sentences.sort_by(|a, b| descending(a.score, b.score));
        let mut seen: HashMap<String, ()> = HashMap::new();
        sentences.retain(|h| seen.insert(h.text.clone(), ()).is_none());
        Ok(Lattice { sentences, openings: Vec::new() })
    }
}

/// 从第一个按键开始、结束在 `end` 的词，同一个词保留分高的打法。
fn add_openings<'a>(dict: &'a Dict, matches: &[Match], end: u16, found: &mut HashMap<&'a str, (f32, Match, u16)>) {
    for &m in matches.iter().filter(|m| m.start == 0) {
        let node = dict.node(m.node);
        for i in node.first_entry..node.first_entry + u32::from(node.entries) {
            let (text, lf) = dict.entry(i);
            let value = lf + m.penalty;
            let entry = found.entry(text).or_insert((value, m, end));
            // 同一个词能用掉更多按键时优先，其次看词频。
            if end > entry.2 || (end == entry.2 && value > entry.0) {
                *entry = (value, m, end);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// 纠错接着用上一键的结果，要和从头搜的一样：往后敲、退格、改中间、带分隔符、换上文、跨过允许两处的长度。
    #[test]
    fn fuzzy_reuse_matches_fresh_search() -> Result<()> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../models/songyan");
        if !dir.join("ice.bin").exists() {
            return Ok(());
        }
        let dict = Dict::open(&dir.join("ice.bin"))?;
        let mut scorer = Scorer::open(&dir.join("songyan_lm_18m_q4.sylm"), None)?;
        let steps = [
            ("", "jint", 1),
            ("", "jintai", 1),
            ("", "jintain", 1),
            ("", "jintaintian", 2),
            ("", "jintaintianq", 2),
            ("", "jintaintia", 1),
            ("", "jintaimtian", 2),
            ("", "jimtaimtian", 2),
            ("", "xian'zai", 1),
            ("", "xian'zaiy", 1),
            ("", "xian", 1),
            ("你好", "xian", 1),
            ("你好", "xianzia", 1),
        ];
        let mut reused = Decoder::default();
        for (context, keys, budget) in steps {
            let read = |lattice: Lattice| lattice.sentences.into_iter().map(|h| (h.text, h.errors)).collect::<Vec<_>>();
            let fresh = read(Decoder::default().fuzzy(&dict, &mut scorer, context, keys, budget)?);
            let again = read(reused.fuzzy(&dict, &mut scorer, context, keys, budget)?);
            assert_eq!(again, fresh, "{context}|{keys}");
        }
        Ok(())
    }
}
