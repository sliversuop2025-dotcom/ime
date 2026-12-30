//! 个人词频与选择学习。只记录用户自己选过的内容，存在本机 SQLite 里，查询全部走内存。

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use rusqlite::Connection;

use crate::segment::Unit;

const HALF_LIFE_DAYS: f64 = 30.0;
const MAX_ENTRIES: usize = 50_000;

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

enum Write {
    Upsert(Entry),
    Pair(String, String, f64, i64),
    Delete(String, String),
    Clear,
}

pub struct History {
    entries: HashMap<String, Vec<Entry>>,
    pairs: HashMap<(String, String), f64>,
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
            PRIMARY KEY(prev, next));",
    )?;
    Ok(conn)
}

impl History {
    /// 不落盘的空记录，用于测试或关闭学习。
    pub fn in_memory() -> Self {
        Self { entries: HashMap::new(), pairs: HashMap::new(), writer: None, thread: None }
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
                    Write::Clear => conn
                        .execute_batch("DELETE FROM entries; DELETE FROM pairs;")
                        .map(|_| 0),
                };
            }
        })?;
        let mut h = Self { entries, pairs, writer: Some(tx), thread: Some(thread) };
        h.evict_if_needed();
        Ok(h)
    }

    fn send(&self, w: Write) {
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
