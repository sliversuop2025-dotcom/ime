//! 在按键串上找拼音路径：解码器当语言模型做束搜索，每个字的读音必须和按键对得上。
//! 九宫格靠它同时决定音节怎么切、每个数字是哪个字母。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::Ordering;

use anyhow::Result;

use crate::model::{Cancel, LmState, Model};
use crate::segment::Unit;
use crate::t9::{Pattern, initial_len};

/// 只打声母（简拼）的一个字要扣的分。
const ABBREVIATION: f32 = -8.0;
/// 和同一位置的最好路径差这么多就不再展开。
const MARGIN: f32 = 8.0;
/// 每条路径对每个落点最多接几个 token。
const PER_NEXT: usize = 8;
/// 句首保留得多一些，它们同时是单字和词的候选。
const OPENINGS: usize = 24;
const MAX_STEPS: usize = 20;

#[derive(Clone, Debug)]
pub struct Hit {
    pub text: String,
    pub units: Vec<Unit>,
    pub score: f32,
}

#[derive(Default)]
pub struct Lattice {
    /// 能用完全部按键的句子，最好的在前。
    pub sentences: Vec<Hit>,
    /// 第一步能写出的字词，最好的在前。
    pub openings: Vec<Hit>,
}

/// 一个字在某个位置的一种打法。
#[derive(Clone)]
struct Reading {
    end: usize,
    unit: Unit,
    penalty: f32,
}

/// 一个 token 在某个位置的一种打法。
struct Step {
    id: usize,
    end: usize,
    units: Vec<Unit>,
    penalty: f32,
}

#[derive(Clone)]
struct Path {
    score: f32,
    tokens: Vec<i64>,
    units: Vec<Unit>,
}

fn readings_at(syllables: &[String], pattern: Pattern, start: usize) -> Vec<Reading> {
    let mut out: Vec<Reading> = Vec::new();
    let mut add = |end: usize, unit: Unit, penalty: f32| {
        match out.iter_mut().find(|r| r.end == end) {
            Some(r) if r.penalty < penalty => *r = Reading { end, unit, penalty },
            Some(_) => {}
            None => out.push(Reading { end, unit, penalty }),
        }
    };
    for s in syllables {
        if let Some(end) = pattern.matches(start, s) {
            add(end, Unit { kind: 'f', text: s.clone() }, 0.0);
        } else if let Some(part) = pattern.unfinished(start, s) {
            add(pattern.len(), Unit { kind: 'p', text: part.to_string() }, -0.5);
        }
        let head = initial_len(s);
        if head < s.len() {
            if let Some(end) = pattern.matches(start, &s[..head]) {
                add(end, Unit { kind: 'p', text: s[..head].to_string() }, ABBREVIATION);
            }
        }
    }
    out
}

impl Model {
    /// 某个位置上所有能写的 token。
    fn steps_at(&self, pattern: Pattern, start: usize) -> Vec<Step> {
        let chars: Vec<Vec<Reading>> = (0..self.vocab.char_count())
            .map(|c| readings_at(self.vocab.readings(c as u32), pattern, start))
            .collect();
        let mut later: HashMap<(u32, usize), Vec<Reading>> = HashMap::new();
        let mut out = Vec::new();
        for (id, seq) in self.vocab.token_chars.iter().enumerate() {
            let Some(&first) = seq.first() else { continue };
            let mut open: Vec<(usize, Vec<Unit>, f32)> = chars[first as usize]
                .iter()
                .map(|r| (r.end, vec![r.unit.clone()], r.penalty))
                .collect();
            for &c in &seq[1..] {
                if open.is_empty() {
                    break;
                }
                let mut next: Vec<(usize, Vec<Unit>, f32)> = Vec::new();
                for (end, units, penalty) in &open {
                    let at = pattern.skip(*end);
                    let list = later
                        .entry((c, at))
                        .or_insert_with(|| readings_at(self.vocab.readings(c), pattern, at));
                    for r in list.iter() {
                        let total = penalty + r.penalty;
                        let mut spelled = units.clone();
                        spelled.push(r.unit.clone());
                        match next.iter_mut().find(|n| n.0 == r.end) {
                            Some(n) if n.2 < total => *n = (r.end, spelled, total),
                            Some(_) => {}
                            None => next.push((r.end, spelled, total)),
                        }
                    }
                }
                open = next;
            }
            for (end, units, penalty) in open {
                out.push(Step { id, end: pattern.skip(end), units, penalty });
            }
        }
        out
    }

    /// 按按键位置推进：只有用掉同样多按键的路径才互相竞争。`width` 是每个位置保留的条数。
    pub fn lattice(&mut self, context: &str, keys: &str, width: usize, cancel: Cancel) -> Result<Lattice> {
        let pattern = Pattern::new(keys);
        let total = pattern.len();
        let start = pattern.skip(0);
        if start >= total {
            return Ok(Lattice::default());
        }
        if self.lm.memory.is_none() || self.lm.context != context {
            self.lm.memory = Some(self.encode_lm(context)?);
            self.lm.context = context.to_string();
            self.lm.states.clear();
        }
        // 暂时取出来，循环里还要可变借用模型。
        let memory = self.lm.memory.take().expect("刚刚填过");
        let mut states = std::mem::take(&mut self.lm.states);
        let mut used: HashSet<Vec<i64>> = HashSet::new();
        let mut buckets: Vec<Vec<Path>> = (0..=total).map(|_| Vec::new()).collect();
        buckets[start].push(Path { score: 0.0, tokens: vec![], units: vec![] });
        let mut openings: Vec<Hit> = Vec::new();
        for at in start..total {
            if cancel.is_some_and(|(flag, generation)| flag.load(Ordering::Relaxed) != generation) {
                break;
            }
            let mut live = std::mem::take(&mut buckets[at]);
            if live.is_empty() {
                continue;
            }
            live.sort_by(|a, b| b.score.total_cmp(&a.score));
            let floor = live[0].score - MARGIN;
            live.truncate(width);
            live.retain(|p| p.score >= floor && p.tokens.len() < MAX_STEPS);
            // 解码器一批里的前缀长度必须相同。
            let mut missing: BTreeMap<usize, Vec<&Path>> = BTreeMap::new();
            for path in &live {
                if !states.contains_key(&path.tokens) {
                    missing.entry(path.tokens.len()).or_default().push(path);
                }
            }
            for (len, group) in missing {
                let prefixes: Vec<(Option<&LmState>, i64)> = group
                    .iter()
                    .map(|p| match p.tokens.split_last() {
                        Some((&last, parent)) => (states.get(parent), last),
                        None => (None, 0),
                    })
                    .collect();
                let fresh = self.step_lm(&memory, &prefixes, len)?;
                let keys: Vec<Vec<i64>> = group.iter().map(|p| p.tokens.clone()).collect();
                states.extend(keys.into_iter().zip(fresh));
            }
            let steps = self.steps_at(pattern, at);
            for path in &live {
                used.insert(path.tokens.clone());
                let state = &states[&path.tokens];
                let mut by_end: HashMap<usize, Vec<(f32, &Step)>> = HashMap::new();
                for step in &steps {
                    by_end.entry(step.end).or_default().push((state.logp(step.id) + step.penalty, step));
                }
                for (end, mut scored) in by_end {
                    let keep = if path.tokens.is_empty() { OPENINGS } else { PER_NEXT };
                    if scored.len() > keep {
                        scored.select_nth_unstable_by(keep, |a, b| b.0.total_cmp(&a.0));
                        scored.truncate(keep);
                    }
                    for (value, step) in scored {
                        let mut tokens = path.tokens.clone();
                        tokens.push(step.id as i64);
                        let mut units = path.units.clone();
                        units.extend(step.units.iter().cloned());
                        if path.tokens.is_empty() {
                            openings.push(Hit { text: self.vocab.token_text[step.id].clone(), units: units.clone(), score: value });
                        }
                        buckets[end.min(total)].push(Path { score: path.score + value, tokens, units });
                    }
                }
            }
        }
        // 这次没走到的前缀丢掉，内存只保留一次搜索的量。
        states.retain(|tokens, _| used.contains(tokens));
        self.lm.memory = Some(memory);
        self.lm.states = states;
        let mut done = std::mem::take(&mut buckets[total]);
        done.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut seen: HashSet<String> = HashSet::new();
        let sentences = done
            .into_iter()
            .filter_map(|path| {
                let text: String = path.tokens.iter().map(|&t| self.vocab.token_text[t as usize].as_str()).collect();
                seen.insert(text.clone()).then_some(Hit { text, units: path.units, score: path.score })
            })
            .take(width)
            .collect();
        openings.sort_by(|a, b| b.score.total_cmp(&a.score));
        Ok(Lattice { sentences, openings })
    }
}
