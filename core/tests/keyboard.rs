//! 电脑实体键盘：中文标点，打到一半敲连字符等按英文处理。

use std::path::PathBuf;

use pime_core::engine::{Engine, EngineOptions, Key};

fn open() -> Engine {
    let models = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models");
    let songyan = models.join("songyan");
    let dir = if songyan.join("ice.bin").exists() { songyan } else { models.join("feather/onnx") };
    let options = EngineOptions { learning: false, association: false, hardware_keyboard: true, ..Default::default() };
    Engine::open(&dir, None, options).unwrap()
}

/// 依次按键，返回上屏的全部文字；引擎没接的按键原样算进去。
fn type_keys(engine: &mut Engine, keys: &str) -> String {
    let mut out = String::new();
    for c in keys.chars() {
        let result = engine.handle(if c == ' ' { Key::Space } else { Key::Char(c) });
        if let Some(text) = result.commit {
            out.push_str(&text);
        }
        if !result.handled {
            out.push(c);
        }
    }
    out
}

#[test]
fn punctuation_is_chinese() {
    let mut engine = open();
    assert_eq!(type_keys(&mut engine, ",.?!;:()\\<>[]^_"), "，。？！；：（）、《》【】……——");
    assert_eq!(type_keys(&mut engine, "\"\"''"), "“”‘’");
    assert_eq!(type_keys(&mut engine, "nihao,"), "你好，");
}

#[test]
fn numbers_keep_ascii_separators() {
    let mut engine = open();
    assert_eq!(type_keys(&mut engine, "3.14,12:30"), "3.14,12:30");
}

#[test]
fn hyphen_keeps_english_word_whole() {
    let mut engine = open();
    assert_eq!(type_keys(&mut engine, "e-mail "), "e-mail");
    assert_eq!(type_keys(&mut engine, "gpt-4.1 "), "gpt-4.1 ");
    assert_eq!(type_keys(&mut engine, "wi-Fi,"), "wi-Fi，");
    assert_eq!(type_keys(&mut engine, "iPhone "), "iPhone");
}

#[test]
fn backspace_over_hyphen_returns_to_pinyin() {
    let mut engine = open();
    type_keys(&mut engine, "nihao-");
    engine.handle(Key::Backspace);
    assert_eq!(type_keys(&mut engine, " "), "你好");
}
