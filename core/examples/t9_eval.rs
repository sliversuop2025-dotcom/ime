//! 用 bench/cases_pinyin.tsv 测准确率，并按真实按键过程测逐键延迟和耗时分布。
//! cargo run --release --example t9_eval -- [模型目录] [用例文件] [线程数]
//! 环境变量：PIME_BEAM、PIME_WIDTH 改束宽；PIME_CASES 只跑前几句。

use std::path::PathBuf;
use std::time::Instant;

use pime_core::engine::{Engine, EngineOptions, Key};
use pime_core::prof;
use pime_core::t9::to_digits;

struct Case {
    context: String,
    pinyin: String,
    gold: String,
}

fn number(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn percentile(sorted: &[f64], p: usize) -> f64 {
    sorted.get((sorted.len() * p / 100).min(sorted.len().saturating_sub(1))).copied().unwrap_or(0.0)
}

/// 每个音节只打第一个字母。
fn initials(pinyin: &str) -> String {
    pinyin.split_whitespace().filter_map(|s| s.chars().next()).collect()
}

fn run(engine: &mut Engine, cases: &[Case], nine: bool, short: bool) {
    engine.set_t9(nine);
    let name = if nine { "九宫格" } else if short { "首字母" } else { "26 键" };
    let (mut top1, mut top3, mut top5) = (0, 0, 0);
    let (mut key_ms, mut commit_ms) = (Vec::new(), Vec::new());
    prof::take();
    let mut commit_stages = [(0.0, 0u64); 3];
    let mut key_stages = [(0.0, 0u64); 3];
    let add = |into: &mut [(f64, u64); 3]| {
        for (sum, part) in into.iter_mut().zip(prof::take()) {
            sum.0 += part.0;
            sum.1 += part.1;
        }
    };
    for case in cases {
        engine.clear_context();
        engine.set_context(&case.context);
        let letters = case.pinyin.replace(' ', "");
        let keys = if nine {
            to_digits(&letters)
        } else if short {
            initials(&case.pinyin)
        } else {
            letters
        };
        for c in keys.chars() {
            let start = Instant::now();
            engine.handle(Key::Char(c));
            key_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        add(&mut key_stages);
        let found = engine.all_candidates();
        top1 += found.first().is_some_and(|c| c.text == case.gold) as usize;
        top3 += found.iter().take(3).any(|c| c.text == case.gold) as usize;
        top5 += found.iter().take(5).any(|c| c.text == case.gold) as usize;
        let start = Instant::now();
        engine.handle(Key::Space);
        commit_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        add(&mut commit_stages);
        engine.handle(Key::Escape);
        engine.handle(Key::Escape);
        prof::take();
    }
    let n = cases.len();
    println!("{name}：首选 {top1}/{n}，前三 {top3}/{n}，前五 {top5}/{n}");
    for (label, ms, stages) in [("按键", key_ms, key_stages), ("空格上屏", commit_ms, commit_stages)] {
        report(label, ms, stages);
    }
}

fn report(label: &str, mut ms: Vec<f64>, stages: [(f64, u64); 3]) {
    ms.sort_by(f64::total_cmp);
    let count = ms.len().max(1) as f64;
    println!(
        "  {label}：{} 次，平均 {:.1} ms，p50 {:.1}，p95 {:.1}，最大 {:.1}",
        ms.len(),
        ms.iter().sum::<f64>() / count,
        percentile(&ms, 50),
        percentile(&ms, 95),
        ms.last().copied().unwrap_or(0.0)
    );
    let parts: Vec<String> = prof::STAGES
        .iter()
        .zip(stages)
        .map(|(name, (total, calls))| format!("{name} {:.1} ms / {:.1} 次", total / count, calls as f64 / count))
        .collect();
    println!("    平均每次：{}", parts.join("，"));
}

fn main() -> anyhow::Result<()> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut args = std::env::args().skip(1);
    let model = args.next().map_or_else(|| root.join("models/feather/onnx"), PathBuf::from);
    let file = args.next().map_or_else(|| root.join("bench/cases_pinyin.tsv"), PathBuf::from);
    let threads = args.next().and_then(|v| v.parse().ok()).unwrap_or(4);
    let mut cases: Vec<Case> = std::fs::read_to_string(file)?
        .lines()
        .filter_map(|line| {
            let mut cols = line.split('\t');
            let (context, pinyin, gold) = (cols.next()?, cols.next()?, cols.next()?);
            Some(Case { context: context.into(), pinyin: pinyin.into(), gold: gold.into() })
        })
        .collect();
    cases.truncate(number("PIME_CASES", cases.len()));

    let defaults = EngineOptions::default();
    let options = EngineOptions {
        threads,
        beam: number("PIME_BEAM", defaults.beam),
        width: number("PIME_WIDTH", defaults.width),
        learning: false,
        journal: false,
        ..defaults
    };
    println!("线程 {}，beam {}，width {}，{} 句", options.threads, options.beam, options.width, cases.len());
    let mut engine = Engine::open(&model, None, options)?;
    run(&mut engine, &cases, false, false);
    run(&mut engine, &cases, true, false);
    run(&mut engine, &cases, false, true);
    Ok(())
}
