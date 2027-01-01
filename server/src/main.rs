//! 引擎进程。Windows 输入法 DLL 会被加载进每个应用，模型只放在这个常驻进程里。
//!
//! 协议：一行一个 JSON 请求，一行一个 JSON 响应。
//! Windows 用命名管道 `\\.\pipe\pinyin-ime`，其他系统用 Unix socket，方便在本机核对协议。

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

use pime_core::engine::{Engine, EngineOptions, Key};
use pime_core::ffi::{parse_command, result_json};
use serde_json::{Value, json};

fn main() -> anyhow::Result<()> {
    let model = std::env::var("PIME_MODEL").map(PathBuf::from).unwrap_or_else(|_| default_model());
    let history = std::env::var("PIME_HISTORY").map(PathBuf::from).unwrap_or_else(|_| default_history());
    let threads = std::env::var("PIME_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    // PIME_JOURNAL=0 关掉输入日志。
    let journal = std::env::var("PIME_JOURNAL").map_or(true, |v| v != "0");
    // 电脑上不推荐下一个词，按实体键盘处理标点。
    let options = EngineOptions { threads, journal, association: false, hardware_keyboard: true, ..Default::default() };
    let mut engine = Engine::open(&model, Some(&history), options)?;
    // PIME_FUZZY 打开模糊音，数字按位组合，见 core/include/pime.h。
    engine.set_sounds(std::env::var("PIME_FUZZY").ok().and_then(|s| s.parse().ok()).unwrap_or(0));
    eprintln!("pime-server ready");
    serve(&mut engine)
}

fn default_model() -> PathBuf {
    let exe = std::env::current_exe().ok();
    let beside = exe.and_then(|e| e.parent().map(|p| p.join("models"))).unwrap_or_default();
    [beside, PathBuf::from("models/songyan")]
        .into_iter()
        .find(|p| p.join("ice.bin").exists() || p.join("laya.feather.onnx").exists())
        .unwrap_or_else(|| PathBuf::from("models/feather/onnx"))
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
            if let Some(app) = req.get("app").and_then(|v| v.as_u64()) {
                engine.switch_client(app);
            }
            // 每个应用各自记中英状态，随按键带过来。
            if let Some(english) = req.get("english").and_then(|v| v.as_bool()) {
                engine.set_english(english);
            }
            if let Some(ctx) = req.get("context").and_then(|v| v.as_str()) {
                engine.set_context(ctx);
            }
            let key = req.get("key").and_then(|v| v.as_str()).unwrap_or("");
            match parse_command(key) {
                Some((k, true)) => result_json(&engine.handle_auto(k)),
                Some((k, false)) => result_json(&engine.handle(k)),
                None => json!({"handled": false, "error": "bad key"}),
            }
        }
        "reset" => result_json(&engine.handle_auto(Key::Escape)),
        "clear" => {
            engine.clear_history();
            json!({"ok": true})
        }
        "ping" => json!({"ok": true}),
        _ => json!({"error": "unknown op"}),
    }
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
