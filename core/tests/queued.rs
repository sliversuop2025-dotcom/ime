//! 连打时合并解码（`handle_queued`）不能改变结果。

use std::path::PathBuf;

use pime_core::engine::{Engine, EngineOptions, Key};

fn engine(nine: bool) -> Engine {
    let dir = std::env::var_os("PIME_MODEL").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/feather/onnx"));
    let options = EngineOptions { learning: false, ..Default::default() };
    let mut engine = Engine::open(&dir, None, options).unwrap();
    engine.set_t9(nine);
    engine
}

/// `<` 表示退格。
fn keys(text: &str) -> Vec<Key> {
    text.chars().map(|c| if c == '<' { Key::Backspace } else { Key::Char(c) }).collect()
}

fn texts(engine: &Engine) -> Vec<String> {
    engine.all_candidates().iter().map(|c| c.text.clone()).collect()
}

/// 逐键解码和全部排队只解最后一次，候选和随后上屏的文字都要一样。
fn same(nine: bool, typed: &str) {
    let mut eager = engine(nine);
    let mut queued = engine(nine);
    let list = keys(typed);
    let mut last = None;
    let mut plain = None;
    for (i, key) in list.iter().enumerate() {
        plain = Some(eager.handle(key.clone()));
        last = Some(queued.handle_queued(key.clone(), i + 1 < list.len()));
    }
    assert_eq!(texts(&eager), texts(&queued), "{typed}");
    assert_eq!(plain.unwrap().snapshot.preedit, last.unwrap().snapshot.preedit, "{typed}");
    assert_eq!(eager.handle(Key::Space).commit, queued.handle(Key::Space).commit, "{typed}");
}

/// 选词排在还没解码的按键后面时，要先补算。
fn space_while_queued(nine: bool, typed: &str) {
    let mut eager = engine(nine);
    let mut queued = engine(nine);
    for key in keys(typed) {
        eager.handle(key.clone());
        queued.handle_queued(key, true);
    }
    assert_eq!(eager.handle(Key::Space).commit, queued.handle_queued(Key::Space, true).commit, "{typed}");
}

#[test]
fn queued_keys_give_the_same_candidates() {
    for typed in ["nihao", "jintiantianqo<i", "nih<<<wo"] {
        same(false, typed);
    }
    for typed in ["64426", "6442<<426", "546'8426"] {
        same(true, typed);
    }
}

#[test]
fn selecting_flushes_queued_keys() {
    space_while_queued(false, "nihao");
    space_while_queued(true, "64426");
}
