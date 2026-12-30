//! 给 Swift 和 C++ 外壳用的 C 接口。所有返回的字符串都是 UTF-8 JSON，用完要调用 `pime_string_free`。

use std::ffi::{CStr, CString, c_char};
use std::path::Path;
use std::ptr;

use serde_json::{Value, json};

use crate::engine::{Candidate, Engine, EngineOptions, Key, KeyResult};

fn cstr<'a>(p: *const c_char) -> &'a str {
    if p.is_null() {
        return "";
    }
    unsafe { CStr::from_ptr(p) }.to_str().unwrap_or("")
}

fn json_result(engine: &mut Engine, key: Option<Key>, context: Option<&str>) -> *mut c_char {
    if let Some(ctx) = context {
        engine.set_context(ctx);
    }
    let result = match key {
        Some(k) => engine.handle(k),
        None => crate::engine::KeyResult { handled: false, commit: None, snapshot: engine.snapshot() },
    };
    CString::new(result_json(&result).to_string()).map(|s| s.into_raw()).unwrap_or(ptr::null_mut())
}

fn candidates_json(list: &[Candidate]) -> Vec<Value> {
    list.iter()
        .map(|c| json!({"text": c.text, "units": c.units, "source": c.source, "span": c.span()}))
        .collect()
}

/// C 接口和 pime-server 共用的响应格式。
pub fn result_json(result: &KeyResult) -> Value {
    let s = &result.snapshot;
    json!({
        "handled": result.handled,
        "commit": result.commit,
        "preedit": s.preedit,
        "candidates": candidates_json(&s.candidates),
        "page": s.page,
        "pages": s.pages,
        "highlight": s.highlight,
        "composing": s.composing,
        "learning": s.learning,
        "expanded": s.expanded,
        "grid": s.grid.iter().map(|row| candidates_json(row)).collect::<Vec<_>>(),
        "grid_first": s.grid_first,
    })
}

pub fn parse_key(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    let first = chars.next()?;
    if chars.next().is_none() {
        return Some(Key::Char(first));
    }
    if let Some(rest) = name.strip_prefix("pick:") {
        let (row, idx) = rest.split_once(':')?;
        return Some(Key::Pick(row.parse().ok()?, idx.parse().ok()?));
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
        "up" => Key::Up,
        "down" => Key::Down,
        "expand" => Key::Expand,
        "delete" => Key::DeleteCandidate,
        "togglelearning" => Key::ToggleLearning,
        _ => return None,
    })
}

/// 打开引擎。失败返回空指针。`history_path` 为空表示不记录。
#[unsafe(no_mangle)]
pub extern "C" fn pime_open(model_dir: *const c_char, history_path: *const c_char, threads: u32) -> *mut Engine {
    let dir = cstr(model_dir).to_string();
    let hist = cstr(history_path).to_string();
    let options = EngineOptions { threads: threads.max(1) as usize, ..Default::default() };
    let path = if hist.is_empty() { None } else { Some(Path::new(&hist)) };
    match Engine::open(Path::new(&dir), path, options) {
        Ok(e) => Box::into_raw(Box::new(e)),
        Err(err) => {
            eprintln!("pime_open: {err:#}");
            ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn pime_close(engine: *mut Engine) {
    if !engine.is_null() {
        unsafe { drop(Box::from_raw(engine)) };
    }
}

/// 处理一个按键。`key` 是单个字符或 backspace/space/enter/escape/pagedown/pageup/
/// left/right/up/down/expand/delete/pick:行:序号。
/// `context` 是光标前的文字，可为空。
#[unsafe(no_mangle)]
pub extern "C" fn pime_key(engine: *mut Engine, key: *const c_char, context: *const c_char) -> *mut c_char {
    let Some(engine) = (unsafe { engine.as_mut() }) else { return ptr::null_mut() };
    let key = parse_key(cstr(key));
    let ctx = if context.is_null() { None } else { Some(cstr(context)) };
    json_result(engine, key, ctx)
}

/// 放弃当前输入。
#[unsafe(no_mangle)]
pub extern "C" fn pime_reset(engine: *mut Engine) -> *mut c_char {
    let Some(engine) = (unsafe { engine.as_mut() }) else { return ptr::null_mut() };
    json_result(engine, Some(Key::Escape), None)
}

/// 丢掉记住的上文，切换应用时调用。
#[unsafe(no_mangle)]
pub extern "C" fn pime_clear_context(engine: *mut Engine) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.clear_context();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn pime_clear_history(engine: *mut Engine) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.clear_history();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn pime_string_free(s: *mut c_char) {
    if !s.is_null() {
        unsafe { drop(CString::from_raw(s)) };
    }
}
