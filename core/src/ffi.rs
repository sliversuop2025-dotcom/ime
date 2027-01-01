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

fn json_result(engine: &mut Engine, command: Option<(Key, bool)>, context: Option<&str>) -> *mut c_char {
    if let Some(ctx) = context {
        engine.set_context(ctx);
    }
    let result = match command {
        Some((key, true)) => engine.handle_auto(key),
        Some((key, false)) => engine.handle(key),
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
        "associating": s.associating,
        "learning": s.learning,
        "expanded": s.expanded,
        "grid": s.grid.iter().map(|row| candidates_json(row)).collect::<Vec<_>>(),
        "grid_first": s.grid_first,
    })
}

/// 手机键盘的响应：通用格式上加 `all`（全部候选）和 `syllables`（九宫格可选读法），按序号选词。
pub(crate) fn mobile_json(engine: &Engine, result: &KeyResult) -> Value {
    let mut value = result_json(result);
    value["all"] = engine.all_candidates().iter().map(|c| json!({"text": c.text, "units": c.units, "source": c.source})).collect();
    value["syllables"] = json!(engine.syllables());
    value["draft"] = json!(engine.drafted());
    value
}

/// 手机键盘的一次按键。`more` 表示后面还有按键在排队；空按键只返回当前状态。
pub(crate) fn mobile_step(engine: &mut Engine, key: &str, context: Option<&str>, more: bool) -> KeyResult {
    if let Some(text) = context {
        engine.set_context(text);
    }
    match parse_command(key) {
        Some((key, true)) => engine.handle_auto(key),
        Some((key, false)) => engine.handle_queued(key, more),
        None => KeyResult { handled: false, commit: None, snapshot: engine.snapshot() },
    }
}

/// 和 `mobile_step` 相同，但打字和退格先给草稿，响应里 `draft` 为真时再调用 `Engine::settle_draft`。
pub(crate) fn mobile_draft(engine: &mut Engine, key: &str, context: Option<&str>, more: bool) -> KeyResult {
    let Some((typed, false)) = parse_command(key) else { return mobile_step(engine, key, context, more) };
    if let Some(text) = context {
        engine.set_context(text);
    }
    engine.handle_draft(typed, more)
}

/// 手指按在屏幕边缘的键上、还不知道是不是返回手势时，先把结果算好。
#[cfg(target_os = "android")]
pub(crate) fn mobile_prepare(engine: &mut Engine, key: &str, context: Option<&str>) {
    let Some((Key::Char(c), false)) = parse_command(key) else { return };
    if let Some(text) = context {
        engine.set_context(text);
    }
    engine.prepare(c);
}

fn mobile_respond(engine: *mut Engine, operation: impl FnOnce(&mut Engine) -> KeyResult) -> *mut c_char {
    let Some(engine) = (unsafe { engine.as_mut() }) else { return ptr::null_mut() };
    let result = operation(engine);
    CString::new(mobile_json(engine, &result).to_string()).map(|s| s.into_raw()).unwrap_or(ptr::null_mut())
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

/// 解析按键名。`auto:` 前缀表示是输入法自己发的（切换应用、布局时收尾），不当作用户的习惯。
pub fn parse_command(name: &str) -> Option<(Key, bool)> {
    let (auto, name) = match name.strip_prefix("auto:") {
        Some(rest) => (true, rest),
        None => (false, name),
    };
    parse_key(name).map(|key| (key, auto))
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
/// left/right/up/down/expand/delete/pick:行:序号，前面可以带 `auto:`。
/// `context` 是光标前的文字，可为空。
#[unsafe(no_mangle)]
pub extern "C" fn pime_key(engine: *mut Engine, key: *const c_char, context: *const c_char) -> *mut c_char {
    let Some(engine) = (unsafe { engine.as_mut() }) else { return ptr::null_mut() };
    let key = parse_command(cstr(key));
    let ctx = if context.is_null() { None } else { Some(cstr(context)) };
    json_result(engine, key, ctx)
}

/// 手机键盘的按键，响应带全部候选。`more` 见 `mobile_step`。
#[unsafe(no_mangle)]
pub extern "C" fn pime_mobile_key(
    engine: *mut Engine,
    key: *const c_char,
    context: *const c_char,
    more: bool,
) -> *mut c_char {
    let ctx = if context.is_null() { None } else { Some(cstr(context)) };
    mobile_respond(engine, |engine| mobile_step(engine, cstr(key), ctx, more))
}

/// 分两步出候选的按键，见 `mobile_draft`。
#[unsafe(no_mangle)]
pub extern "C" fn pime_mobile_draft(
    engine: *mut Engine,
    key: *const c_char,
    context: *const c_char,
    more: bool,
) -> *mut c_char {
    let ctx = if context.is_null() { None } else { Some(cstr(context)) };
    mobile_respond(engine, |engine| mobile_draft(engine, cstr(key), ctx, more))
}

/// 草稿之后拿定稿。
#[unsafe(no_mangle)]
pub extern "C" fn pime_mobile_settle(engine: *mut Engine) -> *mut c_char {
    mobile_respond(engine, Engine::settle_draft)
}

/// 选 `all` 里的一个词。`text` 是用户看到的文字，`index` 是它当时的序号。
#[unsafe(no_mangle)]
pub extern "C" fn pime_mobile_select(engine: *mut Engine, index: u32, text: *const c_char) -> *mut c_char {
    mobile_respond(engine, |engine| engine.select_shown(index as usize, cstr(text)))
}

/// 九宫格里把开头还没确定的数字认作这个读法。
#[unsafe(no_mangle)]
pub extern "C" fn pime_mobile_pick_syllable(engine: *mut Engine, syllable: *const c_char) -> *mut c_char {
    mobile_respond(engine, |engine| engine.pick_syllable(cstr(syllable)))
}

/// 切换九宫格，切换时放弃正在输入的内容。
#[unsafe(no_mangle)]
pub extern "C" fn pime_set_t9(engine: *mut Engine, on: bool) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.set_t9(on);
    }
}

/// 开关“记住常用词”。
#[unsafe(no_mangle)]
pub extern "C" fn pime_set_learning(engine: *mut Engine, on: bool) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.set_learning(on);
    }
}

/// 放弃当前输入。
#[unsafe(no_mangle)]
pub extern "C" fn pime_reset(engine: *mut Engine) -> *mut c_char {
    let Some(engine) = (unsafe { engine.as_mut() }) else { return ptr::null_mut() };
    json_result(engine, Some((Key::Escape, true)), None)
}

/// 切换英文键盘模式：字母组成单词并给出补全。
#[unsafe(no_mangle)]
pub extern "C" fn pime_set_english(engine: *mut Engine, on: bool) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.set_english(on);
    }
}

/// 开关上屏后的联想词，默认开。
#[unsafe(no_mangle)]
pub extern "C" fn pime_set_association(engine: *mut Engine, on: bool) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.set_association(on);
    }
}

/// 电脑的实体键盘打开：中文标点，打到一半敲连字符等按英文处理。
#[unsafe(no_mangle)]
pub extern "C" fn pime_set_hardware_keyboard(engine: *mut Engine, on: bool) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.set_hardware_keyboard(on);
    }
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

/// 打开哪些模糊音，按位组合，0 是全关。每一位的意思见头文件。
#[unsafe(no_mangle)]
pub extern "C" fn pime_set_fuzzy(engine: *mut Engine, flags: u32) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.set_sounds(flags);
    }
}

/// 开关输入日志。日志写在记录文件旁边的 `events.jsonl`。
#[unsafe(no_mangle)]
pub extern "C" fn pime_set_journal(engine: *mut Engine, on: bool) {
    if let Some(engine) = unsafe { engine.as_mut() } {
        engine.set_journal(on);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn pime_string_free(s: *mut c_char) {
    if !s.is_null() {
        unsafe { drop(CString::from_raw(s)) };
    }
}
