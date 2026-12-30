//! 九宫格按键串的匹配。按键串里每个字符是三者之一：
//! 字母（用户已经选定的读音）、数字 2-9（还没确定是哪个字母）、`'`（音节边界）。
//! 除分隔符外，一个按键位置对应拼音里的一个字母。

/// 一个字母在九宫格上的数字。
pub fn digit_of(letter: u8) -> Option<u8> {
    Some(match letter {
        b'a'..=b'c' => b'2',
        b'd'..=b'f' => b'3',
        b'g'..=b'i' => b'4',
        b'j'..=b'l' => b'5',
        b'm'..=b'o' => b'6',
        b'p'..=b's' => b'7',
        b't'..=b'v' => b'8',
        b'w'..=b'z' => b'9',
        _ => return None,
    })
}

/// 把拼音串换成数字串，分隔符原样保留。
pub fn to_digits(spelling: &str) -> String {
    spelling.bytes().map(|b| digit_of(b).unwrap_or(b) as char).collect()
}

/// 声母长度：zh、ch、sh 占两个字母。
pub fn initial_len(syllable: &str) -> usize {
    if syllable.starts_with("zh") || syllable.starts_with("ch") || syllable.starts_with("sh") { 2 } else { 1 }
}

fn key_accepts(key: u8, letter: u8) -> bool {
    if key.is_ascii_digit() { digit_of(letter) == Some(key) } else { key == letter }
}

#[derive(Clone, Copy)]
pub struct Pattern<'a> {
    keys: &'a [u8],
}

impl<'a> Pattern<'a> {
    pub fn new(keys: &'a str) -> Self {
        Self { keys: keys.as_bytes() }
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// 跳过分隔符。
    pub fn skip(&self, mut at: usize) -> usize {
        while at < self.keys.len() && self.keys[at] == b'\'' {
            at += 1;
        }
        at
    }

    /// 已经选定的字母段必须整段作为一个音节。
    fn respects_lock(&self, start: usize, end: usize) -> bool {
        if !self.keys[start].is_ascii_alphabetic() {
            return true;
        }
        end == self.keys.len() || !self.keys[end].is_ascii_alphabetic()
    }

    /// 从 `start` 起能否打出整个 `spelling`，返回结束位置。
    pub fn matches(&self, start: usize, spelling: &str) -> Option<usize> {
        let end = start + spelling.len();
        if start >= self.keys.len() || end > self.keys.len() {
            return None;
        }
        let ok = spelling.bytes().zip(&self.keys[start..end]).all(|(l, &k)| key_accepts(k, l));
        (ok && self.respects_lock(start, end)).then_some(end)
    }

    /// 剩下的按键是 `spelling` 的开头（最后一个音节还没打完）时，返回打出的那部分。
    pub fn unfinished<'s>(&self, start: usize, spelling: &'s str) -> Option<&'s str> {
        let rest = self.keys.len().checked_sub(start)?;
        if rest == 0 || rest >= spelling.len() {
            return None;
        }
        let part = &spelling[..rest];
        self.matches(start, part).map(|_| part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_and_locks() {
        assert_eq!(to_digits("ni'hao"), "64'426");
        let p = Pattern::new("64426");
        assert_eq!(p.matches(0, "ni"), Some(2));
        assert_eq!(p.matches(0, "mi"), Some(2));
        assert_eq!(p.matches(2, "hao"), Some(5));
        assert_eq!(p.matches(2, "gao"), Some(5));
        assert_eq!(p.unfinished(2, "hang"), Some("han"));
        let locked = Pattern::new("ni'426");
        assert_eq!(locked.matches(0, "ni"), Some(2));
        assert_eq!(locked.matches(0, "mi"), None);
        assert_eq!(locked.matches(0, "n"), None);
        assert_eq!(locked.skip(2), 3);
        assert_eq!(locked.matches(3, "hao"), Some(6));
    }
}
