//! 用引擎跑测试集。读 `id<TAB>按键<TAB>上文`，写 `id<TAB>候选(\x01 分隔)<TAB>每键毫秒`。
//! `PIME_MODEL` 选模型目录，`--t9` 按九宫格输入。结果用 `score.py` 打分。

use std::io::BufRead;
use std::path::PathBuf;
use std::time::Instant;

use pime_core::engine::{Engine, EngineOptions, Key};

fn main() -> anyhow::Result<()> {
    let options = EngineOptions { learning: false, ..Default::default() };
    let t9 = std::env::args().any(|a| a == "--t9");
    let sources = std::env::args().any(|a| a == "--sources");
    let model = std::env::var("PIME_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/songyan")));
    let mut engine = Engine::open(&model, None, options)?;
    engine.set_t9(t9);
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let mut cols = line.split('\t');
        let (Some(id), Some(keys), Some(context)) = (cols.next(), cols.next(), cols.next()) else { continue };
        engine.clear_context();
        engine.set_context(context);
        let mut ms = Vec::new();
        for c in keys.chars() {
            let start = Instant::now();
            engine.handle(Key::Char(c));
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
