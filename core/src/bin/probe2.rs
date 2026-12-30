use pime_core::model::Model;
use pime_core::segment::Unit;
fn main() -> anyhow::Result<()> {
    let mut m = Model::load(std::path::Path::new("../models/feather/onnx"), 4)?;
    let units: Vec<Unit> = ["jin","tian","tian","qi","hen","hao","wo","men","qu","gong","yuan","san","bu"].iter().map(|s| Unit{kind:'f', text:s.to_string()}).collect();
    for rerank in [false, true] {
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let out = m.compose("今天天气很好，我们", &units, 8, 8, rerank, None)?;
            println!("rerank={rerank} {:.1} ms -> {}", t.elapsed().as_secs_f64()*1000.0, out.iter().take(3).map(|s| s.text.clone()).collect::<Vec<_>>().join(" | "));
        }
    }
    let t = std::time::Instant::now();
    let ft = m.first_tokens("今天天气很好，我们", &units, 10)?;
    println!("first_tokens {:.1} ms -> {}", t.elapsed().as_secs_f64()*1000.0, ft.iter().map(|s| s.text.clone()).collect::<Vec<_>>().join(" "));
    Ok(())
}
