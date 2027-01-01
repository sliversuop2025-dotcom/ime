//! 在按键串上找拼音路径：解码器当语言模型做束搜索，每个字的读音必须和按键对得上。
//! 九宫格靠它同时决定音节怎么切、每个数字是哪个字母；全拼靠它纠正按错的键。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::Ordering;

use anyhow::Result;

use crate::fuzzy;
use crate::model::{Cancel, LmState, Model};
use crate::prof;
use crate::segment::Unit;
use crate::t9::{Pattern, initial_len};
use crate::vocab::Vocab;

/// 只打声母（简拼）的一个字要扣的分。
const ABBREVIATION: f32 = -8.0;
/// 和同一位置的最好路径差这么多就不再展开。
const MARGIN: f32 = 8.0;
/// 每条路径对每个落点最多接几个 token。
const PER_NEXT: usize = 8;
/// 句首保留得多一些，它们同时是单字和词的候选。
const OPENINGS: usize = 24;
const MAX_STEPS: usize = 20;
/// 一个 token 最多几个字，更长的不参与按键匹配（现在的词表最长 7 个字）。
const LONGEST_TOKEN: usize = 8;

#[derive(Clone, Debug)]
pub struct Hit {
    pub text: String,
    pub units: Vec<Unit>,
    pub score: f32,
    /// 当作按错处理的地方有几处。
    pub errors: u8,
    /// 用掉几个按键（不算分隔符）。模糊音下和拼音的字母数可能不同；0 表示就是拼音的字母数。
    pub keys: usize,
}

#[derive(Clone, Default)]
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
    errors: u8,
}

/// 一个 token 在某个位置的一种打法。
struct Step {
    id: usize,
    end: usize,
    spelled: Spelled,
    penalty: f32,
    errors: u8,
}

/// 一个节点上能写的全部 token。
struct Steps {
    list: Vec<Step>,
    /// `Spelled` 里的序号指向这里。
    readings: Vec<Reading>,
}

impl Steps {
    fn units(&self, step: &Step) -> impl Iterator<Item = Unit> {
        step.spelled.picks[..step.spelled.len].iter().map(|&i| self.readings[i as usize].unit.clone())
    }
}

/// 一个 token 每个字选的打法。定长存放：匹配时要试几万个 token，不能逐个分配内存。
#[derive(Clone, Copy)]
struct Spelled {
    picks: [u32; LONGEST_TOKEN],
    len: usize,
    /// 同 `shortened`。
    short: bool,
}

impl Spelled {
    fn push(mut self, pick: usize, reading: &Reading) -> Self {
        self.picks[self.len] = pick as u32;
        self.len += 1;
        self.short |= reading.unit.kind != 'f';
        self
    }
}

/// 匹配到一半的 token。
#[derive(Clone, Copy)]
struct Open {
    end: usize,
    spelled: Spelled,
    penalty: f32,
    errors: u8,
}

#[derive(Clone)]
struct Path {
    score: f32,
    tokens: Vec<i64>,
    units: Vec<Unit>,
    errors: u8,
}

/// 有没打完或只打声母的音节。这样的读法不和按错叠加，否则什么都能凑出来。
fn shortened(units: &[Unit]) -> bool {
    units.iter().any(|u| u.kind != 'f')
}

// 搜索里的节点 = 按键位置 * 2，最低位表示上一个音节打反了、欠着一个字母。
// 欠着的字母固定是落点前面第二个键，不用另外记。

/// 跳过节点位置上的分隔符。
fn skip(pattern: Pattern, node: usize) -> usize {
    if node % 2 == 1 { node } else { pattern.skip(node / 2) * 2 }
}

/// 只保留每个落点、每种错误数下扣分最少的读法。
fn keep_best(out: &mut Vec<Reading>, reading: Reading) {
    match out.iter_mut().find(|r| r.end == reading.end && r.errors == reading.errors) {
        Some(r) if r.penalty < reading.penalty => *r = reading,
        Some(_) => {}
        None => out.push(reading),
    }
}

fn readings_at(syllables: &[String], pattern: Pattern, start: usize) -> Vec<Reading> {
    let mut out: Vec<Reading> = Vec::new();
    let mut add = |end: usize, unit: Unit, penalty: f32| keep_best(&mut out, Reading { end, unit, penalty, errors: 0 });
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

/// 全拼某个节点上每个音节的打法，允许按错时用。
fn typed_at<'a>(keys: &str, node: usize, syllables: &'a [String]) -> HashMap<&'a str, Vec<Reading>> {
    let start = node / 2;
    let limit = keys[start..].find('\'').map_or(keys.len(), |i| start + i);
    let costs = fuzzy::KeyCosts::default();
    syllables
        .iter()
        .map(|s| {
            let typed = if node % 2 == 1 {
                fuzzy::carried(keys, start, limit, keys.as_bytes()[start - 2], s).into_iter().collect()
            } else {
                fuzzy::readings(keys, start, limit, s, &costs)
            };
            let readings = typed
                .into_iter()
                .map(|t| {
                    // 只打声母的扣分和九宫格一致。
                    let short = !t.full && t.end < keys.len();
                    Reading {
                        end: t.end * 2 + usize::from(t.carries),
                        unit: Unit { kind: if t.full { 'f' } else { 'p' }, text: t.spelling.to_string() },
                        penalty: if short { ABBREVIATION } else { t.penalty },
                        errors: u8::from(t.edited),
                    }
                })
                .collect();
            (s.as_str(), readings)
        })
        .collect()
}

/// 一个节点上所有能写的 token，按落点和按错数排好。`read` 给出一个字（按它的全部读音）在某个位置的打法。
fn steps_at(vocab: &Vocab, pattern: Pattern, start: usize, budget: u8, read: impl Fn(&[String], usize) -> Vec<Reading>) -> Steps {
    let _span = prof::span(prof::STEPS);
    let mut readings: Vec<Reading> = Vec::new();
    // 每个字在某个位置的打法，是 `readings` 里连续的一段。
    let add = |readings: &mut Vec<Reading>, c: u32, at: usize| {
        let from = readings.len();
        readings.extend(read(vocab.readings(c), at));
        from..readings.len()
    };
    let chars: Vec<Range<usize>> = (0..vocab.char_count()).map(|c| add(&mut readings, c as u32, start)).collect();
    let mut later: HashMap<(u32, usize), Range<usize>> = HashMap::new();
    let mut list = Vec::new();
    // 两个缓冲区在所有 token 之间重复使用。
    let mut open: Vec<Open> = Vec::new();
    let mut next: Vec<Open> = Vec::new();
    let empty = Spelled { picks: [0; LONGEST_TOKEN], len: 0, short: false };
    for (id, seq) in vocab.token_chars.iter().enumerate() {
        let Some(&first) = seq.first() else { continue };
        let heads = chars[first as usize].clone();
        if heads.is_empty() || seq.len() > LONGEST_TOKEN {
            continue;
        }
        open.clear();
        open.extend(heads.map(|i| {
            let r = &readings[i];
            Open { end: r.end, spelled: empty.push(i, r), penalty: r.penalty, errors: r.errors }
        }));
        for &c in &seq[1..] {
            if open.is_empty() {
                break;
            }
            next.clear();
            for o in &open {
                let at = skip(pattern, o.end);
                if at >= pattern.len() * 2 {
                    continue;
                }
                let found = later.entry((c, at)).or_insert_with(|| add(&mut readings, c, at)).clone();
                for i in found {
                    let r = &readings[i];
                    let errors = o.errors + r.errors;
                    if errors > budget {
                        continue;
                    }
                    let grown = Open { end: r.end, spelled: o.spelled.push(i, r), penalty: o.penalty + r.penalty, errors };
                    match next.iter_mut().find(|n| n.end == grown.end && n.errors == errors) {
                        Some(n) if n.penalty < grown.penalty => *n = grown,
                        Some(_) => {}
                        None => next.push(grown),
                    }
                }
            }
            std::mem::swap(&mut open, &mut next);
        }
        for o in &open {
            if o.errors == 0 || !o.spelled.short {
                list.push(Step { id, end: skip(pattern, o.end), spelled: o.spelled, penalty: o.penalty, errors: o.errors });
            }
        }
    }
    list.sort_by_key(|s| (s.end, s.errors));
    Steps { list, readings }
}

impl Model {
    /// 九宫格：按键串里的数字还没确定是哪个字母。
    pub fn lattice(&mut self, context: &str, keys: &str, width: usize, cancel: Cancel) -> Result<Lattice> {
        let pattern = Pattern::new(keys);
        let vocab = self.vocab.clone();
        let read = |_: &HashMap<usize, HashMap<&str, Vec<Reading>>>, syllables: &[String], at: usize| {
            let mut out = readings_at(syllables, pattern, at / 2);
            out.iter_mut().for_each(|r| r.end *= 2);
            out
        };
        self.walk(context, keys, width, 0, cancel, &vocab.units, false, read)
    }

    /// 全拼纠错：整段最多当作按错 `budget` 处。结果里同时有一处不改的读法，用来对照。
    pub fn fuzzy(&mut self, context: &str, keys: &str, width: usize, budget: u8, cancel: Cancel) -> Result<Lattice> {
        let vocab = self.vocab.clone();
        let syllables: Vec<String> = vocab.units.iter().filter_map(|u| u.strip_prefix("f:")).map(str::to_string).collect();
        let read = |tables: &HashMap<usize, HashMap<&str, Vec<Reading>>>, wanted: &[String], at: usize| {
            let mut out: Vec<Reading> = Vec::new();
            // 按键用完还欠着字母的节点没有表，那里什么也接不上。
            let Some(table) = tables.get(&at) else { return out };
            for reading in wanted.iter().filter_map(|s| table.get(s.as_str())).flatten() {
                keep_best(&mut out, reading.clone());
            }
            out
        };
        self.walk(context, keys, width, budget, cancel, &syllables, true, read)
    }

    /// 按按键位置推进：只有用掉同样多按键、按错同样多处的路径才互相竞争。`width` 是每组保留的条数。
    #[allow(clippy::too_many_arguments)]
    fn walk(
        &mut self,
        context: &str,
        keys: &str,
        width: usize,
        budget: u8,
        cancel: Cancel,
        syllables: &[String],
        tabled: bool,
        read: impl Fn(&HashMap<usize, HashMap<&str, Vec<Reading>>>, &[String], usize) -> Vec<Reading>,
    ) -> Result<Lattice> {
        let pattern = Pattern::new(keys);
        // 节点见 `skip`：走完全部按键且不欠字母的节点是 `total`。
        let total = pattern.len() * 2;
        let start = skip(pattern, 0);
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
        let mut buckets: Vec<Vec<Path>> = (0..=total + 1).map(|_| Vec::new()).collect();
        buckets[start].push(Path { score: 0.0, tokens: vec![], units: vec![], errors: 0 });
        // 每个位置上各音节的打法，全拼纠错时先备好。
        let mut tables: HashMap<usize, HashMap<&str, Vec<Reading>>> = HashMap::new();
        if tabled {
            for node in start..total {
                let node = skip(pattern, node);
                // 欠着字母的节点前面至少有两个键。
                if node < total && (node % 2 == 0 || node >= 4) {
                    tables.entry(node).or_insert_with(|| typed_at(keys, node, syllables));
                }
            }
        }
        let mut openings: Vec<Hit> = Vec::new();
        let vocab = self.vocab.clone();
        for at in (start..=total + 1).filter(|&at| at != total) {
            if cancel.is_some_and(|(flag, generation)| flag.load(Ordering::Relaxed) != generation) {
                break;
            }
            let mut arrived = std::mem::take(&mut buckets[at]);
            if arrived.is_empty() {
                continue;
            }
            arrived.sort_by(|a, b| b.score.total_cmp(&a.score));
            let mut live: Vec<Path> = Vec::new();
            for errors in 0..=budget {
                let group: Vec<&Path> = arrived.iter().filter(|p| p.errors == errors).take(width).collect();
                let Some(floor) = group.first().map(|p| p.score - MARGIN) else { continue };
                live.extend(group.into_iter().filter(|p| p.score >= floor && p.tokens.len() < MAX_STEPS).cloned());
            }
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
            let steps = steps_at(&vocab, pattern, at, budget, |wanted, at| read(&tables, wanted, at));
            let mut scored: Vec<(f32, &Step)> = Vec::new();
            for path in &live {
                used.insert(path.tokens.clone());
                let state = &states[&path.tokens];
                let short = shortened(&path.units);
                // `steps` 已按 (落点, 按错数) 排好，一段就是一组。
                for group in steps.list.chunk_by(|a, b| (a.end, a.errors) == (b.end, b.errors)) {
                    let end = group[0].end;
                    let errors = path.errors + group[0].errors;
                    if errors > budget {
                        continue;
                    }
                    scored.clear();
                    scored.extend(
                        group
                            .iter()
                            .filter(|step| errors == 0 || !(short || step.spelled.short))
                            .map(|step| (state.logp(step.id) + step.penalty, step)),
                    );
                    let keep = if path.tokens.is_empty() { OPENINGS } else { PER_NEXT };
                    if scored.len() > keep {
                        scored.select_nth_unstable_by(keep, |a, b| b.0.total_cmp(&a.0));
                        scored.truncate(keep);
                    }
                    for &(value, step) in &scored {
                        let mut tokens = path.tokens.clone();
                        tokens.push(step.id as i64);
                        let mut units = path.units.clone();
                        units.extend(steps.units(step));
                        if path.tokens.is_empty() {
                            let text = self.vocab.token_text[step.id].clone();
                            openings.push(Hit { text, units: units.clone(), score: value, errors, keys: 0 });
                        }
                        buckets[end.min(total + 1)].push(Path { score: path.score + value, tokens, units, errors });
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
                seen.insert(text.clone()).then_some(Hit { text, units: path.units, score: path.score, errors: path.errors, keys: 0 })
            })
            .take(width * (usize::from(budget) + 1))
            .collect();
        openings.sort_by(|a, b| b.score.total_cmp(&a.score));
        Ok(Lattice { sentences, openings })
    }
}
