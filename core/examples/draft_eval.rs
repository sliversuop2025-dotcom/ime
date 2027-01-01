//! 量“先出草稿、再出定稿”：两步各花多久，草稿和定稿差多少。按真实按键过程逐键打。
//! cargo run --release --example draft_eval -- <模型目录> <用例.tsv> [--t9] [--gap 毫秒]
//! 用例格式和 `bench/songyan_eval/data` 一致：`id<TAB>按键<TAB>上文`。
//! `--gap` 是两次按键的间隔。手机上要带，连续跑时 CPU 一直高频，比真实打字快得多。

use std::path::Path;
use std::time::{Duration, Instant};

use pime_core::engine::{Engine, EngineOptions, Key};

fn show(name: &str, list: &mut [f64]) {
    list.sort_by(f64::total_cmp);
    let at = |p: usize| list.get((list.len() * p / 100).min(list.len().saturating_sub(1))).copied().unwrap_or(0.0);
    println!("{name}\tn={}\tp50={:.1}\tp90={:.1}\tp95={:.1}\tmax={:.1} ms", list.len(), at(50), at(90), at(95), at(100));
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let gap = args.iter().position(|a| a == "--gap").and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(0);
    let options = EngineOptions { learning: false, association: false, ..Default::default() };
    let mut engine = Engine::open(Path::new(&args[0]), None, options)?;
    engine.set_t9(args.iter().any(|a| a == "--t9"));
    let (mut first, mut whole) = (Vec::new(), Vec::new());
    let (mut keys, mut drafts, mut same, mut same3, mut kept) = (0, 0, 0, 0, 0);
    let (mut last, mut last_same) = (0, 0);
    let top = |engine: &Engine, n: usize| engine.all_candidates().iter().take(n).map(|c| c.text.clone()).collect::<Vec<_>>();
    for line in std::fs::read_to_string(&args[1])?.lines() {
        let mut cols = line.split('\t');
        let (Some(_), Some(typed), Some(context)) = (cols.next(), cols.next(), cols.next()) else { continue };
        engine.handle(Key::Escape);
        engine.clear_context();
        engine.set_context(context);
        for (i, c) in typed.chars().enumerate() {
            std::thread::sleep(Duration::from_millis(gap));
            let start = Instant::now();
            engine.handle_draft(Key::Char(c), false);
            first.push(start.elapsed().as_secs_f64() * 1e3);
            keys += 1;
            let draft = engine.drafted().then(|| top(&engine, 3));
            engine.settle_draft();
            whole.push(start.elapsed().as_secs_f64() * 1e3);
            let Some(draft) = draft else { continue };
            let settled = top(&engine, 3);
            drafts += 1;
            let hit = draft.first() == settled.first();
            same += usize::from(hit);
            same3 += usize::from(draft == settled);
            kept += usize::from(draft.first().is_some_and(|d| settled.contains(d)));
            if i + 1 == typed.chars().count() {
                last += 1;
                last_same += usize::from(hit);
            }
        }
    }
    show("草稿", &mut first);
    show("定稿", &mut whole);
    let rate = |n: usize, all: usize| 100.0 * n as f64 / all.max(1) as f64;
    println!(
        "有草稿 {:.1}%\t首选不变 {:.1}%（最后一键 {:.1}%）\t前三不变 {:.1}%\t草稿首选还在前三 {:.1}%",
        rate(drafts, keys), rate(same, drafts), rate(last_same, last), rate(same3, drafts), rate(kept, drafts)
    );
    Ok(())
}
