//! 输入日志：从按键到选词的过程按行写成 JSON，只存本机，导出后用来分析和训练。

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// 单个文件超过这个大小就换新的，旧的只留一份。
const MAX_BYTES: u64 = 20 * 1024 * 1024;

/// 给写入线程的一条消息，`line` 为空表示清空。
struct Message {
    line: Option<String>,
}

pub struct Journal {
    tx: Option<Sender<Message>>,
    thread: Option<JoinHandle<()>>,
    seq: u64,
}

struct Sink {
    path: PathBuf,
    file: Option<File>,
    size: u64,
}

/// 换下来的旧文件：`events.jsonl` -> `events.1.jsonl`。
fn old_path(path: &Path) -> PathBuf {
    path.with_extension("1.jsonl")
}

impl Sink {
    fn append(&mut self, line: &str) -> std::io::Result<()> {
        if self.size > 0 && self.size + line.len() as u64 > MAX_BYTES {
            self.file = None;
            std::fs::rename(&self.path, old_path(&self.path))?;
        }
        if self.file.is_none() {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let file = OpenOptions::new().create(true).append(true).open(&self.path)?;
            self.size = file.metadata()?.len();
            self.file = Some(file);
        }
        if let Some(file) = self.file.as_mut() {
            file.write_all(line.as_bytes())?;
            self.size += line.len() as u64;
        }
        Ok(())
    }

    fn clear(&mut self) {
        self.file = None;
        self.size = 0;
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_file(old_path(&self.path));
    }
}

impl Journal {
    /// 第一次写入时才创建文件。写入放在后台线程，按键路径不等磁盘。
    pub fn open(path: PathBuf) -> Self {
        let (tx, rx) = channel::<Message>();
        let thread = std::thread::Builder::new().name("pime-journal".into()).spawn(move || {
            let mut sink = Sink { path, file: None, size: 0 };
            while let Ok(message) = rx.recv() {
                match message.line {
                    Some(line) => {
                        let _ = sink.append(&line);
                    }
                    None => sink.clear(),
                }
            }
        });
        match thread {
            Ok(thread) => Self { tx: Some(tx), thread: Some(thread), seq: 0 },
            Err(_) => Self { tx: None, thread: None, seq: 0 },
        }
    }

    /// 写一条事件，补上版本、类型、编号和时间，返回编号。
    pub fn write(&mut self, kind: &str, mut event: Value) -> String {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        self.seq += 1;
        let id = format!("{:x}-{}", now.as_millis(), self.seq);
        event["v"] = 1.into();
        event["type"] = kind.into();
        event["id"] = id.as_str().into();
        event["ts"] = now.as_secs().into();
        self.send(Some(format!("{event}\n")));
        id
    }

    pub fn clear(&self) {
        self.send(None);
    }

    fn send(&self, line: Option<String>) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Message { line });
        }
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        // 先关掉发送端，等后台线程把已排队的写入做完。
        self.tx.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_lines_and_clears() {
        let dir = std::env::temp_dir().join(format!("pime-journal-{}", std::process::id()));
        let path = dir.join("events.jsonl");
        {
            let mut journal = Journal::open(path.clone());
            journal.write("commit", serde_json::json!({"text": "你好"}));
            journal.write("abandon", serde_json::json!({"keys": "nh"}));
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["type"], "commit");
        assert_eq!(lines[1]["keys"], "nh");
        assert_ne!(lines[0]["id"], lines[1]["id"]);
        Journal::open(path.clone()).clear();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
