//! 全拼的容错匹配：某个音节从某个位置起，允许一处按键错误时能怎么打出来。

use std::collections::HashMap;

use crate::t9::initial_len;

/// 一处按键错误的扣分，越常见扣得越少。
const SWAPPED: f32 = -3.0;
const NEIGHBOR: f32 = -4.0;
const MISSING: f32 = -5.0;
const EXTRA: f32 = -5.0;
/// 末尾还没打完的音节。
const UNFINISHED: f32 = -0.5;

/// QWERTY 键盘上每个字母周围的键。
const NEIGHBORS: [&str; 26] = [
    "qwsz", "vghn", "xdfv", "serfcx", "wsdr", "drtgvc", "ftyhbv", "gyujnb", "ujko", "huikmn", "jiolm", "kop", "njk",
    "bhjm", "iklp", "ol", "wa", "edft", "awedxz", "rfgy", "yhji", "cfgb", "qase", "zsdc", "tghu", "asx",
];

/// 最多把常按错的键当成多轻的错。
const FREQUENT: f32 = -2.5;
/// 用户每多按错一次同样的键，扣分减轻的快慢。
const FAMILIAR: f32 = 0.5;

/// 按到邻键的扣分。用户常按错的那几对键扣得轻，没有记录时都是 `NEIGHBOR`。
#[derive(Clone, Default)]
pub struct KeyCosts {
    /// (敲的, 想敲的) -> 扣分。
    slips: HashMap<(u8, u8), f32>,
}

impl KeyCosts {
    pub fn new(slips: &[(u8, u8, u32)]) -> Self {
        let cost = |count: u32| (NEIGHBOR + FAMILIAR * (count as f32).ln_1p()).min(FREQUENT);
        Self { slips: slips.iter().map(|&(typed, wanted, count)| ((typed, wanted), cost(count))).collect() }
    }

    fn neighbor(&self, typed: u8, wanted: u8) -> f32 {
        self.slips.get(&(typed, wanted)).copied().unwrap_or(NEIGHBOR)
    }
}

/// 一个音节在某个位置的一种打法。
#[derive(Debug, PartialEq)]
pub struct Typed<'a> {
    /// 用到第几个字母。
    pub end: usize,
    /// 这种打法代表的拼音：完整音节，或者没打完、只打声母的那部分。
    pub spelling: &'a str,
    pub full: bool,
    /// 有没有按错。
    pub edited: bool,
    pub penalty: f32,
    /// 末尾字母和下一个音节的首字母打反了：下一个音节要从 `end` 接着打，首字母已经敲在它前面。
    pub carries: bool,
}

pub(crate) fn neighbors(typed: u8, wanted: u8) -> bool {
    wanted.is_ascii_lowercase() && NEIGHBORS[usize::from(wanted - b'a')].as_bytes().contains(&typed)
}

/// `typed` 和 `wanted` 一样长、只差一处时，返回这处错误的扣分。
fn same_length(typed: &[u8], wanted: &[u8], costs: &KeyCosts) -> Option<f32> {
    let differ: Vec<usize> = (0..wanted.len()).filter(|&i| typed[i] != wanted[i]).collect();
    match differ[..] {
        [i] if neighbors(typed[i], wanted[i]) => Some(costs.neighbor(typed[i], wanted[i])),
        [i, j] if j == i + 1 && typed[i] == wanted[j] && typed[j] == wanted[i] => Some(SWAPPED),
        _ => None,
    }
}

/// `long` 去掉某一个字母后是否等于 `short`。
fn one_removed(long: &[u8], short: &[u8]) -> bool {
    let head = long.iter().zip(short).take_while(|(a, b)| a == b).count();
    long[head + 1..] == short[head..]
}

/// 上一个音节打反后接着打 `syllable`：它的首字母 `first` 已经敲过，剩下的从 `start` 起。
pub fn carried<'a>(keys: &str, start: usize, limit: usize, first: u8, syllable: &'a str) -> Option<Typed<'a>> {
    let wanted = syllable.as_bytes();
    let fits = wanted.len() >= 2 && wanted[0] == first && keys.as_bytes()[start..limit].starts_with(&wanted[1..]);
    fits.then(|| Typed { end: start + wanted.len() - 1, spelling: syllable, full: true, edited: false, penalty: 0.0, carries: false })
}

/// `keys` 里从 `start` 起打出 `syllable` 的各种方式。`limit` 是这一段的末尾（分隔符或结尾）。
pub fn readings<'a>(keys: &str, start: usize, limit: usize, syllable: &'a str, costs: &KeyCosts) -> Vec<Typed<'a>> {
    let rest = &keys.as_bytes()[start..limit];
    let wanted = syllable.as_bytes();
    let len = wanted.len();
    let mut out: Vec<Typed<'a>> = Vec::new();
    if rest.starts_with(wanted) {
        out.push(Typed { end: start + len, spelling: syllable, full: true, edited: false, penalty: 0.0, carries: false });
    } else if limit == keys.len() && !rest.is_empty() && wanted.starts_with(rest) {
        let part = &syllable[..rest.len()];
        out.push(Typed { end: limit, spelling: part, full: false, edited: false, penalty: UNFINISHED, carries: false });
    }
    // 只打声母。扣分由调用方决定。
    let head = initial_len(syllable);
    if head < len && rest.starts_with(&wanted[..head]) {
        let spelling = &syllable[..head];
        out.push(Typed { end: start + head, spelling, full: false, edited: false, penalty: 0.0, carries: false });
    }
    // 单字母音节太容易凑出来，不参与纠错。
    if len < 2 {
        return out;
    }
    let edit = |end: usize, penalty: f32| Typed { end, spelling: syllable, full: true, edited: true, penalty, carries: false };
    // 跨音节打反，如 keyi 打成 kyei：ke 的 e 落在了 y 后面。
    if rest.len() > len && rest[..len - 1] == wanted[..len - 1] && rest[len] == wanted[len - 1] && rest[len - 1] != rest[len] {
        out.push(Typed { carries: true, ..edit(start + len + 1, SWAPPED) });
    }
    if rest.len() >= len
        && let Some(penalty) = same_length(&rest[..len], wanted, costs)
    {
        out.push(edit(start + len, penalty));
    }
    if rest.len() >= len - 1 && one_removed(wanted, &rest[..len - 1]) {
        out.push(edit(start + len - 1, MISSING));
    }
    if rest.len() > len && one_removed(&rest[..=len], wanted) {
        out.push(edit(start + len + 1, EXTRA));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edits(keys: &str, syllable: &str) -> Vec<(usize, f32)> {
        readings(keys, 0, keys.len(), syllable, &KeyCosts::default()).iter().filter(|t| t.edited).map(|t| (t.end, t.penalty)).collect()
    }

    #[test]
    fn four_kinds_of_mistakes() {
        // 同一串键可能有几种读法，这里只看期望的那种在不在。
        assert!(edits("meu", "mei").contains(&(3, NEIGHBOR)));
        assert!(edits("mie", "mei").contains(&(3, SWAPPED)));
        assert_eq!(edits("me", "mei"), [(2, MISSING)]);
        assert!(edits("mewi", "mei").contains(&(4, EXTRA)));
        assert!(edits("mai", "mei").is_empty());
        assert!(edits("s", "a").is_empty());
        // kyei：ke 多用掉一个字母，欠下的 y 由下一个音节认领。
        assert!(edits("kyei", "ke").contains(&(3, SWAPPED)));
        // 常按错的键扣得轻，但不会轻过上限；没按错过的照旧。
        let costs = KeyCosts::new(&[(b'u', b'i', 3), (b'o', b'i', 10_000)]);
        assert!(costs.neighbor(b'u', b'i') > NEIGHBOR && costs.neighbor(b'u', b'i') < FREQUENT);
        assert_eq!(costs.neighbor(b'o', b'i'), FREQUENT);
        assert_eq!(costs.neighbor(b'i', b'u'), NEIGHBOR);
        assert_eq!(carried("kyei", 3, 4, b'y', "yi").map(|t| t.end), Some(4));
    }
}
