//! 用引擎跑测试集。读 `id<TAB>按键<TAB>上文`，写 `id<TAB>候选(\x01 分隔)<TAB>每键毫秒`。
//! `PIME_MODEL` 选模型目录，`--t9` 按九宫格输入。结果用 `score.py` 打分。
//!
//! `--fast` 只在最后一个键算候选，候选和逐键打一样，但测不了耗时。
//! `--sounds 2047` 打开模糊音，数字是各类开关的位，见 `core/src/sounds.rs`。
//! 输入有第四列时先教词再打：`按键=字|字|字*3`，表示分几次选、教几遍，多个词用 `;` 隔开。
//! 每条用例前清空记录，互不影响。

use std::io::BufRead;
use std::path::PathBuf;
use std::time::Instant;

use pime_core::engine::{Engine, EngineOptions, Key};

/// 像用户那样打一遍、选一遍。整个词已经在候选里就直接选，否则一段一段选。
fn teach(engine: &mut Engine, lesson: &str) -> Option<()> {
    let (keys, rest) = lesson.split_once('=')?;
    let (parts, times) = rest.split_once('*')?;
    let whole = parts.replace('|', "");
    let place = |engine: &Engine, text: &str| engine.all_candidates().iter().position(|c| c.text == text);
    for _ in 0..times.parse().ok()? {
        engine.clear_context();
        keys.chars().for_each(|c| drop(engine.handle(Key::Char(c))));
        if let Some(at) = place(engine, &whole) {
            engine.select_index(at);
            continue;
        }
        for part in parts.split('|') {
            let at = place(engine, part)?;
            engine.select_index(at);
        }
    }
    Some(())
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let fast = args.iter().any(|a| a == "--fast");
    let options = EngineOptions { learning: false, association: false, ..Default::default() };
    let t9 = std::env::args().any(|a| a == "--t9");
    let sources = std::env::args().any(|a| a == "--sources");
    let model = std::env::var("PIME_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/songyan")));
    let mut engine = Engine::open(&model, None, options)?;
    engine.set_t9(t9);
    if let Some(flags) = args.iter().position(|a| a == "--sounds").and_then(|i| args.get(i + 1)) {
        engine.set_sounds(flags.parse()?);
    }
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let mut cols = line.split('\t');
        let (Some(id), Some(keys), Some(context)) = (cols.next(), cols.next(), cols.next()) else { continue };
        if let Some(lessons) = cols.next().filter(|l| !l.is_empty()) {
            engine.set_learning(true);
            engine.clear_history();
            for lesson in lessons.split(';') {
                if teach(&mut engine, lesson).is_none() {
                    eprintln!("教不会 {lesson}");
                    engine.handle(Key::Escape);
                }
            }
        }
        engine.clear_context();
        engine.set_context(context);
        let mut ms = Vec::new();
        let total = keys.chars().count();
        for (i, c) in keys.chars().enumerate() {
            let start = Instant::now();
            engine.handle_queued(Key::Char(c), fast && i + 1 < total);
            ms.push(format!("{:.3}", start.elapsed().as_secs_f64() * 1000.0));
        }
        let found: Vec<&str> = engine.all_candidates().iter().take(10).map(|c| c.text.as_str()).collect();
        // `--sources` 再带一列候选来源，用来分清首选是不是纠错插进来的。
        let mut row = format!("{id}\t{}\t{}", found.join("\u{1}"), ms.join(","));
        if sources {
            let from: Vec<&str> = engine.all_candidates().iter().take(10).map(|c| c.source).collect();
            row = format!("{row}\t{}", from.join(","));
        }
        println!("{row}");
        engine.handle(Key::Escape);
        engine.handle(Key::Escape);
    }
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines().filter(|l| l.starts_with("VmHWM") || l.starts_with("RssFile") || l.starts_with("RssAnon")) {
            eprintln!("{line}");
        }
    }
    Ok(())
}
