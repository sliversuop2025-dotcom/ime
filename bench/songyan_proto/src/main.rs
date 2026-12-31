//! Offline runner. Reads `id <TAB> keys <TAB> context` lines, types each case key by key and
//! prints `id <TAB> candidates (\x01 separated) <TAB> ms per key <TAB> scorer ms per key <TAB>
//! grammar ms per key`.

mod decoder;
mod dict;
mod songyan;

use std::io::{BufRead, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use decoder::{Decoder, Params};
use dict::Dict;
use songyan::Songyan;

fn joined(values: &[f64]) -> String {
    values.iter().map(|v| format!("{v:.3}")).collect::<Vec<_>>().join(",")
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (mut dict, mut lm, mut gram) = (None, None, None);
    let mut params = Params::default();
    let mut t9 = false;
    while let Some(flag) = args.next() {
        if flag == "--t9" {
            t9 = true;
            continue;
        }
        let value = args.next().context("missing value")?;
        match flag.as_str() {
            "--dict" => dict = Some(PathBuf::from(value)),
            "--lm" => lm = Some(PathBuf::from(value)),
            "--gram" => gram = Some(PathBuf::from(value)),
            "--width" => params.width = value.parse()?,
            "--words" => params.words = value.parse()?,
            "--quota" => params.quota = value.parse()?,
            "--total" => params.total = value.parse()?,
            "--lam" => params.lam = value.parse()?,
            "--gamma" => params.gamma = value.parse()?,
            "--nu" => params.nu = value.parse()?,
            "--word" => params.word = value.parse()?,
            "--abbr" => params.abbreviation = value.parse()?,
            "--unfinished" => params.unfinished = value.parse()?,
            other => bail!("unknown flag {other}"),
        }
    }
    let dict = Dict::open(&dict.context("--dict")?)?;
    let songyan = Songyan::open(&lm.context("--lm")?, gram.as_deref())?;
    let mut decoder = Decoder::new(dict, songyan, params, t9);

    let out = std::io::stdout();
    let mut out = out.lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let mut cols = line.split('\t');
        let (Some(id), Some(keys), Some(context)) = (cols.next(), cols.next(), cols.next()) else { continue };
        decoder.reset(context)?;
        let (mut total, mut model, mut grammar) = (Vec::new(), Vec::new(), Vec::new());
        for c in keys.chars() {
            decoder.key(c)?;
            total.push(decoder.timing.total);
            model.push(decoder.timing.model);
            grammar.push(decoder.timing.grammar);
        }
        writeln!(
            out,
            "{id}\t{}\t{}\t{}\t{}",
            decoder.candidates().join("\u{1}"),
            joined(&total),
            joined(&model),
            joined(&grammar)
        )?;
    }
    // Peak resident memory, where the kernel reports it.
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines().filter(|l| l.starts_with("VmHWM") || l.starts_with("RssFile") || l.starts_with("RssAnon")) {
            eprintln!("{line}");
        }
    }
    Ok(())
}
