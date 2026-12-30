//! 引擎进程。Windows 输入法 DLL 会被加载进每个应用，模型只放在这个常驻进程里。
//!
//! 协议：一行一个 JSON 请求，一行一个 JSON 响应。
//! Windows 用命名管道 `\\.\pipe\pinyin-ime`，其他系统用 Unix socket，方便在本机核对协议。

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

use pime_core::engine::{Engine, EngineOptions, Key};
use serde_json::{Value, json};

fn main() -> anyhow::Result<()> {
    let model = std::env::var("PIME_MODEL").map(PathBuf::from).unwrap_or_else(|_| default_model());
    let history = std::env::var("PIME_HISTORY").map(PathBuf::from).unwrap_or_else(|_| default_history());
    let threads = std::env::var("PIME_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let options = EngineOptions { threads, ..Default::default() };
    let mut engine = Engine::open(&model, Some(&history), options)?;
    eprintln!("pime-server ready");
    serve(&mut engine)
}

fn default_model() -> PathBuf {
    let exe = std::env::current_exe().ok();
    let beside = exe.and_then(|e| e.parent().map(|p| p.join("models"))).unwrap_or_default();
    if beside.join("laya.feather.onnx").exists() {
        beside
    } else {
        PathBuf::from("models/feather/onnx")
    }
}

fn default_history() -> PathBuf {
    if cfg!(windows) {
        let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
        PathBuf::from(base).join("PinyinIME").join("history.sqlite")
    } else {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join("Library/Application Support/PinyinIME/history.sqlite")
    }
}

fn handle_line(engine: &mut Engine, line: &str) -> Value {
    let req: Value = serde_json::from_str(line).unwrap_or(json!({}));
    let op = req.get("op").and_then(|v| v.as_str()).unwrap_or("");
    match op {
        "key" => {
            if let Some(ctx) = req.get("context").and_then(|v| v.as_str()) {
                engine.set_context(ctx);
            }
            let key = req.get("key").and_then(|v| v.as_str()).unwrap_or("");
            match parse_key(key) {
                Some(k) => reply(engine.handle(k)),
                None => json!({"handled": false, "error": "bad key"}),
            }
        }
        "rerank" => {
            engine.rerank_now();
            snapshot(engine)
        }
        "reset" => reply(engine.handle(Key::Escape)),
        "clear" => {
            engine.clear_history();
            json!({"ok": true})
        }
        "ping" => json!({"ok": true}),
        _ => json!({"error": "unknown op"}),
    }
}

fn reply(result: pime_core::engine::KeyResult) -> Value {
    let candidates: Vec<Value> = result
        .snapshot
        .candidates
        .iter()
        .map(|c| json!({"text": c.text, "units": c.units, "source": c.source}))
        .collect();
    json!({
        "handled": result.handled,
        "commit": result.commit,
        "preedit": result.snapshot.preedit,
        "candidates": candidates,
        "page": result.snapshot.page,
        "pages": result.snapshot.pages,
        "highlight": result.snapshot.highlight,
        "composing": result.snapshot.composing,
        "learning": result.snapshot.learning,
    })
}

fn snapshot(engine: &Engine) -> Value {
    let s = engine.snapshot();
    let candidates: Vec<Value> = s
        .candidates
        .iter()
        .map(|c| json!({"text": c.text, "units": c.units, "source": c.source}))
        .collect();
    json!({
        "handled": true,
        "commit": Value::Null,
        "preedit": s.preedit,
        "candidates": candidates,
        "page": s.page,
        "pages": s.pages,
        "highlight": s.highlight,
        "composing": s.composing,
        "learning": s.learning,
    })
}

fn parse_key(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    let first = chars.next()?;
    if chars.next().is_none() {
        return Some(Key::Char(first));
    }
    Some(match name {
        "backspace" => Key::Backspace,
        "space" => Key::Space,
        "enter" => Key::Enter,
        "escape" => Key::Escape,
        "pagedown" => Key::PageDown,
        "pageup" => Key::PageUp,
        "left" => Key::Left,
        "right" => Key::Right,
        "delete" => Key::DeleteCandidate,
        "togglelearning" => Key::ToggleLearning,
        _ => return None,
    })
}

fn serve_stream<R: BufRead, W: Write>(engine: &mut Engine, mut reader: R, mut writer: W) -> std::io::Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let resp = handle_line(engine, line.trim());
        writeln!(writer, "{resp}")?;
        writer.flush()?;
    }
    Ok(())
}

#[cfg(unix)]
fn serve(engine: &mut Engine) -> anyhow::Result<()> {
    use std::os::unix::net::UnixListener;
    let path = std::env::var("PIME_SOCK").unwrap_or_else(|_| "/tmp/pinyin-ime.sock".into());
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    for stream in listener.incoming() {
        let stream = stream?;
        let reader = BufReader::new(stream.try_clone()?);
        serve_stream(engine, reader, stream)?;
    }
    Ok(())
}

#[cfg(windows)]
fn serve(engine: &mut Engine) -> anyhow::Result<()> {
    win::serve_pipe(engine)
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{FromRawHandle, RawHandle};

    type Handle = *mut std::ffi::c_void;
    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
    const PIPE_WAIT: u32 = 0x0000_0000;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;
    const INVALID: Handle = -1isize as Handle;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(
            name: *const u16,
            open_mode: u32,
            pipe_mode: u32,
            max_instances: u32,
            out_buf: u32,
            in_buf: u32,
            timeout: u32,
            security: *mut std::ffi::c_void,
        ) -> Handle;
        fn ConnectNamedPipe(pipe: Handle, overlapped: *mut std::ffi::c_void) -> i32;
        fn DisconnectNamedPipe(pipe: Handle) -> i32;
        fn CloseHandle(h: Handle) -> i32;
    }

    pub fn serve_pipe(engine: &mut Engine) -> anyhow::Result<()> {
        let name: Vec<u16> = OsStr::new(r"\\.\pipe\pinyin-ime").encode_wide().chain(Some(0)).collect();
        loop {
            let pipe = unsafe {
                CreateNamedPipeW(
                    name.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_WAIT,
                    PIPE_UNLIMITED_INSTANCES,
                    64 * 1024,
                    64 * 1024,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if pipe == INVALID {
                anyhow::bail!("CreateNamedPipeW failed");
            }
            let connected = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) };
            if connected == 0 {
                unsafe { CloseHandle(pipe) };
                continue;
            }
            let file = unsafe { std::fs::File::from_raw_handle(pipe as RawHandle) };
            let reader = BufReader::new(file.try_clone()?);
            let _ = serve_stream(engine, reader, file);
            // File 析构时关闭管道句柄，下一轮再创建新的实例。
        }
    }
}
