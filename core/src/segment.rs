//! 把按键串切成拼音单位。完整音节记为 ('f', 音节)，末尾没打完的部分记为 ('p', 前缀)。
//! 有歧义时（如 fangan = fang an / fan gan）给出第二种切法。

use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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
        let keys = keys.to_ascii_lowercase();
        let Some(primary) = self.cut(&keys, false) else { return Vec::new() };
        let mut out = vec![primary.clone()];
        if let Some(alt) = self.cut(&keys, true) {
            // 另一种切法不能比默认切法多出没打完的部分，否则 hen 会被拆成 he + n。
            if alt != primary && partials(&alt) <= partials(&primary) {
                out.push(alt);
            }
        }
        out
    }

    /// 按整段代价最小来切，代价相同时优先取较长的音节。
    /// `short_first` 为真时在第一处歧义改用较短音节，得到另一种切法。
    fn cut(&self, keys: &str, short_first: bool) -> Option<Vec<Unit>> {
        if !keys.is_ascii() {
            return None;
        }
        let mut units = Vec::new();
        // 另一种切法只在第一处歧义改用较短音节，后面仍取最长，避免 gan 再被拆成 ga + n。
        let mut shortened = false;
        for piece in keys.split('\'') {
            if piece.is_empty() {
                continue;
            }
            let costs = self.costs(piece);
            costs[0]?;
            let mut i = 0;
            while i < piece.len() {
                let options = self.options(piece, i);
                let (mut len, mut unit) = options
                    .iter()
                    .filter_map(|(len, unit)| costs[i + len].map(|rest| (add(unit, rest), *len, unit)))
                    .min_by_key(|(cost, ..)| *cost)
                    .map(|(_, len, unit)| (len, unit.clone()))?;
                if short_first && !shortened && unit.kind == 'f' {
                    let shorter = options.iter().find(|(l, u)| *l < len && u.kind == 'f' && costs[i + l].is_some());
                    if let Some((l, u)) = shorter {
                        shortened = true;
                        (len, unit) = (*l, u.clone());
                    }
                }
                units.push(unit);
                i += len;
            }
        }
        if units.is_empty() { None } else { Some(units) }
    }

    /// 从每个位置切到末尾的最小代价；切不通的位置是 None。
    fn costs(&self, piece: &str) -> Vec<Option<Cost>> {
        let mut costs = vec![None; piece.len() + 1];
        costs[piece.len()] = Some((0, 0));
        for i in (0..piece.len()).rev() {
            costs[i] = self
                .options(piece, i)
                .iter()
                .filter_map(|(len, unit)| costs[i + len].map(|rest| add(unit, rest)))
                .min();
        }
        costs
    }

    /// 某个位置能切出的单位和它占的字母数，按优先顺序。
    fn options(&self, piece: &str, i: usize) -> Vec<(usize, Unit)> {
        let rest = &piece[i..];
        let mut out = Vec::new();
        for len in (1..=rest.len().min(self.max_len)).rev() {
            let head = &rest[..len];
            // ng、hm 这类叹词只在单独打出时算音节，免得 shme 被切成 s hm e。
            if !self.full.contains(head) || (matches!(head, "ng" | "hm" | "hng") && head != piece) {
                continue;
            }
            // m、n、a、e、o 既是音节也是声母。后面还有字母时按简拼处理。
            // 单独的 m、n 几乎都是下一个字刚开头，落在末尾也按声母处理，不当成“唔”“嗯”。
            let initial = len == 1 && (rest.len() > 1 || matches!(head, "m" | "n")) && self.partial.contains(head);
            out.push((len, if initial { Unit::partial(head) } else { Unit::full(head) }));
        }
        if !out.is_empty() {
            return out;
        }
        // 这里起不了完整音节：末尾没打完的前缀，或者简拼的声母。zh、ch、sh 是一个声母，不拆开。
        if rest.len() > 1 && self.partial.contains(rest) {
            out.push((rest.len(), Unit::partial(rest)));
        }
        if let Some(head) = rest.get(..2)
            && matches!(head, "zh" | "ch" | "sh")
            && self.partial.contains(head)
        {
            out.push((2, Unit::partial(head)));
        }
        if self.partial.contains(&rest[..1]) {
            out.push((1, Unit::partial(&rest[..1])));
        }
        out
    }
}

/// 一种切法的代价：没打完的部分越少越好，其次单位越少越好。
type Cost = (usize, usize);

fn add(unit: &Unit, rest: Cost) -> Cost {
    (rest.0 + usize::from(unit.kind != 'f'), rest.1 + 1)
}

fn partials(units: &[Unit]) -> usize {
    units.iter().filter(|u| u.kind != 'f').count()
}

/// 单位序列对应的按键长度。
pub fn units_key_len(units: &[Unit]) -> usize {
    units.iter().map(|u| u.text.len()).sum()
}
