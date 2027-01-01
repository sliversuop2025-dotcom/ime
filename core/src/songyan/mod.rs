//! 雾凇词表 + Songyan 打分模型 + 语法模型的解码后端。
//!
//! 模型目录里放 `ice.bin`（`tools/build_dict.py` 生成）、`songyan_lm_18m_q4.sylm`，
//! 可选 `songyan_gram_2m.sygr` 和 `en.txt`（英文补全用的单词表）。
//! Songyan 运行时和权重、雾凇词库都是 GPL-3.0。

mod decoder;
mod dict;
mod ffi;
mod user;

use std::path::Path;

use anyhow::Result;

use crate::backend::{Backend, UserWord};
use crate::fuzzy::KeyCosts;
use crate::lattice::Lattice;
use crate::model::{Cancel, Sentence};
use decoder::{Decoder, context_of};
use dict::Dict;
use ffi::Scorer;
use user::UserLexicon;

const DICT_FILE: &str = "ice.bin";
const LM_FILE: &str = "songyan_lm_18m_q4.sylm";
const GRAMMAR_FILE: &str = "songyan_gram_2m.sygr";
const ENGLISH_FILE: &str = "en.txt";
/// 联想下一个英文词时的候选：打分模型自己的联想不会在英文单词后面接英文。
const COMMON_ENGLISH: &str = "the to and a of in is for on that with it you be are this not have from or as at by an \
    will can your we my was but if so all do out up about what one more just get like time new has when me no some \
    how they our there now use work app data file code system version support service update test model may would";
/// 英文补全交给模型打分的单词数。
const ENGLISH_SCORED: usize = 128;

pub struct Songyan {
    dict: Dict,
    scorer: Scorer,
    decoder: Decoder,
    user: UserLexicon,
    units: Vec<String>,
    /// (小写, 原样)，按小写排序。
    english: Vec<(String, String)>,
}

impl Songyan {
    /// 这个目录里是不是雾凇 + Songyan 的资源。
    pub fn found_in(dir: &Path) -> bool {
        dir.join(DICT_FILE).exists()
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let dict = Dict::open(&dir.join(DICT_FILE))?;
        let grammar = dir.join(GRAMMAR_FILE);
        let scorer = Scorer::open(&dir.join(LM_FILE), grammar.exists().then_some(grammar.as_path()))?;
        let units = dict.units();
        let mut english: Vec<(String, String)> = std::fs::read_to_string(dir.join(ENGLISH_FILE))
            .unwrap_or_default()
            .lines()
            .filter(|w| !w.is_empty())
            .map(|w| (w.to_ascii_lowercase(), w.to_string()))
            .collect();
        english.sort();
        Ok(Self { dict, scorer, decoder: Decoder::default(), user: UserLexicon::default(), units, english })
    }

    fn complete_english(&mut self, context: &str, prefix: &str, k: usize) -> Result<Vec<Sentence>> {
        let prefix = prefix.to_ascii_lowercase();
        let start = self.english.partition_point(|(w, _)| *w < prefix);
        let mut found: Vec<&str> =
            self.english[start..].iter().take_while(|(w, _)| w.starts_with(&prefix)).map(|(_, w)| w.as_str()).collect();
        // 前缀很短时命中太多，先留短的。
        found.sort_by_key(|w| w.len());
        found.truncate(ENGLISH_SCORED);
        rank_english(&mut self.scorer, context, found, k)
    }
}

/// 把这些单词按接在上文后面的分数排序。
fn rank_english(scorer: &mut Scorer, context: &str, found: Vec<&str>, k: usize) -> Result<Vec<Sentence>> {
    let lead = if context.chars().next_back().is_some_and(|c| c.is_ascii_alphabetic()) { " " } else { "" };
    let texts: Vec<String> = found.iter().map(|w| format!("{lead}{w}")).collect();
    scorer.set_context(context_of(context))?;
    let scores = scorer.score(&texts.iter().map(String::as_str).collect::<Vec<_>>())?;
    let mut out: Vec<Sentence> =
        found.into_iter().zip(scores).map(|(w, score)| Sentence { text: w.to_string(), score }).collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out.truncate(k);
    Ok(out)
}

impl Backend for Songyan {
    fn units(&self) -> &[String] {
        &self.units
    }

    fn char_allows(&self, ch: char, kind: char, spelling: &str) -> bool {
        self.dict.char_allows(ch, kind, spelling)
    }

    fn commonness(&self, ch: char, kind: char, spelling: &str) -> f32 {
        self.dict.frequency(ch, kind, spelling).unwrap_or(f32::NEG_INFINITY)
    }

    fn max_slots(&self) -> usize {
        32
    }

    fn decodes_keys(&self) -> bool {
        true
    }

    fn set_user_words(&mut self, words: &[UserWord]) {
        self.user = UserLexicon::build(&self.dict, words);
        self.decoder.reset();
    }

    fn set_sounds(&mut self, flags: u32) {
        self.decoder.set_sounds(&self.dict, flags);
    }

    fn set_slips(&mut self, slips: &[(u8, u8, u32)]) {
        self.decoder.set_costs(KeyCosts::new(slips));
    }

    fn is_english(&self, word: &str) -> bool {
        self.english.binary_search_by(|(w, _)| w.as_str().cmp(word)).is_ok()
    }

    fn lattice(&mut self, context: &str, keys: &str, _width: usize, _cancel: Cancel) -> Result<Lattice> {
        let t9 = keys.bytes().any(|b| b.is_ascii_digit());
        self.decoder.decode(&self.dict, &self.user, &mut self.scorer, context, &keys.to_ascii_lowercase(), t9)
    }

    fn draft(&mut self, context: &str, keys: &str) -> Option<Lattice> {
        let t9 = keys.bytes().any(|b| b.is_ascii_digit());
        let keys = keys.to_ascii_lowercase();
        self.decoder.draft(&self.dict, &self.user, &mut self.scorer, context, &keys, t9).ok().flatten()
    }

    fn fuzzy(&mut self, context: &str, keys: &str, _width: usize, budget: u8, _cancel: Cancel) -> Result<Lattice> {
        self.decoder.fuzzy(&self.dict, &mut self.scorer, context, keys, budget)
    }

    fn lm_score(&mut self, context: &str, texts: &[String]) -> Result<Vec<f32>> {
        self.scorer.set_context(context_of(context))?;
        self.scorer.score(&texts.iter().map(String::as_str).collect::<Vec<_>>())
    }

    fn next_words(&mut self, context: &str, english: bool, prefix: &str, k: usize, _max_tokens: usize) -> Result<Vec<Sentence>> {
        if k == 0 {
            return Ok(Vec::new());
        }
        let context = if english { context.trim_end() } else { context };
        if !prefix.is_empty() {
            return if english { self.complete_english(context, prefix, k) } else { Ok(Vec::new()) };
        }
        if english {
            return rank_english(&mut self.scorer, context, COMMON_ENGLISH.split_whitespace().collect(), k);
        }
        self.scorer.set_context(context_of(context))?;
        let out = self
            .scorer
            .predict(k * 2)
            .into_iter()
            .map(|(text, score)| Sentence { text: text.trim().to_string(), score })
            .filter(|s| !s.text.is_empty() && s.text.chars().all(|c| !c.is_ascii_punctuation()))
            .filter(|s| !s.text.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
            .take(k)
            .collect();
        Ok(out)
    }

    fn reset_cache(&mut self) {
        self.decoder.reset();
    }
}
