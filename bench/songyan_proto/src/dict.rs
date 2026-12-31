//! Memory-mapped syllable trie written by `build_dict.py`, plus the key -> syllable matching.

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use anyhow::{Result, ensure};
use memmap2::Mmap;

const NODE: usize = 20;
const ENTRY: usize = 8;

/// Syllable ids in `lo..hi` and what typing them this way costs.
#[derive(Clone, Copy)]
pub struct Range {
    pub lo: u16,
    pub hi: u16,
    pub penalty: f32,
}

pub struct Node {
    pub syllable: u16,
    pub entries: u16,
    pub first_child: u32,
    pub children: u16,
    pub first_entry: u32,
    pub best: f32,
}

pub struct Dict {
    map: Mmap,
    syllables: Vec<String>,
    exact: HashMap<String, u16>,
    digits: HashMap<String, Vec<u16>>,
    digit_prefixes: HashMap<String, Vec<u16>>,
    nodes_at: usize,
    entries_at: usize,
    blob_at: usize,
}

fn digit(c: u8) -> char {
    match c {
        b'a'..=b'c' => '2',
        b'd'..=b'f' => '3',
        b'g'..=b'i' => '4',
        b'j'..=b'l' => '5',
        b'm'..=b'o' => '6',
        b'p'..=b's' => '7',
        b't'..=b'v' => '8',
        _ => '9',
    }
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(b, at))
}

impl Dict {
    pub fn open(path: &Path) -> Result<Self> {
        let map = unsafe { Mmap::map(&File::open(path)?)? };
        ensure!(map.len() > 20 && &map[..4] == b"ICED", "not a dictionary");
        let (n_syllables, n_nodes, n_entries) =
            (u32_at(&map, 4) as usize, u32_at(&map, 8) as usize, u32_at(&map, 12) as usize);
        let syllables: Vec<String> = (0..n_syllables)
            .map(|i| {
                let raw = &map[20 + i * 8..28 + i * 8];
                String::from_utf8_lossy(raw).trim_end_matches('\0').to_string()
            })
            .collect();
        let nodes_at = 20 + n_syllables * 8;
        let entries_at = nodes_at + n_nodes * NODE;
        let blob_at = entries_at + (n_entries + 1) * ENTRY;

        let mut exact = HashMap::new();
        let mut digits: HashMap<String, Vec<u16>> = HashMap::new();
        let mut digit_prefixes: HashMap<String, Vec<u16>> = HashMap::new();
        for (id, s) in syllables.iter().enumerate() {
            let id = id as u16;
            exact.insert(s.clone(), id);
            let code: String = s.bytes().map(digit).collect();
            for end in 1..code.len() {
                digit_prefixes.entry(code[..end].to_string()).or_default().push(id);
            }
            digits.entry(code).or_default().push(id);
        }
        // lue / nue are typed for lve / nve.
        for (alias, real) in [("lue", "lve"), ("nue", "nve")] {
            if let Some(&id) = exact.get(real) {
                exact.entry(alias.to_string()).or_insert(id);
            }
        }
        Ok(Self { map, syllables, exact, digits, digit_prefixes, nodes_at, entries_at, blob_at })
    }

    pub fn node(&self, i: u32) -> Node {
        let at = self.nodes_at + i as usize * NODE;
        let b = &self.map;
        Node {
            syllable: u16_at(b, at),
            entries: u16_at(b, at + 2),
            first_child: u32_at(b, at + 4),
            children: u16_at(b, at + 8),
            first_entry: u32_at(b, at + 12),
            best: f32_at(b, at + 16),
        }
    }

    /// Word and log frequency of entry `i`.
    pub fn entry(&self, i: u32) -> (&str, f32) {
        let at = self.entries_at + i as usize * ENTRY;
        let start = self.blob_at + u32_at(&self.map, at) as usize;
        let end = self.blob_at + u32_at(&self.map, at + ENTRY) as usize;
        (std::str::from_utf8(&self.map[start..end]).unwrap_or(""), f32_at(&self.map, at + 4))
    }

    /// Calls `found` for every child of `node` whose syllable is in `range`.
    pub fn children(&self, node: &Node, range: Range, mut found: impl FnMut(u32)) {
        let first = node.first_child;
        let (mut lo, mut hi) = (0u32, node.children as u32);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if u16_at(&self.map, self.nodes_at + (first + mid) as usize * NODE) < range.lo {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        for child in lo..node.children as u32 {
            if u16_at(&self.map, self.nodes_at + (first + child) as usize * NODE) >= range.hi {
                break;
            }
            found(first + child);
        }
    }

    fn starting_with(&self, prefix: &str, penalty: f32) -> Range {
        let lo = self.syllables.partition_point(|s| s.as_str() < prefix);
        let hi = lo + self.syllables[lo..].partition_point(|s| s.starts_with(prefix));
        Range { lo: lo as u16, hi: hi as u16, penalty }
    }

    /// Readings of keys that spell one syllable completely: the full spelling, or with letters
    /// also its initial (one letter, or zh / ch / sh).
    pub fn spelled(&self, keys: &str, t9: bool, abbreviation: f32, out: &mut Vec<Range>) {
        out.clear();
        if t9 {
            for &id in self.digits.get(keys).into_iter().flatten() {
                out.push(Range { lo: id, hi: id + 1, penalty: 0.0 });
            }
            return;
        }
        if let Some(&id) = self.exact.get(keys) {
            out.push(Range { lo: id, hi: id + 1, penalty: 0.0 });
        }
        if keys.len() == 1 || matches!(keys, "zh" | "ch" | "sh") {
            let range = self.starting_with(keys, abbreviation);
            if range.lo < range.hi {
                out.push(range);
            }
        }
    }

    /// Readings of keys that are a syllable still being typed.
    pub fn unfinished(&self, keys: &str, t9: bool, penalty: f32, out: &mut Vec<Range>) {
        out.clear();
        if t9 {
            for &id in self.digit_prefixes.get(keys).into_iter().flatten() {
                out.push(Range { lo: id, hi: id + 1, penalty });
            }
            return;
        }
        let range = self.starting_with(keys, penalty);
        if range.lo < range.hi {
            out.push(range);
        }
    }
}
