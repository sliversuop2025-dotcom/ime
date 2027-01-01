//! 个人词频与选择学习。只记录用户自己选过的内容，存在本机 SQLite 里，查询全部走内存。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use rusqlite::Connection;

use crate::backend::UserWord;
use crate::fuzzy::neighbors;
use crate::segment::Unit;

const HALF_LIFE_DAYS: f64 = 30.0;
const MAX_ENTRIES: usize = 50_000;
/// 参加整句搜索的个人词：几个字，最多多少个。
const WORD_CHARS: RangeInclusive<usize> = 2..=6;
const MAX_USER_WORDS: usize = 5000;

#[derive(Clone, Debug)]
pub struct Entry {
    /// 音节键：完整音节原样，部分拼音记作 "s*"。
    pub key: String,
    pub text: String,
    pub weight: f64,
    pub count: u32,
    pub last_used: i64,
    /// 上屏时紧挨在前面的两个字。
    pub prev2: String,
}

/// 某个按键串最后选成了什么。
#[derive(Clone, Debug)]
pub struct Input {
    pub keys: String,
    pub text: String,
    /// 文字的正确拼音，格式同 `Entry::key`。
    pub pinyin: String,
    /// 按这串键正常上屏的次数。
    pub count: u32,
    /// 这串键打错后改成该文字的次数。
    pub fixes: u32,
    /// 特意选它的次数（非首选、分几次拼、删掉后改选）。同一串键只有最近选的那个大于 0。
    pub picks: u32,
    /// 最近一次特意选它时紧挨在前面的两个字。
    pub prev2: String,
    pub last_used: i64,
}

enum Write {
    Upsert(Entry),
    Pair(String, String, f64, i64),
    Delete(String, String),
    DeletePair(String, String),
    Input(Input),
    DeleteInput(String, String),
    Clear,
}

pub struct History {
    entries: HashMap<String, Vec<Entry>>,
    pairs: HashMap<(String, String), f64>,
    /// 按键串 -> 选过的文字。
    inputs: HashMap<String, Vec<Input>>,
    /// 记录每变一次加一，个人词表靠它知道要不要重建。
    version: u64,
    writer: Option<Sender<Write>>,
    thread: Option<JoinHandle<()>>,
}

pub fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// 把拼音单位变成查询键。
pub fn unit_key(units: &[Unit]) -> String {
    units
        .iter()
        .map(|u| if u.kind == 'f' { u.text.clone() } else { format!("{}*", u.text) })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `unit_key` 的反向：从查询键还原拼音单位。
pub fn parse_units(key: &str) -> Vec<Unit> {
    key.split_whitespace()
        .map(|part| match part.strip_suffix('*') {
            Some(text) => Unit { kind: 'p', text: text.to_string() },
            None => Unit { kind: 'f', text: part.to_string() },
        })
        .collect()
}

pub fn decayed(weight: f64, last_used: i64, now: i64) -> f64 {
    let days = ((now - last_used).max(0) as f64) / 86_400.0;
    weight * 0.5f64.powf(days / HALF_LIFE_DAYS)
}

fn open_db(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE IF NOT EXISTS entries(
            key TEXT NOT NULL, text TEXT NOT NULL, weight REAL NOT NULL, count INTEGER NOT NULL,
            last_used INTEGER NOT NULL, prev2 TEXT NOT NULL, PRIMARY KEY(key, text));
         CREATE TABLE IF NOT EXISTS pairs(
            prev TEXT NOT NULL, next TEXT NOT NULL, weight REAL NOT NULL, last_used INTEGER NOT NULL,
            PRIMARY KEY(prev, next));
         CREATE TABLE IF NOT EXISTS inputs(
            keys TEXT NOT NULL, text TEXT NOT NULL, pinyin TEXT NOT NULL, count INTEGER NOT NULL,
            fixes INTEGER NOT NULL, last_used INTEGER NOT NULL, picks INTEGER NOT NULL DEFAULT 0,
            prev2 TEXT NOT NULL DEFAULT '', PRIMARY KEY(keys, text));",
    )?;
    add_column(&conn, "picks", "INTEGER NOT NULL DEFAULT 0")?;
    add_column(&conn, "prev2", "TEXT NOT NULL DEFAULT ''")?;
    Ok(conn)
}

/// 旧库的 `inputs` 表缺列时补上。
fn add_column(conn: &Connection, name: &str, kind: &str) -> Result<()> {
    let found: i64 =
        conn.query_row("SELECT COUNT(*) FROM pragma_table_info('inputs') WHERE name=?1", [name], |r| r.get(0))?;
    if found == 0 {
        conn.execute_batch(&format!("ALTER TABLE inputs ADD COLUMN {name} {kind}"))?;
    }
    Ok(())
}

impl History {
    /// 不落盘的空记录，用于测试或关闭学习。
    pub fn in_memory() -> Self {
        Self { entries: HashMap::new(), pairs: HashMap::new(), inputs: HashMap::new(), version: 0, writer: None, thread: None }
    }

    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = open_db(path)?;
        let mut entries: HashMap<String, Vec<Entry>> = HashMap::new();
        {
            let mut stmt = conn.prepare("SELECT key, text, weight, count, last_used, prev2 FROM entries")?;
            let rows = stmt.query_map([], |r| {
                Ok(Entry {
                    key: r.get(0)?,
                    text: r.get(1)?,
                    weight: r.get(2)?,
                    count: r.get::<_, i64>(3)? as u32,
                    last_used: r.get(4)?,
                    prev2: r.get(5)?,
                })
            })?;
            for e in rows.flatten() {
                entries.entry(e.key.clone()).or_default().push(e);
            }
        }
        let mut pairs = HashMap::new();
        {
            let mut stmt = conn.prepare("SELECT prev, next, weight, last_used FROM pairs")?;
            let rows = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, i64>(3)?))
            })?;
            let now = now_secs();
            for (p, n, w, t) in rows.flatten() {
                pairs.insert((p, n), decayed(w, t, now));
            }
        }
        let mut inputs: HashMap<String, Vec<Input>> = HashMap::new();
        {
            let mut stmt =
                conn.prepare("SELECT keys, text, pinyin, count, fixes, last_used, picks, prev2 FROM inputs")?;
            let rows = stmt.query_map([], |r| {
                Ok(Input {
                    keys: r.get(0)?,
                    text: r.get(1)?,
                    pinyin: r.get(2)?,
                    count: r.get::<_, i64>(3)? as u32,
                    fixes: r.get::<_, i64>(4)? as u32,
                    last_used: r.get(5)?,
                    picks: r.get::<_, i64>(6)? as u32,
                    prev2: r.get(7)?,
                })
            })?;
            for input in rows.flatten() {
                inputs.entry(input.keys.clone()).or_default().push(input);
            }
        }
        // 写入放到后台线程，按键路径不等磁盘。
        let (tx, rx) = channel::<Write>();
        let thread = std::thread::Builder::new().name("pime-history".into()).spawn(move || {
            while let Ok(w) = rx.recv() {
                let _ = match w {
                    Write::Upsert(e) => conn.execute(
                        "INSERT INTO entries(key, text, weight, count, last_used, prev2) VALUES(?1, ?2, ?3, ?4, ?5, ?6)
                         ON CONFLICT(key, text) DO UPDATE SET weight=?3, count=?4, last_used=?5, prev2=?6",
                        rusqlite::params![e.key, e.text, e.weight, e.count, e.last_used, e.prev2],
                    ),
                    Write::Pair(p, n, w, t) => conn.execute(
                        "INSERT INTO pairs(prev, next, weight, last_used) VALUES(?1, ?2, ?3, ?4)
                         ON CONFLICT(prev, next) DO UPDATE SET weight=?3, last_used=?4",
                        rusqlite::params![p, n, w, t],
                    ),
                    Write::Delete(k, t) => {
                        conn.execute("DELETE FROM entries WHERE key=?1 AND text=?2", rusqlite::params![k, t])
                    }
                    Write::DeletePair(p, n) => {
                        conn.execute("DELETE FROM pairs WHERE prev=?1 AND next=?2", rusqlite::params![p, n])
                    }
                    Write::Input(i) => conn.execute(
                        "INSERT INTO inputs(keys, text, pinyin, count, fixes, last_used, picks, prev2)
                         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                         ON CONFLICT(keys, text) DO UPDATE SET pinyin=?3, count=?4, fixes=?5, last_used=?6, picks=?7, prev2=?8",
                        rusqlite::params![i.keys, i.text, i.pinyin, i.count, i.fixes, i.last_used, i.picks, i.prev2],
                    ),
                    Write::DeleteInput(k, t) => {
                        conn.execute("DELETE FROM inputs WHERE keys=?1 AND text=?2", rusqlite::params![k, t])
                    }
                    Write::Clear => conn
                        .execute_batch("DELETE FROM entries; DELETE FROM pairs; DELETE FROM inputs;")
                        .map(|_| 0),
                };
            }
        })?;
        let mut h = Self { entries, pairs, inputs, version: 0, writer: Some(tx), thread: Some(thread) };
        h.evict_if_needed();
        h.evict_inputs();
        Ok(h)
    }

    /// 记录按键串最后选成了什么。`fixed` 表示这串键是打错后改成该文字的。
    pub fn record_input(&mut self, keys: &str, text: &str, pinyin: &str, fixed: bool) {
        if keys.is_empty() || text.is_empty() || pinyin.is_empty() {
            return;
        }
        let input = self.input_mut(keys, text);
        input.pinyin = pinyin.to_string();
        input.last_used = now_secs();
        if fixed {
            input.fixes += 1;
        } else {
            input.count += 1;
        }
        let saved = input.clone();
        self.send(Write::Input(saved));
    }

    /// 记下一次特意选择，同一串键以前特意选的别的文字作废。原文和英文的 `pinyin` 为空。
    pub fn record_habit(&mut self, keys: &str, text: &str, pinyin: &str, prev2: &str) {
        if keys.is_empty() || text.is_empty() {
            return;
        }
        let mut dropped = Vec::new();
        for other in self.inputs.get_mut(keys).into_iter().flatten() {
            if other.text != text && other.picks > 0 {
                other.picks = 0;
                dropped.push(other.clone());
            }
        }
        for other in dropped {
            self.send(Write::Input(other));
        }
        let input = self.input_mut(keys, text);
        input.pinyin = pinyin.to_string();
        input.prev2 = prev2.to_string();
        input.picks += 1;
        input.last_used = now_secs();
        let saved = input.clone();
        self.send(Write::Input(saved));
    }

    /// 这串键最近一次特意选的文字。
    pub fn habit(&self, keys: &str) -> Option<&Input> {
        self.inputs.get(keys)?.iter().filter(|i| i.picks > 0).max_by_key(|i| i.last_used)
    }

    /// 上屏后被删掉改选：撤销这串键记给它的次数和特意选择。
    pub fn uncount_input(&mut self, keys: &str, text: &str) {
        let Some(list) = self.inputs.get_mut(keys) else { return };
        let Some(at) = list.iter().position(|i| i.text == text) else { return };
        let input = &mut list[at];
        input.count = input.count.saturating_sub(1);
        input.picks = 0;
        if input.count == 0 && input.fixes == 0 {
            list.remove(at);
            self.send(Write::DeleteInput(keys.to_string(), text.to_string()));
        } else {
            let saved = input.clone();
            self.send(Write::Input(saved));
        }
    }

    fn input_mut(&mut self, keys: &str, text: &str) -> &mut Input {
        let list = self.inputs.entry(keys.to_string()).or_default();
        let at = list.iter().position(|i| i.text == text).unwrap_or_else(|| {
            list.push(Input {
                keys: keys.to_string(),
                text: text.to_string(),
                pinyin: String::new(),
                count: 0,
                fixes: 0,
                picks: 0,
                prev2: String::new(),
                last_used: now_secs(),
            });
            list.len() - 1
        });
        &mut list[at]
    }

    /// 这串键以前打错后改成过什么，次数多、用得近的在前。
    pub fn corrections(&self, keys: &str) -> Vec<Input> {
        let mut out: Vec<Input> = self
            .inputs
            .get(keys)
            .map(|list| list.iter().filter(|i| i.fixes > 0).cloned().collect())
            .unwrap_or_default();
        out.sort_by(|a, b| b.fixes.cmp(&a.fixes).then(b.last_used.cmp(&a.last_used)));
        out
    }

    /// 删掉一个文字的按键记录：当前这串键下的，以及拼音相同的。
    pub fn forget_inputs(&mut self, keys: &str, pinyin: &str, text: &str) {
        let mut gone = Vec::new();
        for list in self.inputs.values_mut() {
            list.retain(|i| {
                let hit = i.text == text && (i.keys == keys || i.pinyin == pinyin);
                if hit {
                    gone.push(i.keys.clone());
                }
                !hit
            });
        }
        for k in gone {
            self.send(Write::DeleteInput(k, text.to_string()));
        }
    }

    /// 超过上限时丢掉最久没用的按键记录。
    fn evict_inputs(&mut self) {
        let total: usize = self.inputs.values().map(Vec::len).sum();
        if total <= MAX_ENTRIES {
            return;
        }
        let mut all: Vec<(i64, String, String)> = self
            .inputs
            .values()
            .flatten()
            .map(|i| (i.last_used, i.keys.clone(), i.text.clone()))
            .collect();
        all.sort_unstable();
        for (_, k, t) in all.into_iter().take(total - MAX_ENTRIES) {
            if let Some(list) = self.inputs.get_mut(&k) {
                list.retain(|i| i.text != t);
            }
            self.send(Write::DeleteInput(k, t));
        }
    }

    fn send(&mut self, w: Write) {
        self.version += 1;
        if let Some(tx) = &self.writer {
            let _ = tx.send(w);
        }
    }

    /// 记录一次上屏。`prev_word` 是同一段输入里刚上屏的上一个词。
    pub fn record(&mut self, units: &[Unit], text: &str, prev2: &str, prev_word: Option<&str>) {
        if text.is_empty() || units.is_empty() || text.chars().count() != units.len() {
            return;
        }
        let now = now_secs();
        let key = unit_key(units);
        let list = self.entries.entry(key.clone()).or_default();
        let entry = match list.iter_mut().find(|e| e.text == text) {
            Some(e) => {
                e.weight = decayed(e.weight, e.last_used, now) + 1.0;
                e.count += 1;
                e.last_used = now;
                e.prev2 = prev2.to_string();
                e.clone()
            }
            None => {
                let e = Entry { key, text: text.to_string(), weight: 1.0, count: 1, last_used: now, prev2: prev2.into() };
                list.push(e.clone());
                e
            }
        };
        self.send(Write::Upsert(entry));
        if let Some(p) = prev_word {
            let w = self.pairs.entry((p.to_string(), text.to_string())).or_insert(0.0);
            *w += 1.0;
            let weight = *w;
            self.send(Write::Pair(p.to_string(), text.to_string(), weight, now));
        }
        self.evict_if_needed();
    }

    /// `record` 的反向：撤销一次上屏加上的次数、权重和前后词搭配。
    pub fn unrecord(&mut self, units: &[Unit], text: &str, prev_word: Option<&str>) {
        if text.is_empty() || units.is_empty() || text.chars().count() != units.len() {
            return;
        }
        let now = now_secs();
        let key = unit_key(units);
        if let Some(list) = self.entries.get_mut(&key)
            && let Some(at) = list.iter().position(|e| e.text == text)
        {
            if list[at].count <= 1 {
                list.remove(at);
                self.send(Write::Delete(key, text.to_string()));
            } else {
                let entry = &mut list[at];
                entry.count -= 1;
                entry.weight = (decayed(entry.weight, entry.last_used, now) - 1.0).max(0.0);
                entry.last_used = now;
                let saved = entry.clone();
                self.send(Write::Upsert(saved));
            }
        }
        if let Some(p) = prev_word {
            let pair = (p.to_string(), text.to_string());
            let Some(w) = self.pairs.get_mut(&pair) else { return };
            *w -= 1.0;
            let weight = *w;
            if weight <= 0.0 {
                self.pairs.remove(&pair);
                self.send(Write::DeletePair(pair.0, pair.1));
            } else {
                self.send(Write::Pair(pair.0, pair.1, weight, now));
            }
        }
    }

    /// 查询与这些单位匹配的记录：完整音节精确匹配，部分拼音按前缀匹配。按衰减后的权重从高到低。
    pub fn lookup(&self, units: &[Unit]) -> Vec<(Entry, f64)> {
        self.lookup_ranked(units, "")
    }

    /// 与 `lookup` 相同，但光标前两个字相同的记录排在前面。
    pub fn lookup_ranked(&self, units: &[Unit], prev2: &str) -> Vec<(Entry, f64)> {
        let now = now_secs();
        let mut out = Vec::new();
        let exact = unit_key(units);
        let has_partial = units.iter().any(|u| u.kind != 'f');
        if !has_partial {
            if let Some(list) = self.entries.get(&exact) {
                for e in list {
                    out.push((e.clone(), decayed(e.weight, e.last_used, now)));
                }
            }
        } else {
            for (key, list) in &self.entries {
                let parts: Vec<&str> = key.split(' ').collect();
                if parts.len() != units.len() {
                    continue;
                }
                let fits = parts.iter().zip(units).all(|(p, u)| {
                    let p = p.trim_end_matches('*');
                    if u.kind == 'f' { p == u.text } else { p.starts_with(&u.text) }
                });
                if fits {
                    for e in list {
                        out.push((e.clone(), decayed(e.weight, e.last_used, now)));
                    }
                }
            }
        }
        out.sort_by(|a, b| {
            let a_ctx = !prev2.is_empty() && a.0.prev2 == prev2;
            let b_ctx = !prev2.is_empty() && b.0.prev2 == prev2;
            b_ctx.cmp(&a_ctx).then(b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
        });
        out
    }

    /// 以这些单位开头、但比它们更长的记录，用来在只打了前几个字时提示整个词。
    pub fn lookup_prefix(&self, units: &[Unit], max_extra: usize) -> Vec<(Entry, f64)> {
        if units.iter().any(|u| u.kind != 'f') {
            return Vec::new();
        }
        let now = now_secs();
        let mut out = Vec::new();
        for list in self.entries.values() {
            for e in list {
                let parts: Vec<&str> = e.key.split(' ').collect();
                if parts.len() > units.len()
                    && parts.len() <= units.len() + max_extra
                    && parts.iter().zip(units).all(|(p, u)| *p == u.text)
                {
                    out.push((e.clone(), decayed(e.weight, e.last_used, now)));
                }
            }
        }
        out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    /// 扫描全部记录，返回 `fits` 认可的那些及其权重。用在按键串无法直接换成查询键的场合（九宫格）。
    pub fn scan<T>(&self, fits: impl Fn(&Entry) -> Option<T>) -> Vec<(Entry, f64, T)> {
        let now = now_secs();
        let mut out: Vec<(Entry, f64, T)> = self
            .entries
            .values()
            .flatten()
            .filter_map(|e| fits(e).map(|found| (e.clone(), decayed(e.weight, e.last_used, now), found)))
            .collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.text.cmp(&b.0.text)));
        out
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// 能放进整句里用的词：两到六个字、拼音完整，选过两次以上，或者特意选过一次。最常用的在前。
    pub fn user_words(&self) -> Vec<UserWord> {
        let now = now_secs();
        let picked: HashSet<(&str, &str)> =
            self.inputs.values().flatten().filter(|i| i.picks > 0).map(|i| (i.pinyin.as_str(), i.text.as_str())).collect();
        // 每次选词后都要重算一遍，先挑出要的再复制文字。
        let mut found: Vec<(f64, &Entry)> = self
            .entries
            .values()
            .flatten()
            .filter(|e| e.count >= 2 || picked.contains(&(e.key.as_str(), e.text.as_str())))
            .filter(|e| WORD_CHARS.contains(&e.text.chars().count()) && !e.key.contains('*'))
            .map(|e| (decayed(e.weight, e.last_used, now), e))
            .collect();
        let better = |a: &(f64, &Entry), b: &(f64, &Entry)| b.0.total_cmp(&a.0).then_with(|| a.1.text.cmp(&b.1.text));
        if found.len() > MAX_USER_WORDS {
            found.select_nth_unstable_by(MAX_USER_WORDS, better);
            found.truncate(MAX_USER_WORDS);
        }
        found.sort_unstable_by(better);
        found
            .into_iter()
            .map(|(weight, e)| UserWord {
                syllables: e.key.split(' ').map(str::to_string).collect(),
                text: e.text.clone(),
                weight: weight as f32,
            })
            .collect()
    }

    /// 从打错后改对的记录里数出把哪个键按成了旁边的哪个键：(敲的, 想敲的, 次数)。
    pub fn slips(&self) -> Vec<(u8, u8, u32)> {
        let mut found: BTreeMap<(u8, u8), u32> = BTreeMap::new();
        for input in self.inputs.values().flatten().filter(|i| i.fixes > 0) {
            let typed: Vec<u8> = input.keys.bytes().filter(|&b| b != b'\'').collect();
            let wanted: Vec<u8> = input.pinyin.bytes().filter(|&b| b != b' ').collect();
            if typed.len() != wanted.len() {
                continue;
            }
            let mut differ = typed.iter().zip(&wanted).filter(|(a, b)| a != b);
            if let (Some((&a, &b)), None) = (differ.next(), differ.next())
                && b.is_ascii_lowercase()
                && neighbors(a, b)
            {
                *found.entry((a, b)).or_default() += input.fixes;
            }
        }
        found.into_iter().map(|((a, b), n)| (a, b, n)).collect()
    }

    pub fn pair_weight(&self, prev: &str, next: &str) -> f64 {
        self.pairs.get(&(prev.to_string(), next.to_string())).copied().unwrap_or(0.0)
    }

    pub fn delete(&mut self, units: &[Unit], text: &str) {
        let key = unit_key(units);
        if let Some(list) = self.entries.get_mut(&key) {
            list.retain(|e| e.text != text);
        }
        self.send(Write::Delete(key, text.to_string()));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.pairs.clear();
        self.inputs.clear();
        self.send(Write::Clear);
    }

    pub fn len(&self) -> usize {
        self.entries.values().map(|v| v.len()).sum()
    }

    fn evict_if_needed(&mut self) {
        let total = self.len();
        if total <= MAX_ENTRIES {
            return;
        }
        let now = now_secs();
        let mut all: Vec<(f64, String, String)> = self
            .entries
            .values()
            .flatten()
            .map(|e| (decayed(e.weight, e.last_used, now), e.key.clone(), e.text.clone()))
            .collect();
        all.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for (_, k, t) in all.into_iter().take(total - MAX_ENTRIES) {
            if let Some(list) = self.entries.get_mut(&k) {
                list.retain(|e| e.text != t);
            }
            self.send(Write::Delete(k, t));
        }
    }
}

impl Drop for History {
    fn drop(&mut self) {
        // 先关掉发送端，等后台线程把已排队的写入做完。
        self.writer.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(s: &[&str]) -> Vec<Unit> {
        s.iter().map(|x| Unit { kind: 'f', text: x.to_string() }).collect()
    }

    #[test]
    fn records_and_persists() {
        let dir = std::env::temp_dir().join(format!("pime-hist-{}", now_secs()));
        let path = dir.join("h.sqlite");
        {
            let mut h = History::open(&path).unwrap();
            h.record(&units(&["zuo", "shang", "jiao"]), "左上角", "", None);
            assert_eq!(h.lookup(&units(&["zuo", "shang", "jiao"]))[0].0.text, "左上角");
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let h = History::open(&path).unwrap();
        let got = h.lookup(&units(&["zuo", "shang", "jiao"]));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.text, "左上角");
        let partial = vec![
            Unit { kind: 'p', text: "z".into() },
            Unit { kind: 'p', text: "s".into() },
            Unit { kind: 'p', text: "j".into() },
        ];
        assert_eq!(h.lookup(&partial)[0].0.text, "左上角");
        let t = std::time::Instant::now();
        for _ in 0..200 {
            let _ = h.lookup(&units(&["zuo", "shang", "jiao"]));
        }
        let each = t.elapsed().as_secs_f64() * 1000.0 / 200.0;
        assert!(each < 1.0, "lookup {each:.3} ms");
        let _ = std::fs::remove_dir_all(dir);
    }
}
