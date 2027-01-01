//! 解码后端。引擎只通过这个接口用模型：Feather 按引擎给的拼音切分写句子，
//! 雾凇 + Songyan 直接从按键串找词（见 `songyan`）。

use anyhow::Result;

use crate::freq;
use crate::lattice::Lattice;
use crate::model::{Cancel, Model, Sentence};
use crate::segment::Unit;

/// 用户选过的一个词，给自己搜词的后端用。
#[derive(Clone, Debug)]
pub struct UserWord {
    pub syllables: Vec<String>,
    pub text: String,
    /// 随时间衰减后的使用次数。
    pub weight: f32,
}

pub trait Backend: Send {
    /// 切分器用的拼音单位表，例如 "f:san"、"p:s"。
    fn units(&self) -> &[String];

    /// 某个字能否对应这个拼音单位：全拼要求读音相同，部分拼音要求读音以它开头。
    fn char_allows(&self, ch: char, kind: char, spelling: &str) -> bool;

    /// 文本的每个字是否依次符合这些拼音单位。
    fn text_matches(&self, text: &str, units: &[(char, String)]) -> bool {
        let chars: Vec<char> = text.chars().collect();
        chars.len() == units.len() && chars.iter().zip(units).all(|(&c, (k, s))| self.char_allows(c, *k, s))
    }

    /// 不看上文时这个字按这个拼音单位有多常见，越大越常见。
    fn commonness(&self, ch: char, _kind: char, _spelling: &str) -> f32 {
        freq::log_prob(ch.encode_utf8(&mut [0; 4]))
    }

    /// 一次最多按多少个音节解码。
    fn max_slots(&self) -> usize;

    /// 为真时自己从按键串里切音节，全拼和九宫格一样走 `lattice`。
    fn decodes_keys(&self) -> bool {
        false
    }

    /// 换上新的个人词表。不自己搜词的后端用不到。
    fn set_user_words(&mut self, _words: &[UserWord]) {}

    /// 打开哪些模糊音，每一位的意思见 `sounds`。
    fn set_sounds(&mut self, _flags: u32) {}

    /// 用户把哪个键按成了哪个键、各几次：(敲的, 想敲的, 次数)。
    fn set_slips(&mut self, _slips: &[(u8, u8, u32)]) {}

    /// 是不是词表里的英文单词。
    fn is_english(&self, _word: &str) -> bool {
        false
    }

    /// 按键串上的整句和开头字词。
    fn lattice(&mut self, context: &str, keys: &str, width: usize, cancel: Cancel) -> Result<Lattice>;

    /// 不等打分模型的 `lattice`，手机上先拿它显示。给不出来时返回空，直接用 `lattice`。
    fn draft(&mut self, _context: &str, _keys: &str) -> Option<Lattice> {
        None
    }

    /// 和 `lattice` 相同，但整段最多当作按错 `budget` 处。
    fn fuzzy(&mut self, context: &str, keys: &str, width: usize, budget: u8, cancel: Cancel) -> Result<Lattice>;

    /// 给定上文，每段文字的对数概率。
    fn lm_score(&mut self, context: &str, texts: &[String]) -> Result<Vec<f32>>;

    /// 按上文联想接下来的词；`prefix` 非空时补全打了一半的英文单词。
    fn next_words(&mut self, context: &str, english: bool, prefix: &str, k: usize, max_tokens: usize) -> Result<Vec<Sentence>>;

    /// 按给定切分写整句，`force` 里有字的位置只能写这个字。自己切音节的后端用不到。
    #[allow(clippy::too_many_arguments)]
    fn compose_forced(
        &mut self,
        _context: &str,
        _units: &[Unit],
        _beam: usize,
        _k: usize,
        _rerank: bool,
        _cancel: Cancel,
        _force: Option<&[Option<char>]>,
    ) -> Result<Vec<Sentence>> {
        Ok(Vec::new())
    }

    fn compose(&mut self, context: &str, units: &[Unit], beam: usize, k: usize, rerank: bool, cancel: Cancel) -> Result<Vec<Sentence>> {
        self.compose_forced(context, units, beam, k, rerank, cancel, None)
    }

    /// 能对上前几个音节的单字和词。
    fn first_tokens(&mut self, _context: &str, _units: &[Unit], _limit: usize) -> Result<Vec<Sentence>> {
        Ok(Vec::new())
    }

    /// 切换键盘布局后丢掉逐键缓存。
    fn reset_cache(&mut self) {}
}

impl Backend for Model {
    fn units(&self) -> &[String] {
        &self.vocab.units
    }

    fn char_allows(&self, ch: char, kind: char, spelling: &str) -> bool {
        self.vocab.char_allows(ch, kind, spelling)
    }

    fn max_slots(&self) -> usize {
        self.vocab.max_slots
    }

    fn lattice(&mut self, context: &str, keys: &str, width: usize, cancel: Cancel) -> Result<Lattice> {
        Model::lattice(self, context, keys, width, cancel)
    }

    fn fuzzy(&mut self, context: &str, keys: &str, width: usize, budget: u8, cancel: Cancel) -> Result<Lattice> {
        Model::fuzzy(self, context, keys, width, budget, cancel)
    }

    fn lm_score(&mut self, context: &str, texts: &[String]) -> Result<Vec<f32>> {
        Model::lm_score(self, context, texts)
    }

    fn next_words(&mut self, context: &str, english: bool, prefix: &str, k: usize, max_tokens: usize) -> Result<Vec<Sentence>> {
        Model::next_words(self, context, english, prefix, k, max_tokens)
    }

    fn compose_forced(
        &mut self,
        context: &str,
        units: &[Unit],
        beam: usize,
        k: usize,
        rerank: bool,
        cancel: Cancel,
        force: Option<&[Option<char>]>,
    ) -> Result<Vec<Sentence>> {
        Model::compose_forced(self, context, units, beam, k, rerank, cancel, force)
    }

    fn compose(&mut self, context: &str, units: &[Unit], beam: usize, k: usize, rerank: bool, cancel: Cancel) -> Result<Vec<Sentence>> {
        Model::compose(self, context, units, beam, k, rerank, cancel)
    }

    fn first_tokens(&mut self, context: &str, units: &[Unit], limit: usize) -> Result<Vec<Sentence>> {
        Model::first_tokens(self, context, units, limit)
    }

    fn reset_cache(&mut self) {
        self.lm = Default::default();
    }
}
