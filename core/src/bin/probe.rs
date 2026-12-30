use ort::session::Session;
use ort::value::Tensor;

fn main() -> anyhow::Result<()> {
    let dir = std::env::args().nth(1).unwrap();
    let tok = tokenizers::Tokenizer::from_file(format!("{dir}/tokenizer.json")).map_err(|e| anyhow::anyhow!("{e}"))?;
    let enc = tok.encode("今天天气很好", false).map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("tokens {:?}", enc.get_ids());
    let env = ort::environment::init().build().map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let mut session = Session::builder(&env).map_err(|e| anyhow::anyhow!("{e:?}"))?.with_intra_threads(4).map_err(|e| anyhow::anyhow!("{e:?}"))?.commit_from_file(format!("{dir}/laya.feather.onnx")).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let ids: Vec<i64> = std::iter::once(2).chain(enc.get_ids().iter().map(|&x| x as i64)).chain([1]).collect();
    let n = ids.len();
    let t0 = std::time::Instant::now();
    let outputs = session.run(ort::inputs![
        "is_step" => Tensor::from_array((Vec::<usize>::new(), vec![false]))?,
        "is_compose" => Tensor::from_array((Vec::<usize>::new(), vec![true]))?,
        "input_ids" => Tensor::from_array((vec![1usize, n + 6], [ids.clone(), vec![4,4,4,4,4,1]].concat()))?,
        "unit_ids" => Tensor::from_array((vec![1usize, n + 6], [vec![0i64; n], vec![276, 108, 386, 297, 23, 0]].concat()))?,
    ])?;
    let (shape, _) = outputs["cross_k_out"].try_extract_tensor::<f32>()?;
    let (s2, _) = outputs["slot_states"].try_extract_tensor::<f32>()?;
    println!("compose encoder {:?} {:?} in {:?}", shape, s2, t0.elapsed());
    Ok(())
}
