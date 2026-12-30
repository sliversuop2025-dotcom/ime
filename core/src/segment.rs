//! 把按键串切成拼音单位。完整音节记为 ('f', 音节)，末尾没打完的部分记为 ('p', 前缀)。
//! 有歧义时（如 fangan = fang an / fan gan）给出第二种切法。

use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub kind: char,
    pub text: String,
}

impl Unit {
    fn full(s: &str) -> Self {
        Unit { kind: 'f', text: s.to_string() }
    }
    fn partial(s: &str) -> Self {
        Unit { kind: 'p', text: s.to_string() }
    }
}

pub struct Segmenter {
    full: HashSet<String>,
    partial: HashSet<String>,
    max_len: usize,
}

impl Segmenter {
    pub fn new(units: &[String]) -> Self {
        let mut full = HashSet::new();
        let mut partial = HashSet::new();
        let mut max_len = 1;
        for u in units {
            if let Some(s) = u.strip_prefix("f:") {
                max_len = max_len.max(s.len());
                full.insert(s.to_string());
            } else if let Some(s) = u.strip_prefix("p:") {
                partial.insert(s.to_string());
            }
        }
        Self { full, partial, max_len }
    }

    pub fn is_syllable(&self, s: &str) -> bool {
        self.full.contains(s)
    }

    /// 返回一到两种切法，第一种是默认切法。无法切分时返回空。
    pub fn segment(&self, keys: &str) -> Vec<Vec<Unit>> {
        let keys = keys.to_ascii_lowercase().replace('v', "v");
        let Some(primary) = self.cut(&keys, false) else { return Vec::new() };
        let mut out = vec![primary.clone()];
        if let Some(alt) = self.cut(&keys, true) {
            if alt != primary {
                out.push(alt);
            }
        }
        out
    }

    /// 逐段切分；`short_first` 为真时在有歧义的位置优先取较短的音节，得到另一种切法。
    fn cut(&self, keys: &str, short_first: bool) -> Option<Vec<Unit>> {
        let mut units = Vec::new();
        // 另一种切法只在第一处歧义改用较短音节，后面仍取最长，避免 gan 再被拆成 ga + n。
        let mut shortened = false;
        for piece in keys.split('\'') {
            if piece.is_empty() {
                continue;
            }
            let bytes = piece.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                let rest = &piece[i..];
                let longest = self.longest_syllable(rest);
                let pick = if short_first && !shortened {
                    if let Some(short) = self.shorter_syllable(rest) {
                        shortened = true;
                        Some(short)
                    } else {
                        longest
                    }
                } else {
                    longest
                };
                match pick {
                    // m、n、a、e、o 既是音节也是声母。后面还有字母、又拼不成更长音节时，按简拼处理。
                    // ng、hm 这类更长的音节已经在上面被最长匹配吃掉，不会走到这里。
                    Some(1) if rest.len() > 1 && self.partial.contains(&rest[..1]) => {
                        units.push(Unit::partial(&rest[..1]));
                        i += 1;
                    }
                    Some(len) => {
                        units.push(Unit::full(&rest[..len]));
                        i += len;
                    }
                    None => {
                        // 末尾没打完：整段剩余是某个音节的前缀。
                        if i + rest.len() == bytes.len() && self.partial.contains(rest) {
                            units.push(Unit::partial(rest));
                            i += rest.len();
                        } else if self.partial.contains(&rest[..1]) {
                            // 简拼：这个字母单独作为一个声母。
                            units.push(Unit::partial(&rest[..1]));
                            i += 1;
                        } else {
                            return None;
                        }
                    }
                }
            }
        }
        if units.is_empty() { None } else { Some(units) }
    }

    fn longest_syllable(&self, rest: &str) -> Option<usize> {
        let max = rest.len().min(self.max_len);
        (1..=max).rev().find(|&len| rest.is_char_boundary(len) && self.full.contains(&rest[..len]))
    }

    /// 比最长匹配短、且剩下的部分仍能继续切分的音节。
    fn shorter_syllable(&self, rest: &str) -> Option<usize> {
        let longest = self.longest_syllable(rest)?;
        (1..longest).rev().find(|&len| {
            rest.is_char_boundary(len)
                && self.full.contains(&rest[..len])
                && self.cut(&rest[len..], false).is_some()
        })
    }
}

/// 单位序列对应的按键长度。
pub fn units_key_len(units: &[Unit]) -> usize {
    units.iter().map(|u| u.text.len()).sum()
}
