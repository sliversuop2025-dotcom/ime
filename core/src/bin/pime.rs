//! 命令行输入工具。
//!
//! 交互：直接输入拼音后回车看候选；数字选词；`d` 删除首选的个人记录；`q` 退出。
//! 批处理：`pime --keys nihao --context 你`，或 `pime --bench` 测逐键延迟。

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Instant;

use pime_core::engine::{Engine, EngineOptions, Key};

fn default_model_dir() -> PathBuf {
    if let Ok(p) = std::env::var("PIME_MODEL") {
        return PathBuf::from(p);
    }
    let exe = std::env::current_exe().ok();
    let candidates = [
        PathBuf::from("models/songyan"),
        PathBuf::from("../models/songyan"),
        PathBuf::from("models/feather/onnx"),
        PathBuf::from("../models/feather/onnx"),
        exe.and_then(|e| e.parent().map(|p| p.join("models"))).unwrap_or_default(),
        PathBuf::from("/Library/Input Methods/小智.app/Contents/Resources/models"),
    ];
    candidates.into_iter().find(|p| p.join("ice.bin").exists() || p.join("laya.feather.onnx").exists()).unwrap_or_else(|| PathBuf::from("models/feather/onnx"))
}

fn default_history() -> PathBuf {
    let home = std::env::var("HOME").or_else(|_| std::env::var("APPDATA")).unwrap_or_else(|_| ".".into());
    if cfg!(target_os = "windows") {
        PathBuf::from(home).join("PinyinIME").join("history.sqlite")
    } else {
        PathBuf::from(home).join("Library/Application Support/PinyinIME/history.sqlite")
    }
}

fn show(engine: &Engine) {
    let s = engine.snapshot();
    if !s.composing {
        return;
    }
    println!("  {}", s.preedit);
    let line: Vec<String> = s
        .candidates
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{}.{}{}", i + 1, c.text, if matches!(c.source, "user" | "habit") { "*" } else { "" }))
        .collect();
    println!("  {}  [{}/{}]", line.join("  "), s.page + 1, s.pages);
}

fn type_keys(engine: &mut Engine, keys: &str) -> Option<String> {
    let mut commit = None;
    for ch in keys.chars() {
        let r = engine.handle(Key::Char(ch));
        if let Some(c) = r.commit {
            commit = Some(c);
        }
    }
    commit
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut model = default_model_dir();
    let mut history = Some(default_history());
    let mut keys = None;
    let mut context = String::new();
    let mut bench = false;
    let mut threads = 4usize;
    let mut beam = 6usize;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--model" => {
                model = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--history" => {
                history = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--no-learn" => history = None,
            "--keys" => {
                keys = Some(args[i + 1].clone());
                i += 1;
            }
            "--context" => {
                context = args[i + 1].clone();
                i += 1;
            }
            "--bench" => bench = true,
            "--threads" => {
                threads = args[i + 1].parse().unwrap_or(4);
                i += 1;
            }
            "--beam" => {
                beam = args[i + 1].parse().unwrap_or(6);
                i += 1;
            }
            other => eprintln!("忽略参数 {other}"),
        }
        i += 1;
    }
    let t0 = Instant::now();
    // 命令行多用来试打和压测，不写输入日志。
    let options = EngineOptions { threads, beam, journal: false, ..Default::default() };
    let mut engine = Engine::open(&model, history.as_deref(), options)?;
    eprintln!("模型加载 {:.0} ms（{}）", t0.elapsed().as_secs_f64() * 1000.0, model.display());
    engine.set_context(&context);

    if let Some(k) = keys {
        let t = Instant::now();
        type_keys(&mut engine, &k);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let s = engine.snapshot();
        println!("{}  ({:.1} ms)", s.preedit, ms);
        for (i, c) in s.candidates.iter().enumerate() {
            println!("  {}. {} [{}]", i + 1, c.text, c.source);
        }
        return Ok(());
    }

    if bench {
        let cases = [
            ("", "nihao"),
            ("周末打算出去走走，", "jintiantianqihenhao"),
            ("刚开完会，", "zhegefanganwojuedehaiyaozaitaolunyixia"),
            ("", "womenmingtianyiqiquchifan"),
            ("", "womenjintianxiawusandiankaihui"),
            ("", "wmsj"),
        ];
        for (ctx, keys) in cases {
            // 上一组还停在组合状态，并且空上文不会覆盖旧上文，这里先清干净。
            engine.handle(Key::Escape);
            engine.clear_context();
            engine.set_context(ctx);
            let mut times = Vec::new();
            for _ in 0..5 {
                engine.handle(Key::Escape);
                for ch in keys.chars() {
                    let t = Instant::now();
                    engine.handle(Key::Char(ch));
                    times.push(t.elapsed().as_secs_f64() * 1000.0);
                }
            }
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let s = engine.snapshot();
            println!(
                "{keys:<40} 首选 {:<12} p50 {:.1} ms  p95 {:.1} ms  max {:.1} ms",
                s.candidates.first().map(|c| c.text.as_str()).unwrap_or(""),
                times[times.len() / 2],
                times[(times.len() as f64 * 0.95) as usize],
                times[times.len() - 1]
            );
        }
        return Ok(());
    }

    println!("输入拼音后回车查看；数字选词；d 删除首选记录；c 清空记录；q 退出。");
    let stdin = std::io::stdin();
    let mut committed = context.clone();
    loop {
        print!("> ");
        std::io::stdout().flush()?;
        let mut line = String::new();
        if stdin.lock().read_line(&mut line)? == 0 {
            break;
        }
        let line = line.trim();
        match line {
            "q" => break,
            "d" => {
                engine.handle(Key::DeleteCandidate);
                show(&engine);
            }
            "c" => {
                engine.clear_history();
                println!("已清空个人记录（当前共 {} 条）", engine.history_len());
            }
            "" => {
                let r = engine.handle(Key::Space);
                if let Some(t) = r.commit {
                    committed.push_str(&t);
                    println!("  上屏：{t}    已输入：{committed}");
                    engine.set_context(&committed);
                }
            }
            s if s.chars().all(|c| c.is_ascii_digit()) && engine.composing() => {
                for ch in s.chars() {
                    let r = engine.handle(Key::Char(ch));
                    if let Some(t) = r.commit {
                        committed.push_str(&t);
                        println!("  上屏：{t}    已输入：{committed}");
                        engine.set_context(&committed);
                    }
                }
                show(&engine);
            }
            s => {
                engine.handle(Key::Escape);
                type_keys(&mut engine, s);
                show(&engine);
            }
        }
    }
    Ok(())
}
