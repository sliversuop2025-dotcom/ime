//! 用模型自带的测试向量核对解码结果，并检查切分和学习规则。

use std::path::PathBuf;

use pime_core::engine::{COLUMNS, Engine, EngineOptions, Key};
use pime_core::model::Model;
use pime_core::segment::{Segmenter, Unit};

fn model_dir() -> PathBuf {
    std::env::var_os("PIME_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/feather/onnx"))
}

/// 直接测知意 Feather 模型的用例固定用它自己的目录，不跟着 `PIME_MODEL` 换。
fn feather_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/feather/onnx")
}

fn units(spec: &[(char, &str)]) -> Vec<Unit> {
    spec.iter().map(|(k, s)| Unit { kind: *k, text: s.to_string() }).collect()
}

#[test]
fn segmentation() {
    let model = Model::load(&feather_dir(), 2).unwrap();
    let seg = Segmenter::new(&model.vocab.units);
    let one = seg.segment("jintian");
    assert_eq!(one[0], units(&[('f', "jin"), ('f', "tian")]));
    // ti 本身是音节；没打完的尾巴才算部分拼音。
    let partial = seg.segment("jint");
    assert_eq!(partial[0], units(&[('f', "jin"), ('p', "t")]));
    let initials = seg.segment("wmjt");
    assert_eq!(initials[0], units(&[('p', "w"), ('p', "m"), ('p', "j"), ('p', "t")]));
    let mixed = seg.segment("wmjintian");
    assert_eq!(mixed[0], units(&[('p', "w"), ('p', "m"), ('f', "jin"), ('f', "tian")]));
    let ng = seg.segment("ng");
    assert_eq!(ng[0], units(&[('f', "ng")]));
    let lone = seg.segment("m");
    assert_eq!(lone[0], units(&[('p', "m")]));
    // 末尾的 m、n 是下一个字的声母，不是“唔”“嗯”。
    assert_eq!(seg.segment("wom")[0], units(&[('f', "wo"), ('p', "m")]));
    assert_eq!(seg.segment("hain")[0], units(&[('f', "hai"), ('p', "n")]));
    // 简拼里的 zh、ch、sh 不拆开。
    assert_eq!(seg.segment("zhge")[0], units(&[('p', "zh"), ('f', "ge")]));
    assert_eq!(seg.segment("shme")[0], units(&[('p', "sh"), ('f', "me")]));
    // 最长音节走不通时退回较短的，fan + i 不成立就切成 fa ni。
    assert_eq!(seg.segment("fani")[0], units(&[('f', "fa"), ('f', "ni")]));
    assert_eq!(seg.segment("xini")[0], units(&[('f', "xi"), ('f', "ni")]));
    assert_eq!(seg.segment("hen").len(), 1);
    let ambiguous = seg.segment("fangan");
    assert_eq!(ambiguous.len(), 2);
    assert_eq!(ambiguous[0], units(&[('f', "fang"), ('f', "an")]));
    assert_eq!(ambiguous[1], units(&[('f', "fan"), ('f', "gan")]));
    let split = seg.segment("xi'an");
    assert_eq!(split[0], units(&[('f', "xi"), ('f', "an")]));
    assert!(seg.segment("ni3").is_empty());
}

#[test]
fn composition_matches_reference() {
    let mut model = Model::load(&feather_dir(), 4).unwrap();
    // 参考实现 example.py 的输出：去公园散步 排第一。
    let got = model
        .compose("今天天气很好，我们", &units(&[('f', "qu"), ('f', "gong"), ('f', "yuan"), ('f', "san"), ('f', "bu")]), 8, 5, true, None)
        .unwrap();
    assert_eq!(got[0].text, "去公园散步");
    let mixed = model
        .compose("", &units(&[('p', "w"), ('p', "m"), ('f', "ming"), ('f', "tian"), ('f', "jian")]), 8, 5, true, None)
        .unwrap();
    assert_eq!(mixed[0].text, "我们明天见");
}

#[test]
fn learning_promotes_choice() {
    let dir = std::env::temp_dir().join(format!("pime-test-{}", std::process::id()));
    let db = dir.join("h.sqlite");
    let options = EngineOptions::default();
    let mut engine = Engine::open(&model_dir(), Some(&db), options.clone()).unwrap();
    for ch in "zuoshangjiao".chars() {
        engine.handle(Key::Char(ch));
    }
    let before = engine.snapshot();
    let target = "左上角";
    let pos = before.candidates.iter().position(|c| c.text == target);
    if pos != Some(0) {
        // 找到目标所在页并选中它。
        let idx = (0..).find_map(|_| {
            let s = engine.snapshot();
            if let Some(i) = s.candidates.iter().position(|c| c.text == target) {
                Some(i)
            } else {
                engine.handle(Key::PageDown);
                None
            }
        });
        if let Some(i) = idx {
            engine.handle(Key::Char(char::from_digit(i as u32 + 1, 10).unwrap()));
        }
    } else {
        engine.handle(Key::Space);
    }
    for ch in "zuoshangjiao".chars() {
        engine.handle(Key::Char(ch));
    }
    let after = engine.snapshot();
    assert_eq!(after.candidates[0].text, target);
    drop(engine);
    // 重启后仍然有效。
    let mut again = Engine::open(&model_dir(), Some(&db), options).unwrap();
    for ch in "zuoshangjiao".chars() {
        again.handle(Key::Char(ch));
    }
    assert_eq!(again.snapshot().candidates[0].text, target);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn grid_navigation() {
    let options = EngineOptions { learning: false, ..Default::default() };
    let mut engine = Engine::open(&model_dir(), None, options).unwrap();
    for ch in "biru".chars() {
        engine.handle(Key::Char(ch));
    }
    let bar = engine.snapshot();
    assert!(bar.pages > 1 && !bar.expanded && bar.grid.is_empty());

    engine.handle(Key::Down);
    let open = engine.snapshot();
    assert!(open.expanded && open.page == 0);
    assert!(open.grid.iter().all(|row| row.iter().map(|c| c.span()).sum::<usize>() <= COLUMNS));

    engine.handle(Key::Right);
    engine.handle(Key::Down);
    let second = engine.snapshot();
    assert_eq!((second.page, second.highlight), (1, 1));
    engine.handle(Key::Up);
    engine.handle(Key::Up);
    assert!(!engine.snapshot().expanded);

    let first = engine.snapshot().candidates[0].text.clone();
    assert_eq!(engine.handle(Key::Pick(0, 0)).commit, Some(first));
    assert!(!engine.composing());
}

/// 不落盘、开着学习的引擎。
fn memory_engine() -> Engine {
    Engine::open(&model_dir(), None, EngineOptions::default()).unwrap()
}

fn type_keys(engine: &mut Engine, keys: &str) {
    for ch in keys.chars() {
        engine.handle(Key::Char(ch));
    }
}

/// 候选里选中 `text`。
fn choose(engine: &mut Engine, text: &str) -> Option<String> {
    let index = engine.all_candidates().iter().position(|c| c.text == text).unwrap_or_else(|| panic!("没有候选 {text}"));
    engine.select_index(index).commit
}

fn first(engine: &Engine) -> (&str, &str) {
    let c = &engine.all_candidates()[0];
    (c.text.as_str(), c.source)
}

#[test]
fn common_words_first_unless_context_is_clear() {
    let mut engine = memory_engine();
    engine.set_context("的");
    type_keys(&mut engine, "he");
    assert_eq!(first(&engine).0, "和");
    engine.handle(Key::Escape);
    engine.clear_context();
    engine.set_context("审");
    type_keys(&mut engine, "he");
    assert_eq!(first(&engine).0, "核");
    engine.handle(Key::Escape);
    engine.clear_context();
    type_keys(&mut engine, "wom");
    assert_eq!(first(&engine).0, "我们");
}

#[test]
fn single_character_choice_is_remembered() {
    let mut engine = memory_engine();
    for _ in 0..2 {
        type_keys(&mut engine, "he");
        choose(&mut engine, "河");
        engine.clear_context();
    }
    type_keys(&mut engine, "he");
    assert_eq!(first(&engine), ("河", "user"));
}

#[test]
fn backspacing_and_retyping_teaches_the_typo() {
    let mut engine = memory_engine();
    type_keys(&mut engine, "wmen");
    engine.handle(Key::Backspace);
    engine.handle(Key::Backspace);
    engine.handle(Key::Backspace);
    type_keys(&mut engine, "omen");
    choose(&mut engine, "我们");
    type_keys(&mut engine, "wmen");
    assert_eq!(first(&engine), ("我们", "fix"));
    assert_eq!(engine.handle(Key::Space).commit.as_deref(), Some("我们"));
}

#[test]
fn escaping_and_retyping_teaches_the_typo() {
    let mut engine = memory_engine();
    type_keys(&mut engine, "zhge");
    engine.handle(Key::Escape);
    type_keys(&mut engine, "zhege");
    choose(&mut engine, "这个");
    type_keys(&mut engine, "zhge");
    assert_eq!(first(&engine), ("这个", "fix"));
}

#[test]
fn deleting_committed_text_teaches_the_typo() {
    let mut engine = memory_engine();
    type_keys(&mut engine, "shme");
    let wrong = engine.handle(Key::Space).commit.unwrap();
    for _ in wrong.chars() {
        assert!(!engine.handle(Key::Backspace).handled);
    }
    type_keys(&mut engine, "shenme");
    choose(&mut engine, "什么");
    type_keys(&mut engine, "shme");
    assert_eq!(first(&engine), ("什么", "fix"));
    // 删掉这个候选后不再记着。
    engine.handle(Key::DeleteCandidate);
    assert!(engine.all_candidates().iter().all(|c| c.source != "fix"));
}

#[test]
fn well_formed_typo_needs_two_corrections_and_ranks_second() {
    let mut engine = memory_engine();
    for round in 0..2 {
        type_keys(&mut engine, "nihou");
        engine.handle(Key::Escape);
        type_keys(&mut engine, "nihao");
        choose(&mut engine, "你好");
        type_keys(&mut engine, "nihou");
        let found = engine.all_candidates().iter().position(|c| c.source == "fix");
        assert_eq!(found, (round == 1).then_some(1));
        // 这次放弃的串和下一轮的一样，清掉免得重复记。
        engine.handle(Key::Escape);
        engine.clear_context();
    }
}

#[test]
fn swapped_letters_are_corrected_while_typing() {
    let mut engine = memory_engine();
    type_keys(&mut engine, "nihoa");
    assert_eq!(first(&engine), ("你好", "fix"));
    assert_eq!(engine.handle(Key::Space).commit.as_deref(), Some("你好"));
    // 选过一次纠错，下次按记录给出。
    type_keys(&mut engine, "nihoa");
    assert_eq!(first(&engine), ("你好", "fix"));
}

#[test]
fn single_key_mistakes_are_corrected() {
    let mut engine = memory_engine();
    // 依次是按到邻键、漏字母、多字母、跨音节打反；最后一个整句看着合法但不通顺。
    let cases =
        [("nihso", "你好"), ("zhonguo", "中国"), ("shijan", "时间"), ("nihhao", "你好"), ("kyei", "可以"), ("wonen", "我们")];
    for (keys, expected) in cases {
        type_keys(&mut engine, keys);
        assert_eq!(first(&engine), (expected, "fix"), "{keys}");
        engine.handle(Key::Escape);
        engine.clear_context();
    }
}

#[test]
fn nothing_to_correct_in_short_initial_or_english_input() {
    let mut engine = memory_engine();
    for keys in ["nha", "wmsj", "github", "android"] {
        type_keys(&mut engine, keys);
        assert!(engine.all_candidates().iter().all(|c| c.source != "fix"), "{keys}");
        engine.handle(Key::Escape);
        engine.clear_context();
    }
}

#[test]
fn english_prefix_is_not_taken_over_by_a_correction() {
    let mut engine = memory_engine();
    engine.set_context("你现在使用");
    type_keys(&mut engine, "devi");
    assert_eq!(first(&engine), ("devi", "raw"));
    assert!(engine.all_candidates().iter().any(|c| c.source == "en" && c.text.starts_with("devi")));
}

#[test]
fn unfinished_tail_is_not_taken_over_by_a_correction() {
    let mut engine = memory_engine();
    // 正在打“发你一个”，末尾的 y 是下一个字，不能让“翻译”顶到第一个。
    type_keys(&mut engine, "faniy");
    assert_ne!(first(&engine).1, "fix");
    engine.handle(Key::Escape);
    engine.clear_context();
    type_keys(&mut engine, "jintain");
    assert_eq!(first(&engine), ("今天", "fix"));
    engine.handle(Key::Escape);
    engine.clear_context();
    type_keys(&mut engine, "fani");
    assert_eq!(first(&engine).0, "发你");
}

#[test]
fn context_outranks_personal_habit() {
    let mut engine = memory_engine();
    for _ in 0..6 {
        type_keys(&mut engine, "he");
        choose(&mut engine, "和");
        engine.clear_context();
    }
    let mut top = |context: &str| {
        engine.clear_context();
        engine.set_context(context);
        type_keys(&mut engine, "he");
        let text = first(&engine).0.to_string();
        engine.handle(Key::Escape);
        text
    };
    assert_eq!(top(""), "和");
    assert_eq!(top("今天结束了。"), "和");
    assert_eq!(top("审"), "核");
    assert_eq!(top("我想"), "和");
    // 发送之后输入框是空的，读到的上文是空串，上一条消息不该再左右单字。
    engine.clear_context();
    engine.set_context("审");
    assert!(!engine.handle(Key::Enter).handled);
    engine.set_context("");
    type_keys(&mut engine, "he");
    assert_eq!(first(&engine).0, "和");
}

#[test]
fn english_keeps_preedit_so_enter_stays_in_the_ime() {
    let mut engine = memory_engine();
    type_keys(&mut engine, "device");
    assert_eq!(engine.snapshot().preedit, "device");
    let result = engine.handle(Key::Enter);
    assert!(result.handled);
    assert_eq!(result.commit.as_deref(), Some("device"));
}

#[test]
fn chinese_words_are_associated_after_commit() {
    let mut engine = memory_engine();
    type_keys(&mut engine, "women");
    choose(&mut engine, "我们");
    let after = engine.snapshot();
    assert!(after.associating && !after.composing);
    assert!(!after.candidates.is_empty() && after.candidates.iter().all(|c| !c.text.is_ascii()));
    let top = after.candidates[0].text.clone();
    assert_eq!(engine.handle(Key::Space).commit, Some(top));
    // 选中联想词后不再继续联想。
    assert!(!engine.snapshot().associating);
    // 退格交给应用。
    assert!(!engine.handle(Key::Backspace).handled);
    assert!(!engine.snapshot().associating);
}

#[test]
fn english_words_are_associated_after_english_commit() {
    let mut engine = memory_engine();
    type_keys(&mut engine, "device");
    engine.handle(Key::Enter);
    let after = engine.snapshot();
    assert!(after.associating);
    assert!(!after.candidates.is_empty() && after.candidates.iter().all(|c| c.text.is_ascii()));
    let top = after.candidates[0].text.clone();
    assert!(engine.handle(Key::Space).commit.as_deref().is_some_and(|t| t.contains(&top)));
    // 选中联想词后不再继续联想。
    assert!(!engine.snapshot().associating);
    type_keys(&mut engine, "n");
    assert!(!engine.snapshot().associating && engine.composing());
}

#[test]
fn english_mode_completes_the_word_being_typed() {
    let mut engine = memory_engine();
    engine.set_english(true);
    type_keys(&mut engine, "hel");
    let typing = engine.snapshot();
    assert_eq!(typing.preedit, "hel");
    assert_eq!(typing.candidates[0].text, "hel");
    assert!(typing.candidates.iter().any(|c| c.text.len() > 3 && c.text.to_lowercase().starts_with("hel")));
    assert_eq!(engine.handle(Key::Space).commit.as_deref(), Some("hel "));
}

#[test]
fn habit_alone_decides_a_single_syllable_without_context() {
    let mut engine = memory_engine();
    type_keys(&mut engine, "ge");
    assert_eq!(first(&engine).0, "个");
    engine.handle(Key::Escape);
    for _ in 0..2 {
        type_keys(&mut engine, "ge");
        choose(&mut engine, "哥");
        engine.clear_context();
    }
    type_keys(&mut engine, "ge");
    assert_eq!(first(&engine), ("哥", "user"));
}

/// 分次选字时后面的字按常见度排，不跟着前一个字走。没有雾凇资源时跳过。
#[test]
fn picking_character_by_character_prefers_common_characters() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/songyan");
    if !dir.join("ice.bin").exists() {
        return;
    }
    let mut engine = Engine::open(&dir, None, EngineOptions::default()).unwrap();
    type_keys(&mut engine, "gangge");
    assert!(choose(&mut engine, "刚").is_none());
    let top: Vec<&str> = engine.all_candidates().iter().take(5).map(|c| c.text.as_str()).collect();
    assert!(top.starts_with(&["个", "哥"]), "{top:?}");
}

/// 第一次选字时，“尴尬”这类把 gang 拆成 gan g 凑出来的词不能挡在“刚”前面。
#[test]
fn forced_words_do_not_bury_the_characters() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/songyan");
    if !dir.join("ice.bin").exists() {
        return;
    }
    let mut engine = Engine::open(&dir, None, EngineOptions::default()).unwrap();
    type_keys(&mut engine, "gangge");
    let place = |engine: &Engine, text: &str| engine.all_candidates().iter().position(|c| c.text == text);
    let gang = place(&engine, "刚").unwrap();
    assert!(gang < 10, "{gang}");
    assert!(place(&engine, "尴尬").is_none_or(|at| at > gang));
    // 真的在打简拼时，词仍然在单字前面。
    engine.handle(Key::Escape);
    type_keys(&mut engine, "zgr");
    assert!(place(&engine, "中国").unwrap() < place(&engine, "中").unwrap_or(usize::MAX));
}

/// 同音词很多时，常用单字排在生僻词前面，常用词仍在最前，生僻词也还选得到。
#[test]
fn rare_homophones_come_after_common_characters() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/songyan");
    if !dir.join("ice.bin").exists() {
        return;
    }
    let mut engine = Engine::open(&dir, None, EngineOptions::default()).unwrap();
    type_keys(&mut engine, "lishi");
    let place = |text: &str| engine.all_candidates().iter().position(|c| c.text == text).unwrap_or_else(|| panic!("没有 {text}"));
    assert_eq!(place("历史"), 0);
    assert!(place("里") < place("砾石"));
    assert!(place("李") < 21);
}

/// 选过一次“刚”“哥”，再在“刚”后面选时“哥”排第一；换到“那”后面，仍是更常用的“个”在前。
#[test]
fn a_picked_character_leads_only_after_the_same_one() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/songyan");
    if !dir.join("ice.bin").exists() {
        return;
    }
    let mut engine = Engine::open(&dir, None, EngineOptions::default()).unwrap();
    type_keys(&mut engine, "gangge");
    choose(&mut engine, "刚");
    assert_eq!(choose(&mut engine, "哥").as_deref(), Some("刚哥"));
    for (keys, head, expected) in [("gangge", "刚", "哥"), ("nage", "那", "个")] {
        engine.clear_context();
        type_keys(&mut engine, keys);
        choose(&mut engine, head);
        assert_eq!(first(&engine).0, expected, "{keys}");
        engine.handle(Key::Escape);
    }
}

#[test]
fn initials_starting_with_n_or_m_still_decode() {
    let mut engine = memory_engine();
    type_keys(&mut engine, "nh");
    assert!(engine.all_candidates().iter().take(5).any(|c| c.text == "你好"));
}
