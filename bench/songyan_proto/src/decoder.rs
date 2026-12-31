//! Incremental bucket beam search: the dictionary proposes words ending at each key, the grammar
//! prunes them, Songyan scores the surviving whole texts.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ffi::CString;
use std::time::Instant;

use anyhow::Result;

use crate::dict::{Dict, Range};
use crate::songyan::Songyan;

/// Longest syllable spelling, "zhuang".
const LONGEST: usize = 6;
/// Trie positions kept per starting key, best subtree first.
const FRONTIER: usize = 3000;
/// Characters of preceding text given to the grammar and to the scorer.
const GRAMMAR_TAIL: usize = 8;
const CONTEXT_TAIL: usize = 64;

#[derive(Clone, Debug)]
pub struct Params {
    /// Paths kept per key position.
    pub width: usize,
    /// Words looked up per key span.
    pub words: usize,
    /// Extensions kept per starting position before the global cut.
    pub quota: usize,
    /// Texts given to the scorer per key.
    pub total: usize,
    /// Weight of the dictionary log frequency.
    pub lam: f32,
    /// Weight of the grammar score.
    pub gamma: f32,
    /// Per character handicap when comparing extensions before the scorer has seen them.
    pub nu: f32,
    /// Added per dictionary word.
    pub word: f32,
    /// Cost of typing only the initial of a syllable.
    pub abbreviation: f32,
    /// Cost of a last syllable that is still being typed.
    pub unfinished: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            width: 8,
            words: 32,
            quota: 48,
            total: 128,
            lam: 0.1,
            gamma: 0.3,
            nu: 2.0,
            word: 0.0,
            abbreviation: -4.0,
            unfinished: -1.0,
        }
    }
}

#[derive(Clone, Copy)]
struct Match {
    node: u32,
    start: u16,
    penalty: f32,
}

#[derive(Clone, Debug, Default)]
struct Path {
    text: String,
    score: f32,
    /// Weighted dictionary, grammar and penalty terms, everything except the scorer.
    prior: f32,
}

struct Extension {
    text: String,
    /// prior without the scorer's part.
    prior: f32,
    estimate: f32,
    complete: bool,
}

#[derive(Default, Clone, Copy)]
pub struct Timing {
    pub total: f64,
    pub model: f64,
    pub grammar: f64,
}

pub struct Decoder {
    pub dict: Dict,
    pub songyan: Songyan,
    pub params: Params,
    pub t9: bool,
    context: String,
    keys: String,
    frontiers: Vec<Vec<Match>>,
    buckets: Vec<Vec<Path>>,
    shown: Vec<String>,
    pub timing: Timing,
}

fn descending(a: f32, b: f32) -> Ordering {
    b.total_cmp(&a)
}

fn tail(text: &str, chars: usize) -> &str {
    match text.char_indices().rev().nth(chars.saturating_sub(1)) {
        Some((at, _)) => &text[at..],
        None => text,
    }
}

impl Decoder {
    pub fn new(dict: Dict, songyan: Songyan, params: Params, t9: bool) -> Self {
        Self {
            dict,
            songyan,
            params,
            t9,
            context: String::new(),
            keys: String::new(),
            frontiers: Vec::new(),
            buckets: Vec::new(),
            shown: Vec::new(),
            timing: Timing::default(),
        }
    }

    pub fn reset(&mut self, context: &str) -> Result<()> {
        self.context = tail(context, CONTEXT_TAIL).to_string();
        self.keys.clear();
        self.frontiers = vec![Vec::new()];
        self.buckets = vec![vec![Path::default()]];
        self.shown.clear();
        self.songyan.set_context(&self.context)
    }

    pub fn candidates(&self) -> &[String] {
        &self.shown
    }

    /// Trie positions reached by reading `ranges` after the keys that start at `from`.
    fn advance(&self, from: usize, ranges: &[Range], out: &mut Vec<Match>) {
        if ranges.is_empty() {
            return;
        }
        let root = (!self.buckets[from].is_empty()).then_some(Match { node: 0, start: from as u16, penalty: 0.0 });
        for m in self.frontiers[from].iter().copied().chain(root) {
            let node = self.dict.node(m.node);
            if node.children == 0 {
                continue;
            }
            for &range in ranges {
                self.dict.children(&node, range, |child| {
                    out.push(Match { node: child, start: m.start, penalty: m.penalty + range.penalty });
                });
            }
        }
    }

    /// Keeps the best reading of each (start, node) and at most FRONTIER per start.
    fn prune(&self, matches: &mut Vec<Match>) {
        matches.sort_unstable_by(|a, b| (a.start, a.node).cmp(&(b.start, b.node)).then(descending(a.penalty, b.penalty)));
        matches.dedup_by_key(|m| (m.start, m.node));
        let mut out = Vec::with_capacity(matches.len());
        for group in matches.chunk_by(|a, b| a.start == b.start) {
            if group.len() <= FRONTIER {
                out.extend_from_slice(group);
                continue;
            }
            let mut ranked: Vec<(f32, Match)> = group.iter().map(|&m| (self.dict.node(m.node).best + m.penalty, m)).collect();
            ranked.select_nth_unstable_by(FRONTIER - 1, |a, b| descending(a.0, b.0));
            out.extend(ranked[..FRONTIER].iter().map(|&(_, m)| m));
        }
        *matches = out;
    }

    /// Best words for one starting position: (text, log frequency, penalty).
    fn words(&self, group: &[Match]) -> Vec<(&str, f32, f32)> {
        let limit = self.params.words;
        let mut ranked: Vec<(f32, Match)> =
            group.iter().map(|&m| (self.dict.node(m.node).best + m.penalty, m)).collect();
        ranked.sort_unstable_by(|a, b| descending(a.0, b.0));
        // Sorted by log frequency + penalty, best first.
        let mut best: Vec<(&str, f32, f32)> = Vec::with_capacity(limit + 1);
        for (bound, m) in ranked {
            if best.len() == limit && bound <= best[limit - 1].1 + best[limit - 1].2 {
                break;
            }
            let node = self.dict.node(m.node);
            for i in node.first_entry..node.first_entry + node.entries as u32 {
                let (text, lf) = self.dict.entry(i);
                let value = lf + m.penalty;
                if best.len() == limit && value <= best[limit - 1].1 + best[limit - 1].2 {
                    break;
                }
                if let Some(at) = best.iter().position(|w| w.0 == text) {
                    if best[at].1 + best[at].2 >= value {
                        continue;
                    }
                    best.remove(at);
                }
                let at = best.partition_point(|w| w.1 + w.2 >= value);
                best.insert(at, (text, lf, m.penalty));
                best.truncate(limit);
            }
        }
        best
    }

    fn extend(&mut self, matches: &[Match], complete: bool, out: &mut Vec<Extension>) {
        let p = &self.params;
        let mut grammar_ms = 0.0;
        for group in matches.chunk_by(|a, b| a.start == b.start) {
            let paths = &self.buckets[group[0].start as usize];
            if paths.is_empty() {
                continue;
            }
            let words = self.words(group);
            if words.is_empty() {
                continue;
            }
            let started = Instant::now();
            let mut span: Vec<Extension> = Vec::with_capacity(paths.len() * words.len());
            let terminated: Vec<CString> = if self.songyan.has_grammar() {
                words.iter().map(|w| CString::new(w.0).unwrap_or_default()).collect()
            } else {
                Vec::new()
            };
            for path in paths {
                let before = if self.songyan.has_grammar() {
                    let whole = format!("{}{}", self.context, path.text);
                    CString::new(tail(&whole, GRAMMAR_TAIL)).unwrap_or_default()
                } else {
                    CString::default()
                };
                for (i, &(text, lf, penalty)) in words.iter().enumerate() {
                    let gram = if self.songyan.has_grammar() {
                        self.songyan.grammar(&before, &terminated[i])
                    } else {
                        0.0
                    };
                    let added = p.lam * lf + p.gamma * gram + p.word + penalty;
                    let chars = text.chars().count() as f32;
                    span.push(Extension {
                        text: format!("{}{}", path.text, text),
                        prior: path.prior + added,
                        estimate: path.score + added - p.nu * chars,
                        complete,
                    });
                }
            }
            grammar_ms += started.elapsed().as_secs_f64() * 1000.0;
            span.sort_by(|a, b| descending(a.estimate, b.estimate));
            span.truncate(p.quota);
            out.append(&mut span);
        }
        self.timing.grammar += grammar_ms;
    }

    /// Appends one key and recomputes the candidates.
    pub fn key(&mut self, c: char) -> Result<()> {
        let started = Instant::now();
        self.timing = Timing::default();
        self.keys.push(c);
        let end = self.keys.len();
        if c == '\'' {
            let frontier = self.frontiers[end - 1].clone();
            let bucket = self.buckets[end - 1].clone();
            self.frontiers.push(frontier);
            self.buckets.push(bucket);
            self.timing.total = started.elapsed().as_secs_f64() * 1000.0;
            return Ok(());
        }

        let mut ranges = Vec::new();
        let mut complete = Vec::new();
        let mut partial = Vec::new();
        for from in end.saturating_sub(LONGEST)..end {
            let spelled = &self.keys[from..end];
            self.dict.spelled(spelled, self.t9, self.params.abbreviation, &mut ranges);
            self.advance(from, &ranges, &mut complete);
            self.dict.unfinished(spelled, self.t9, self.params.unfinished, &mut ranges);
            self.advance(from, &ranges, &mut partial);
        }
        self.prune(&mut complete);
        self.prune(&mut partial);

        let mut extensions = Vec::new();
        self.extend(&complete, true, &mut extensions);
        self.extend(&partial, false, &mut extensions);
        self.frontiers.push(complete);

        // One scorer call for both lists; the same text is scored once.
        extensions.sort_by(|a, b| descending(a.estimate, b.estimate));
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut chosen: Vec<Extension> = Vec::new();
        for e in extensions {
            match seen.get(&e.text) {
                Some(&at) => {
                    if e.complete && !chosen[at].complete {
                        chosen[at].complete = true;
                    }
                }
                None if chosen.len() < self.params.total => {
                    seen.insert(e.text.clone(), chosen.len());
                    chosen.push(e);
                }
                None => {}
            }
        }
        let texts: Vec<&str> = chosen.iter().map(|e| e.text.as_str()).collect();
        let modelled = Instant::now();
        let scores = self.songyan.score(&texts)?;
        self.timing.model = modelled.elapsed().as_secs_f64() * 1000.0;

        let mut paths: Vec<(Path, bool)> = chosen
            .into_iter()
            .zip(scores)
            .map(|(e, lm)| (Path { score: lm + e.prior, prior: e.prior, text: e.text }, e.complete))
            .collect();
        paths.sort_by(|a, b| descending(a.0.score, b.0.score));
        if !paths.is_empty() {
            self.shown = paths.iter().take(10).map(|(p, _)| p.text.clone()).collect();
        }
        let bucket = paths.into_iter().filter(|(_, c)| *c).map(|(p, _)| p).take(self.params.width).collect();
        self.buckets.push(bucket);
        self.timing.total = started.elapsed().as_secs_f64() * 1000.0;
        Ok(())
    }
}
