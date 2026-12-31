//! 跟踪打错后改掉的按键串：打到一半退格改、Esc 后重打、上屏后删掉重打。

use std::time::{Duration, Instant};

use super::habit::Learned;

/// 放弃的按键串和改正后的那次上屏最多隔这么久。
const WINDOW: Duration = Duration::from_secs(30);
/// 最多记住几次改动。
const MAX_DRAFTS: usize = 4;
/// 新旧按键串最多相差几处。
const MAX_DISTANCE: usize = 2;

/// 放弃掉的一串按键。
pub(super) struct Draft {
    pub keys: String,
    /// 放弃时候选栏里的前几个。
    pub shown: Vec<String>,
    at: Instant,
}

/// 上屏的一段，等着看会不会被删掉改选。
pub(super) struct Committed {
    pub keys: String,
    /// 习惯记录用的按键串。
    pub key: String,
    pub text: String,
    /// 这次上屏记下的次数，改选时撤销。
    pub records: Vec<Learned>,
    /// 输入日志里这次上屏的编号。
    pub id: String,
    /// 还剩几个字没删。
    left: usize,
    at: Instant,
}

impl Committed {
    /// `chars` 是上屏的总字数，含带出来的标点。
    pub fn new(keys: String, key: String, text: String, records: Vec<Learned>, id: String, chars: usize) -> Self {
        Self { keys, key, text, records, id, left: chars, at: Instant::now() }
    }
}

#[derive(Default)]
pub(super) struct Typing {
    drafts: Vec<Draft>,
    last: Option<Committed>,
    /// 上屏后整段删掉的。
    erased: Vec<Committed>,
    /// 放弃和删掉的事件编号，下一次上屏时带上。
    related: Vec<(String, Instant)>,
    /// 正处在连续退格中，只记第一下退格之前的内容。
    erasing: bool,
}

/// 满了就丢掉最早的。
fn push_capped<T>(list: &mut Vec<T>, item: T) {
    if list.len() == MAX_DRAFTS {
        list.remove(0);
    }
    list.push(item);
}

impl Typing {
    fn keep(&mut self, keys: String, shown: Vec<String>) {
        if keys.is_empty() {
            return;
        }
        push_capped(&mut self.drafts, Draft { keys, shown, at: Instant::now() });
    }

    /// 组合中按退格，`typed` 是删之前的全部按键。
    pub fn erase_composing(&mut self, typed: String, shown: Vec<String>) {
        if !self.erasing {
            self.keep(typed, shown);
        }
        self.erasing = true;
    }

    /// 组合中按 Esc 放弃。
    pub fn discard(&mut self, typed: String, shown: Vec<String>) {
        self.keep(typed, shown);
        self.interrupt();
    }

    /// 没在组合时按退格，是在删应用里的文字。上一次上屏的字删完了才算打错，此时返回那一段。
    pub fn erase_committed(&mut self) -> Option<&Committed> {
        let last = self.last.as_mut()?;
        last.left = last.left.saturating_sub(1);
        if last.left > 0 {
            return None;
        }
        let mut gone = self.last.take()?;
        if gone.at.elapsed() > WINDOW {
            return None;
        }
        self.keep(gone.keys.clone(), Vec::new());
        gone.at = Instant::now();
        push_capped(&mut self.erased, gone);
        self.erased.last()
    }

    /// 其他按键。没在组合时按了别的键，上一次上屏就不会再当成打错。
    pub fn other_key(&mut self, composing: bool) {
        self.erasing = false;
        if !composing {
            self.last = None;
        }
    }

    /// 光标多半挪走了，上一次上屏不再跟踪。
    pub fn interrupt(&mut self) {
        self.erasing = false;
        self.last = None;
    }

    pub fn committed(&mut self, commit: Committed) {
        self.erasing = false;
        self.last = Some(commit);
    }

    pub fn last_draft(&self) -> Option<&Draft> {
        self.drafts.last()
    }

    /// 上屏时取出最近放弃的串。
    pub fn take_drafts(&mut self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for draft in self.drafts.drain(..) {
            if draft.at.elapsed() <= WINDOW && !out.contains(&draft.keys) {
                out.push(draft.keys);
            }
        }
        out
    }

    /// 取出删掉后用同一串键改选了别的文字的那些上屏。
    pub fn take_replaced(&mut self, key: &str, text: &str) -> Vec<Committed> {
        self.erased.retain(|c| c.at.elapsed() <= WINDOW);
        let (replaced, kept) = std::mem::take(&mut self.erased).into_iter().partition(|c| c.key == key && c.text != text);
        self.erased = kept;
        replaced
    }

    pub fn relate(&mut self, id: String) {
        if !id.is_empty() {
            push_capped(&mut self.related, (id, Instant::now()));
        }
    }

    pub fn take_related(&mut self) -> Vec<String> {
        self.related.drain(..).filter(|(_, at)| at.elapsed() <= WINDOW).map(|(id, _)| id).collect()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// `draft` 像不像把 `keys` 打错了。单纯打长、删短，或两串差得太多（换了想说的话）都不算。
pub(super) fn is_typo(draft: &str, keys: &str) -> bool {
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
