//! 跟踪打错后改掉的按键串：打到一半退格改、Esc 后重打、上屏后删掉重打。

use std::time::{Duration, Instant};

/// 放弃的按键串和改正后的那次上屏最多隔这么久。
const WINDOW: Duration = Duration::from_secs(30);
/// 最多记住几次改动。
const MAX_DRAFTS: usize = 4;
/// 新旧按键串最多相差几处。
const MAX_DISTANCE: usize = 2;

/// 刚上屏的一段，等着看会不会被删掉。
struct Committed {
    keys: String,
    /// 还剩几个字没删。
    left: usize,
    at: Instant,
}

#[derive(Default)]
pub(super) struct Typing {
    /// 放弃的按键串和放弃的时间。
    drafts: Vec<(String, Instant)>,
    last: Option<Committed>,
    /// 正处在连续退格中，只记第一下退格之前的内容。
    erasing: bool,
}

impl Typing {
    fn keep(&mut self, keys: String) {
        if keys.is_empty() {
            return;
        }
        if self.drafts.len() == MAX_DRAFTS {
            self.drafts.remove(0);
        }
        self.drafts.push((keys, Instant::now()));
    }

    /// 组合中按退格，`typed` 是删之前的全部按键。
    pub fn erase_composing(&mut self, typed: String) {
        if !self.erasing {
            self.keep(typed);
        }
        self.erasing = true;
    }

    /// 组合中按 Esc 放弃。
    pub fn discard(&mut self, typed: String) {
        self.keep(typed);
        self.erasing = false;
        self.last = None;
    }

    /// 没在组合时按退格，是在删应用里的文字。上一次上屏的字删完了才算打错。
    pub fn erase_committed(&mut self) {
        let Some(last) = self.last.as_mut() else { return };
        last.left = last.left.saturating_sub(1);
        if last.left > 0 {
            return;
        }
        if let Some(last) = self.last.take()
            && last.at.elapsed() <= WINDOW
        {
            self.keep(last.keys);
        }
    }

    /// 其他按键。没在组合时按了别的键，上一次上屏就不会再当成打错。
    pub fn other_key(&mut self, composing: bool) {
        self.erasing = false;
        if !composing {
            self.last = None;
        }
    }

    pub fn committed(&mut self, keys: String, chars: usize) {
        self.erasing = false;
        self.last = Some(Committed { keys, left: chars, at: Instant::now() });
    }

    /// 上屏时取出和 `keys` 相近的放弃串，它们就是打错的写法。
    pub fn take_typos(&mut self, keys: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (draft, at) in self.drafts.drain(..) {
            if at.elapsed() <= WINDOW && is_typo(&draft, keys) && !out.contains(&draft) {
                out.push(draft);
            }
        }
        out
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// `draft` 像不像把 `keys` 打错了。单纯打长、删短，或两串差得太多（换了想说的话）都不算。
fn is_typo(draft: &str, keys: &str) -> bool {
    if draft.starts_with(keys) || keys.starts_with(draft) {
        return false;
    }
    let distance = edit_distance(draft, keys);
    // 差两处时首字母还得一样，打错很少连开头都错。
    if distance == MAX_DISTANCE && draft.bytes().next() != keys.bytes().next() {
        return false;
    }
    distance <= MAX_DISTANCE && distance * 2 < draft.len().max(keys.len())
}

/// 增、删、改和相邻交换各算一处。
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut rows = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in rows[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let swap = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (rows[i - 1][j] + 1).min(rows[i][j - 1] + 1).min(rows[i - 1][j - 1] + swap);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typos_are_close_but_not_extensions() {
        assert!(is_typo("zhge", "zhege"));
        assert!(is_typo("nihoa", "nihao"));
        assert!(is_typo("shme", "shenme"));
        assert!(!is_typo("wom", "women"));
        assert!(!is_typo("women", "wom"));
        assert!(!is_typo("ni", "wo"));
        assert!(!is_typo("jintian", "mingtian"));
        assert!(!is_typo("nihao", "nihao"));
    }
}
