//! 模糊音：分不清的声母、韵母当成同一个音，每一类单独开关。只用在全拼。

use crate::segment::Unit;

/// 每一类占一位，C 接口按同样的位传（见 `include/pime.h`）。
pub const Z_ZH: u32 = 1;
pub const C_CH: u32 = 1 << 1;
pub const S_SH: u32 = 1 << 2;
pub const N_L: u32 = 1 << 3;
pub const F_H: u32 = 1 << 4;
pub const R_L: u32 = 1 << 5;
pub const AN_ANG: u32 = 1 << 6;
pub const EN_ENG: u32 = 1 << 7;
pub const IN_ING: u32 = 1 << 8;
pub const IAN_IANG: u32 = 1 << 9;
pub const UAN_UANG: u32 = 1 << 10;

const INITIALS: [(u32, &str, &str); 6] =
    [(Z_ZH, "z", "zh"), (C_CH, "c", "ch"), (S_SH, "s", "sh"), (N_L, "n", "l"), (F_H, "f", "h"), (R_L, "r", "l")];
const FINALS: [(u32, &str, &str); 5] = [
    (AN_ANG, "an", "ang"),
    (EN_ENG, "en", "eng"),
    (IN_ING, "in", "ing"),
    (IAN_IANG, "ian", "iang"),
    (UAN_UANG, "uan", "uang"),
];

fn others<'a>(part: &'a str, pairs: &[(u32, &'static str, &'static str)], flags: u32) -> Vec<&'a str> {
    let mut out = vec![part];
    for &(flag, a, b) in pairs {
        if flags & flag == 0 {
            continue;
        }
        if part == a {
            out.push(b);
        } else if part == b {
            out.push(a);
        }
    }
    out
}

/// 想打 `syllable` 时可能打成的别的拼写，以及有几处不同。
pub fn variants(syllable: &str, flags: u32) -> Vec<(String, u8)> {
    let vowel = syllable.find(['a', 'e', 'i', 'o', 'u', 'v']).unwrap_or(syllable.len());
    let (initial, rest) = syllable.split_at(vowel);
    let mut out = Vec::new();
    for i in others(initial, &INITIALS, flags) {
        for f in others(rest, &FINALS, flags) {
            let changed = u8::from(i != initial) + u8::from(f != rest);
            if changed > 0 {
                out.push((format!("{i}{f}"), changed));
            }
        }
    }
    out
}

/// 读法 `units` 里每个音节在 `keys`（不含分隔符）上占几个字母，对不上时为空。
pub fn lengths(units: &[Unit], keys: &str, flags: u32) -> Option<Vec<usize>> {
    let Some((first, rest)) = units.split_first() else { return keys.is_empty().then(Vec::new) };
    let mut spelled = vec![first.text.clone()];
    if first.kind == 'f' {
        spelled.extend(variants(&first.text, flags).into_iter().map(|(v, _)| v));
    }
    spelled.iter().find_map(|text| {
        let mut out = lengths(rest, keys.strip_prefix(text.as_str())?, flags)?;
        out.insert(0, text.len());
        Some(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enabled_pairs_are_mixed_up() {
        let names = |s: &str, flags| variants(s, flags).into_iter().map(|(v, _)| v).collect::<Vec<_>>();
        assert!(names("zhang", 0).is_empty());
        assert_eq!(names("zhang", Z_ZH), ["zang"]);
        assert_eq!(names("zhang", Z_ZH | AN_ANG), ["zhan", "zang", "zan"]);
        assert_eq!(names("lan", N_L | R_L), ["nan", "ran"]);
        // ian、uan 各有自己的开关，不跟着 an 走。
        assert!(names("lian", AN_ANG).is_empty());
        assert_eq!(names("yang", AN_ANG), ["yan"]);
        assert!(names("an", Z_ZH).is_empty());
    }

    #[test]
    fn typed_letters_line_up_with_the_reading() {
        let units = [("zhong", 'f'), ("guo", 'f'), ("r", 'p')].map(|(t, kind)| Unit { kind, text: t.to_string() });
        assert_eq!(lengths(&units, "zongguor", Z_ZH), Some(vec![4, 3, 1]));
        assert_eq!(lengths(&units, "zhongguor", Z_ZH), Some(vec![5, 3, 1]));
        assert_eq!(lengths(&units, "zongguor", 0), None);
    }
}
