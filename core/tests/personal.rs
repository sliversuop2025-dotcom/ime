//! 个人词进整句、英文原文提前、模糊音、常按错的键。这些只有自己搜词的后端（Songyan）有。

use std::path::PathBuf;

use pime_core::engine::{Engine, EngineOptions, Key};
use pime_core::sounds;

fn open() -> Option<Engine> {
    let dir = std::env::var_os("PIME_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/songyan"));
    if !dir.join("ice.bin").exists() {
        eprintln!("{} 不是 Songyan 模型，跳过", dir.display());
        return None;
    }
    let mut engine = Engine::open(&dir, None, EngineOptions::default()).unwrap();
    engine.set_association(false);
    Some(engine)
}

/// 从头打一串，返回全部候选。
fn typed(engine: &mut Engine, keys: &str) -> Vec<String> {
    engine.handle(Key::Escape);
    engine.clear_context();
    keys.chars().for_each(|c| drop(engine.handle(Key::Char(c))));
    engine.all_candidates().iter().map(|c| c.text.clone()).collect()
}

fn pick(engine: &mut Engine, text: &str) -> Option<String> {
    let at = engine.all_candidates().iter().position(|c| c.text == text).unwrap_or_else(|| panic!("没有候选 {text}"));
    engine.select_index(at).commit
}

#[test]
fn a_name_picked_once_is_used_inside_sentences() {
    let Some(mut engine) = open() else { return };
    let sentence = "yunxijintianlaile";
    assert!(!typed(&mut engine, sentence).iter().take(5).any(|t| t.contains("芸熙")));
    typed(&mut engine, "yunxi");
    pick(&mut engine, "芸");
    pick(&mut engine, "熙");
    assert!(typed(&mut engine, sentence)[0].starts_with("芸熙"));
    // 关掉学习就当没有这个词，清空记录也一样。
    engine.set_learning(false);
    assert!(!typed(&mut engine, sentence)[0].contains("芸熙"));
    engine.set_learning(true);
    assert!(typed(&mut engine, sentence)[0].starts_with("芸熙"));
    engine.clear_history();
    assert!(!typed(&mut engine, sentence)[0].contains("芸熙"));
}

#[test]
fn every_character_of_a_syllable_can_be_picked() {
    let Some(mut engine) = open() else { return };
    let all = typed(&mut engine, "xiaoming");
    assert!(all.iter().any(|t| t == "筱"));
    let common = all.iter().position(|t| t == "小").unwrap();
    assert!(common < all.iter().position(|t| t == "筱").unwrap());
}

#[test]
fn english_words_come_before_forced_chinese() {
    let Some(mut engine) = open() else { return };
    for word in ["docker", "commit", "deploy"] {
        let at = typed(&mut engine, word).iter().position(|t| t == word).unwrap();
        assert!(at < 2, "{word} 排在第 {}", at + 1);
    }
    // 也是完整拼音的不动。
    for (keys, wanted) in [("women", "我们"), ("change", "嫦娥"), ("women", "我们")] {
        let all = typed(&mut engine, keys);
        assert_ne!(all[0], keys, "{wanted} 被原文挤掉");
    }
}

#[test]
fn fuzzy_sounds_are_off_until_enabled() {
    let Some(mut engine) = open() else { return };
    let before = typed(&mut engine, "lihao");
    assert!(!before.contains(&"你好".to_string()));
    engine.set_sounds(sounds::N_L);
    assert!(typed(&mut engine, "lihao").iter().take(5).any(|t| t == "你好"));
    let single = typed(&mut engine, "li");
    let at = |c: &str| single.iter().position(|t| t == c).unwrap();
    assert!(at("里") < at("你"));
    engine.set_sounds(0);
    assert_eq!(typed(&mut engine, "lihao"), before);
}

#[test]
fn picking_a_fuzzy_character_takes_the_letters_that_were_typed() {
    let Some(mut engine) = open() else { return };
    engine.set_sounds(sounds::Z_ZH | sounds::F_H);
    // zong 当 zhong 读，只该吃掉 4 个字母。
    typed(&mut engine, "zongguo");
    pick(&mut engine, "中");
    assert_eq!(pick(&mut engine, "国").as_deref(), Some("中国"));
    // fuang 不是合法音节，也读得出来。
    assert!(typed(&mut engine, "fuangse").iter().take(3).any(|t| t == "黄色"));
}

#[test]
fn a_word_missing_from_the_english_list_is_learned_after_one_pick() {
    let Some(mut engine) = open() else { return };
    assert_ne!(typed(&mut engine, "jira")[0], "jira");
    pick(&mut engine, "jira");
    assert_eq!(typed(&mut engine, "jira")[0], "jira");
}

#[test]
fn unknown_words_follow_a_far_fetched_reading() {
    let Some(mut engine) = open() else { return };
    // 词表里没有，中文又是硬凑的：首选不动，原文排第二。
    assert_eq!(typed(&mut engine, "pytest")[1], "pytest");
    // 正常的简拼混打不受影响。
    assert_ne!(typed(&mut engine, "jintiantq")[1], "jintiantq");
}
