//! 手机上分两步出候选：先给草稿，再给定稿。

use std::path::PathBuf;

use pime_core::engine::{Engine, EngineOptions, Key};

/// 只有雾凇 + Songyan 有草稿，没有模型文件时跳过。
fn engine(t9: bool) -> Option<Engine> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/songyan");
    if !dir.join("ice.bin").exists() {
        return None;
    }
    let mut engine = Engine::open(&dir, None, EngineOptions { association: false, ..Default::default() }).unwrap();
    engine.set_t9(t9);
    Some(engine)
}

fn listed(engine: &Engine) -> Vec<String> {
    engine.all_candidates().iter().map(|c| c.text.clone()).collect()
}

#[test]
fn settled_candidates_match_plain_typing() {
    for (t9, keys) in [(false, "jintaintianqihenhao<<hao"), (true, "5464267442<<42"), (false, "ni'hao"), (false, "hello")] {
        let (Some(mut stepped), Some(mut plain)) = (engine(t9), engine(t9)) else { return };
        for c in keys.chars() {
            let key = if c == '<' { Key::Backspace } else { Key::Char(c) };
            let draft = stepped.handle_draft(key.clone(), false);
            assert!(draft.handled && draft.snapshot.composing);
            assert!(!stepped.all_candidates().is_empty());
            let settled = stepped.settle_draft();
            assert!(!stepped.drafted());
            let expected = plain.handle(key);
            assert_eq!(listed(&stepped), listed(&plain), "{keys} {c}");
            assert_eq!(settled.snapshot.preedit, expected.snapshot.preedit);
        }
    }
}

#[test]
fn space_right_after_a_draft_commits_the_settled_first() {
    let Some(mut engine) = engine(false) else { return };
    for c in "nihao".chars() {
        engine.handle_draft(Key::Char(c), false);
    }
    assert!(engine.drafted());
    assert_eq!(engine.handle_draft(Key::Space, false).commit.as_deref(), Some("你好"));
}

#[test]
fn a_tapped_word_is_the_one_shown() {
    let Some(mut engine) = engine(true) else { return };
    for c in "64426".chars() {
        engine.handle_draft(Key::Char(c), false);
    }
    // 点的是草稿里的词，选词之前定稿可能已经换过顺序。
    let shown = listed(&engine);
    let whole = engine.all_candidates().iter().rposition(|c| c.units == 2 && c.source == "sentence").unwrap();
    engine.settle_draft();
    assert_eq!(engine.select_shown(whole, &shown[whole]).commit.as_deref(), Some(shown[whole].as_str()));
    // 候选里没有的字不能乱选。
    engine.handle_draft(Key::Char('6'), false);
    let missed = engine.select_shown(0, "龘");
    assert!(missed.commit.is_none() && engine.composing());
}

#[test]
fn preparing_a_key_does_not_type_it() {
    let (Some(mut engine), Some(mut plain)) = (engine(false), engine(false)) else { return };
    for c in "qi".chars() {
        engine.handle(Key::Char(c));
        plain.handle(Key::Char(c));
    }
    engine.prepare('p');
    assert_eq!(engine.snapshot().preedit, "qi");
    for c in "lai".chars() {
        engine.handle(Key::Char(c));
        plain.handle(Key::Char(c));
    }
    assert_eq!(listed(&engine), listed(&plain));
}
