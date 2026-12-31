//! 按习惯调整候选顺序，以及输入日志。

use std::path::{Path, PathBuf};

use pime_core::engine::{Engine, EngineOptions, Key};
use pime_core::history::History;
use serde_json::Value;

fn model_dir() -> PathBuf {
    std::env::var_os("PIME_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/feather/onnx"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pime-habit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn open(history: Option<&Path>) -> Engine {
    Engine::open(&model_dir(), history, EngineOptions::default()).unwrap()
}

fn type_keys(engine: &mut Engine, keys: &str) {
    for ch in keys.chars() {
        engine.handle(Key::Char(ch));
    }
}

fn top(engine: &Engine) -> String {
    engine.all_candidates()[0].text.clone()
}

fn position(engine: &Engine, text: &str) -> usize {
    engine.all_candidates().iter().position(|c| c.text == text).unwrap_or_else(|| panic!("没有候选 {text}"))
}

fn choose(engine: &mut Engine, text: &str) -> Option<String> {
    let index = position(engine, text);
    engine.select_index(index).commit
}

/// 排在后面的某个整句。整句一定用掉全部按键，开头的词则不一定。
fn later(engine: &Engine, units: usize, skip: &[&str]) -> String {
    engine
        .all_candidates()
        .iter()
        .skip(1)
        .rev()
        .find(|c| c.source == "sentence" && c.units == units && !skip.contains(&c.text.as_str()))
        .map(|c| c.text.clone())
        .expect("没有靠后的整句")
}

fn delete(engine: &mut Engine, text: &str) {
    for _ in text.chars() {
        engine.handle(Key::Backspace);
    }
}

#[test]
fn one_deliberate_pick_goes_first_and_the_latest_wins() {
    let mut engine = open(None);
    type_keys(&mut engine, "shiyan");
    let first = later(&engine, 2, &[]);
    assert_eq!(choose(&mut engine, &first), Some(first.clone()));
    engine.clear_context();
    type_keys(&mut engine, "shiyan");
    assert_eq!(top(&engine), first);

    let second = later(&engine, 2, &[&first]);
    assert_eq!(choose(&mut engine, &second), Some(second.clone()));
    engine.clear_context();
    type_keys(&mut engine, "shiyan");
    assert_eq!(top(&engine), second);
    // 上屏的就是习惯词，按键全部用掉。
    assert_eq!(engine.handle(Key::Space).commit, Some(second));
    assert!(!engine.composing());
}

#[test]
fn picking_piece_by_piece_teaches_the_whole() {
    let mut engine = open(None);
    type_keys(&mut engine, "shiyan");
    let index = engine.all_candidates().iter().rposition(|c| c.units == 1).unwrap();
    assert!(engine.select_index(index).commit.is_none());
    let index = engine.all_candidates().iter().rposition(|c| c.units == 1 && c.source == "char").unwrap();
    let word = engine.select_index(index).commit.unwrap();
    engine.clear_context();
    type_keys(&mut engine, "shiyan");
    assert_eq!(top(&engine), word);
}

#[test]
fn deleting_and_choosing_again_undoes_the_wrong_word() {
    let mut engine = open(None);
    type_keys(&mut engine, "shiyan");
    let wrong = engine.handle(Key::Space).commit.unwrap();
    let learned = engine.history_len();
    delete(&mut engine, &wrong);
    type_keys(&mut engine, "shiyan");
    let right = later(&engine, 2, &[&wrong]);
    assert_eq!(choose(&mut engine, &right), Some(right.clone()));
    // 删掉的那次不再算数，只剩改选的。
    assert_eq!(engine.history_len(), learned);
    engine.clear_context();
    type_keys(&mut engine, "shiyan");
    assert_eq!(top(&engine), right);
}

#[test]
fn abandoned_initials_learn_what_was_typed_in_full() {
    let mut engine = open(None);
    type_keys(&mut engine, "wmb");
    engine.handle(Key::Escape);
    type_keys(&mut engine, "womingbai");
    let word = later(&engine, 3, &[]);
    assert_eq!(choose(&mut engine, &word), Some(word.clone()));
    engine.clear_context();
    type_keys(&mut engine, "wmb");
    assert_eq!(top(&engine), word);
    assert_eq!(engine.handle(Key::Space).commit, Some(word));
}

#[test]
fn single_characters_follow_the_context() {
    let mut engine = open(None);
    type_keys(&mut engine, "he");
    choose(&mut engine, "河");
    engine.clear_context();
    type_keys(&mut engine, "he");
    assert_eq!(top(&engine), "河");
    engine.handle(Key::Escape);
    engine.clear_context();
    engine.set_context("审");
    type_keys(&mut engine, "he");
    assert_eq!(top(&engine), "核");
}

#[test]
fn automatic_commits_are_not_habits() {
    let mut engine = open(None);
    type_keys(&mut engine, "shiyan");
    let before = top(&engine);
    engine.handle(Key::Right);
    let other = engine.handle_auto(Key::Space).commit.unwrap();
    assert_ne!(other, before);
    engine.clear_context();
    type_keys(&mut engine, "shiyan");
    assert_eq!(top(&engine), before);
}

#[test]
fn nine_keys_remember_the_pick() {
    let mut engine = open(None);
    engine.set_t9(true);
    type_keys(&mut engine, "64426");
    let word = later(&engine, 2, &[]);
    assert_eq!(choose(&mut engine, &word), Some(word.clone()));
    engine.clear_context();
    type_keys(&mut engine, "64426");
    assert_eq!(top(&engine), word);
}

#[test]
fn habits_survive_restart_and_old_databases_are_upgraded() {
    let dir = temp_dir("db");
    let db = dir.join("history.sqlite");
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(
            "CREATE TABLE inputs(keys TEXT NOT NULL, text TEXT NOT NULL, pinyin TEXT NOT NULL,
                count INTEGER NOT NULL, fixes INTEGER NOT NULL, last_used INTEGER NOT NULL, PRIMARY KEY(keys, text));
             INSERT INTO inputs VALUES('nihou', '你好', 'ni hao', 0, 2, 1);",
        )
        .unwrap();
    {
        let mut history = History::open(&db).unwrap();
        assert_eq!(history.corrections("nihou").len(), 1);
        history.record_habit("shiyan", "食盐", "shi yan", "");
    }
    let history = History::open(&db).unwrap();
    assert_eq!(history.habit("shiyan").map(|i| i.text.as_str()), Some("食盐"));
    assert_eq!(history.corrections("nihou").len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn journal_records_the_whole_story() {
    let dir = temp_dir("journal");
    let db = dir.join("history.sqlite");
    let log = dir.join("events.jsonl");
    {
        let mut engine = open(Some(&db));
        engine.set_context("电话 13800001111 的");
        type_keys(&mut engine, "wmb");
        engine.handle(Key::Escape);
        type_keys(&mut engine, "shiyan");
        let wrong = engine.handle(Key::Space).commit.unwrap();
        delete(&mut engine, &wrong);
        type_keys(&mut engine, "shiyan");
        let right = later(&engine, 2, &[&wrong]);
        choose(&mut engine, &right);
    }
    let events: Vec<Value> =
        std::fs::read_to_string(&log).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let kinds: Vec<&str> = events.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["abandon", "commit", "erase", "commit"]);
    assert_eq!(events[0]["keys"], "wmb");
    assert_eq!(events[0]["context"], "电话 *********** 的");
    assert_eq!(events[1]["picks"][0]["rank"], 0);
    assert_eq!(events[2]["ref"], events[1]["id"]);
    let last = &events[3];
    assert_eq!(last["layout"], "qwerty");
    assert!(last["picks"][0]["rank"].as_u64().unwrap() > 0);
    let tags: Vec<&str> = last["tags"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
    assert!(tags.contains(&"not_first") && tags.contains(&"retype"), "{tags:?}");
    assert!(last["prior"].as_array().unwrap().contains(&events[1]["id"]));

    let mut engine = open(Some(&db));
    engine.set_journal(false);
    type_keys(&mut engine, "nihao");
    engine.handle(Key::Space);
    engine.clear_history();
    drop(engine);
    assert!(!log.exists());
    let _ = std::fs::remove_dir_all(dir);
}
