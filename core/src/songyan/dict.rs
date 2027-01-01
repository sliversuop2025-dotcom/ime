//! 雾凇词表：`tools/build_dict.py` 生成的按音节排列的字典树，内存映射读取。

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::Path;

use anyhow::{Result, ensure};
use memmap2::Mmap;

use crate::t9::to_digits;

const NODE: usize = 20;
const ENTRY: usize = 8;
const HEADER: usize = 20;

pub struct Node {
    pub syllable: u16,
    pub entries: u16,
    pub first_child: u32,
    pub children: u16,
    pub first_entry: u32,
    /// 子树里最高的词频对数。
    pub best: f32,
}

pub struct Dict {
    map: Mmap,
    syllables: Vec<String>,
    exact: HashMap<String, u16>,
    digits: HashMap<String, Vec<u16>>,
    digit_prefixes: HashMap<String, Vec<u16>>,
    /// 单字的全部读音，以及按这个读音用它的词频对数。
    readings: HashMap<char, Vec<(u16, f32)>>,
    nodes_at: usize,
    entries_at: usize,
    blob_at: usize,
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
        // 词表是只读资源，运行期间不会被改写。
        let map = unsafe { Mmap::map(&File::open(path)?)? };
        ensure!(map.len() > HEADER && &map[..4] == b"ICED", "not a dictionary: {}", path.display());
        let n_syllables = u32_at(&map, 4) as usize;
        let n_nodes = u32_at(&map, 8) as usize;
        let n_entries = u32_at(&map, 12) as usize;
        let n_blob = u32_at(&map, 16) as usize;
        let nodes_at = HEADER + n_syllables * 8;
        let entries_at = nodes_at + n_nodes * NODE;
        let blob_at = entries_at + (n_entries + 1) * ENTRY;
        ensure!(n_nodes > 0 && map.len() >= blob_at + n_blob, "truncated dictionary: {}", path.display());
        let syllables: Vec<String> = (0..n_syllables)
            .map(|i| {
                let raw = &map[HEADER + i * 8..HEADER + i * 8 + 8];
                String::from_utf8_lossy(raw).trim_end_matches('\0').to_string()
            })
            .collect();

        let mut exact = HashMap::new();
        let mut digits: HashMap<String, Vec<u16>> = HashMap::new();
        let mut digit_prefixes: HashMap<String, Vec<u16>> = HashMap::new();
        for (id, s) in syllables.iter().enumerate() {
            let id = id as u16;
            exact.insert(s.clone(), id);
            let code = to_digits(s);
            for end in 1..code.len() {
                digit_prefixes.entry(code[..end].to_string()).or_default().push(id);
            }
            digits.entry(code).or_default().push(id);
        }
        // lue、nue 是 lve、nve 的常见打法。
        for (alias, real) in [("lue", "lve"), ("nue", "nve")] {
            if let Some(&id) = exact.get(real) {
                exact.entry(alias.to_string()).or_insert(id);
            }
        }
        let mut dict =
            Self { map, syllables, exact, digits, digit_prefixes, readings: HashMap::new(), nodes_at, entries_at, blob_at };
        let root = dict.node(0);
        for child in root.first_child..root.first_child + u32::from(root.children) {
            let node = dict.node(child);
            for i in node.first_entry..node.first_entry + u32::from(node.entries) {
                let (text, lf) = dict.entry(i);
                if let Some(c) = text.chars().next() {
                    dict.readings.entry(c).or_default().push((node.syllable, lf));
                }
            }
        }
        Ok(dict)
    }

    /// 切分器用的单位表：全部音节，以及它们没打完时的前缀。
    pub fn units(&self) -> Vec<String> {
        let mut out: Vec<String> = self.syllables.iter().map(|s| format!("f:{s}")).collect();
        let mut seen: HashSet<&str> = HashSet::new();
        for s in &self.syllables {
            for end in 1..=s.len() {
                if end < s.len() && seen.insert(&s[..end]) {
                    out.push(format!("p:{}", &s[..end]));
                }
            }
        }
        for alias in ["lue", "nue"] {
            if self.exact.contains_key(alias) {
                out.push(format!("f:{alias}"));
            }
        }
        out
    }

    pub fn char_allows(&self, ch: char, kind: char, spelling: &str) -> bool {
        self.frequency(ch, kind, spelling).is_some()
    }

    /// 单字按这个拼音单位使用时的词频对数，读不出这个音时为空。
    pub fn frequency(&self, ch: char, kind: char, spelling: &str) -> Option<f32> {
        let readings = self.readings.get(&ch)?;
        let exact = self.exact.get(spelling);
        readings
            .iter()
            .filter(|(id, _)| match kind {
                'f' => exact == Some(id),
                _ => self.syllable(*id).starts_with(spelling),
            })
            .map(|&(_, lf)| lf)
            .max_by(f32::total_cmp)
    }

    pub fn syllable(&self, id: u16) -> &str {
        &self.syllables[id as usize]
    }

    pub fn syllable_count(&self) -> u16 {
        self.syllables.len() as u16
    }

    pub fn exact(&self, spelling: &str) -> Option<u16> {
        self.exact.get(spelling).copied()
    }

    /// 九宫格数字串能拼出的完整音节。
    pub fn by_digits(&self, digits: &str) -> &[u16] {
        self.digits.get(digits).map_or(&[], Vec::as_slice)
    }

    /// 以这串数字开头、还没打完的音节。
    pub fn by_digit_prefix(&self, digits: &str) -> &[u16] {
        self.digit_prefixes.get(digits).map_or(&[], Vec::as_slice)
    }

    /// 以 `prefix` 开头的音节编号区间（音节表按字母序排列）。
    pub fn starting_with(&self, prefix: &str) -> (u16, u16) {
        let lo = self.syllables.partition_point(|s| s.as_str() < prefix);
        let hi = lo + self.syllables[lo..].partition_point(|s| s.starts_with(prefix));
        (lo as u16, hi as u16)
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

    /// 第 `i` 个词条的文字和词频对数。
    pub fn entry(&self, i: u32) -> (&str, f32) {
        let at = self.entries_at + i as usize * ENTRY;
        let start = self.blob_at + u32_at(&self.map, at) as usize;
        let end = self.blob_at + u32_at(&self.map, at + ENTRY) as usize;
        (std::str::from_utf8(&self.map[start..end]).unwrap_or(""), f32_at(&self.map, at + 4))
    }

    /// 读作这些音节的词 `text` 的词频对数，词表里没有时为空。
    pub fn word(&self, syllables: &[u16], text: &str) -> Option<f32> {
        let mut node = self.node(0);
        for &s in syllables {
            let mut next = None;
            self.children(&node, s, s + 1, |child, _| next = Some(child));
            node = self.node(next?);
        }
        let entries = node.first_entry..node.first_entry + u32::from(node.entries);
        entries.map(|i| self.entry(i)).find(|(t, _)| *t == text).map(|(_, lf)| lf)
    }

    /// 对 `node` 的每个音节编号落在 `lo..hi` 的子节点调用 `found`。
    pub fn children(&self, node: &Node, lo: u16, hi: u16, mut found: impl FnMut(u32, u16)) {
        let first = node.first_child;
        let syllable = |child: u32| u16_at(&self.map, self.nodes_at + (first + child) as usize * NODE);
        let (mut a, mut b) = (0u32, u32::from(node.children));
        while a < b {
            let mid = (a + b) / 2;
            if syllable(mid) < lo {
                a = mid + 1;
            } else {
                b = mid;
            }
        }
        for child in a..u32::from(node.children) {
            let s = syllable(child);
            if s >= hi {
                break;
            }
            found(first + child, s);
        }
    }
}
