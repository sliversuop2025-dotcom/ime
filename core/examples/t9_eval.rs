//! 用 bench/cases_pinyin.tsv 测九宫格的准确率和逐键延迟，以全拼整句解码作对照。
//! cargo run --release --example t9_eval

use std::path::PathBuf;
use std::time::Instant;

use pime_core::model::Model;
use pime_core::segment::Unit;
use pime_core::t9::to_digits;

/// 每个按键位置保留的路径数，与引擎一致。
const WIDTH: usize = 10;

fn main() -> anyhow::Result<()> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut model = Model::load(&root.join("models/feather/onnx"), 4)?;
    let cases = std::fs::read_to_string(root.join("bench/cases_pinyin.tsv"))?;
    let (mut n, mut full, mut top1, mut top5) = (0, 0, 0, 0);
    let mut key_ms = Vec::new();
    for line in cases.lines() {
        let mut cols = line.split('\t');
        let (Some(context), Some(pinyin), Some(gold)) = (cols.next(), cols.next(), cols.next()) else {
            continue;
        };
        let units: Vec<Unit> = pinyin.split(' ').map(|s| Unit { kind: 'f', text: s.into() }).collect();
        let keys = to_digits(&pinyin.replace(' ', ""));
        n += 1;
        let base = model.compose(context, &units, 6, 8, false, None)?;
        full += base.first().is_some_and(|s| s.text == gold) as usize;

        let mut found = Default::default();
        for end in 1..=keys.len() {
            let start = Instant::now();
            found = model.lattice(context, &keys[..end], WIDTH, None)?;
            key_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        let found: pime_core::lattice::Lattice = found;
        top1 += found.sentences.first().is_some_and(|h| h.text == gold) as usize;
        top5 += found.sentences.iter().take(5).any(|h| h.text == gold) as usize;
    }
    key_ms.sort_by(f64::total_cmp);
    let pct = |q: f64| key_ms[((key_ms.len() - 1) as f64 * q) as usize];
    println!("句数 {n}：全拼首选 {full}，九宫格首选 {top1}，九宫格前五 {top5}");
    println!("九宫格逐键 p50 {:.0} ms，p95 {:.0} ms，最慢 {:.0} ms", pct(0.5), pct(0.95), pct(1.0));
    Ok(())
}
