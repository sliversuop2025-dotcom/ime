//! 用模型自带的测试向量核对解码结果，并检查切分和学习规则。

use std::path::PathBuf;

use pime_core::engine::{Engine, EngineOptions, Key};
use pime_core::model::Model;
use pime_core::segment::{Segmenter, Unit};

fn model_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../models/feather/onnx")
}

fn units(spec: &[(char, &str)]) -> Vec<Unit> {
    spec.iter().map(|(k, s)| Unit { kind: *k, text: s.to_string() }).collect()
}

#[test]
fn segmentation() {
    let model = Model::load(&model_dir(), 2).unwrap();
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
    assert_eq!(lone[0], units(&[('f', "m")]));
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
    let mut model = Model::load(&model_dir(), 4).unwrap();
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
