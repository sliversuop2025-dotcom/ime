//! 模型目录里的读音表、分词器和 token 文本。读音表只说明某个音节可以写成哪些字，不是词库。

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde_json::Value;
use tokenizers::Tokenizer;

pub const BOS: i64 = 2;
pub const EOS: i64 = 1;
pub const MASK: i64 = 4;

pub struct Vocab {
    pub tok: Tokenizer,
    pub ctok: Tokenizer,
    /// 下标即 unit id，例如 "f:san"、"p:s"。
    pub units: Vec<String>,
    unit_index: HashMap<String, u32>,
    /// 简体字下标 -> 读音。
    char_index: HashMap<char, u32>,
    char_readings: Vec<Vec<String>>,
    /// 每个 token 的文字（候选分词器解码，去掉空格）。
    pub token_text: Vec<String>,
    /// 每个 token 的简体字序列；含非简体字的 token 为空。
    pub token_chars: Vec<Vec<u32>>,
    pub context_prefix: String,
    pub max_slots: usize,
    pub vocab_size: usize,
    /// 联想下一词用的 token 表。模型目录里没有 next_rows.json 时为空，不做联想和英文补全。
    pub next: Option<NextRows>,
}

/// 联想时每种语言允许写的 token 和它们的文字。
pub struct NextRows {
    pub end: usize,
    pub max_word_tokens: usize,
    /// 中文词的 token，含结束符。
    pub zh: Vec<usize>,
    /// 英文词开头的 token（带前导空格）。
    pub en_start: Vec<usize>,
    /// 英文词后续的 token。
    pub en_cont: Vec<usize>,
    pub text_zh: Vec<String>,
    pub text_en: Vec<String>,
}

impl NextRows {
    fn load(dir: &Path) -> Result<Option<Self>> {
        let path = dir.join("next_rows.json");
        if !path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(path).context("next_rows.json")?;
        let v: Value = serde_json::from_str(&raw)?;
        let ids = |key: &str| -> Result<Vec<usize>> {
            Ok(v[key]
                .as_array()
                .ok_or_else(|| anyhow!("next_rows.json: {key} missing"))?
                .iter()
                .filter_map(|x| x.as_u64().map(|x| x as usize))
                .collect())
        };
        let texts = |key: &str| -> Result<Vec<String>> {
            Ok(v[key]
                .as_array()
                .ok_or_else(|| anyhow!("next_rows.json: {key} missing"))?
                .iter()
                .map(|x| x.as_str().unwrap_or_default().to_string())
                .collect())
        };
        Ok(Some(Self {
            end: v["end"].as_u64().unwrap_or(EOS as u64) as usize,
            max_word_tokens: v["max_word_tokens"].as_u64().unwrap_or(6) as usize,
            zh: ids("zh")?,
            en_start: ids("en_start")?,
            en_cont: ids("en_cont")?,
            text_zh: texts("text_zh")?,
            text_en: texts("text_en")?,
        }))
    }
}

impl Vocab {
    pub fn load(dir: &Path) -> Result<Self> {
        let tok = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| anyhow!("tokenizer.json: {e}"))?;
        let ctok = Tokenizer::from_file(dir.join("tokenizer.candidates.json"))
            .map_err(|e| anyhow!("tokenizer.candidates.json: {e}"))?;
        let raw = std::fs::read_to_string(dir.join("unified_vocab.json")).context("unified_vocab.json")?;
        let v: Value = serde_json::from_str(&raw)?;
        let units: Vec<String> = v["units"]
            .as_array()
            .ok_or_else(|| anyhow!("units missing"))?
            .iter()
            .map(|u| u.as_str().unwrap_or_default().to_string())
            .collect();
        let unit_index = units.iter().enumerate().map(|(i, u)| (u.clone(), i as u32)).collect();
        let old_chars = v["ml"]["old_chars"].as_u64().unwrap_or(6163) as usize;
        let chars: Vec<String> = v["chars"]
            .as_array()
            .ok_or_else(|| anyhow!("chars missing"))?
            .iter()
            .map(|c| c.as_str().unwrap_or_default().to_string())
            .collect();
        let mut char_index = HashMap::new();
        let mut char_readings = vec![Vec::new(); old_chars.min(chars.len())];
        for (i, c) in chars.iter().enumerate().take(old_chars) {
            if let Some(ch) = c.chars().next() {
                char_index.insert(ch, i as u32);
            }
        }
        if let Some(map) = v["readings"].as_object() {
            for (c, syls) in map {
                if let Some(ch) = c.chars().next() {
                    if let Some(&idx) = char_index.get(&ch) {
                        let list = syls.as_array().map(|a| {
                            a.iter().filter_map(|s| s.as_str().map(|s| s.to_string())).collect::<Vec<_>>()
                        });
                        char_readings[idx as usize] = list.unwrap_or_default();
                    }
                }
            }
        }
        let vocab_size = ctok.get_vocab_size(true);
        let mut token_text = Vec::with_capacity(vocab_size);
        let mut token_chars = Vec::with_capacity(vocab_size);
        for id in 0..vocab_size {
            let text = ctok.decode(&[id as u32], false).unwrap_or_default().replace(' ', "");
            let mut seq = Vec::new();
            let mut ok = !text.is_empty() && id as i64 != EOS;
            for ch in text.chars() {
                match char_index.get(&ch) {
                    Some(&idx) if ok => seq.push(idx),
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            token_text.push(text);
            token_chars.push(if ok { seq } else { Vec::new() });
        }
        Ok(Self {
            tok,
            ctok,
            units,
            unit_index,
            char_index,
            char_readings,
            token_text,
            token_chars,
            context_prefix: v["context_prefix"].as_str().unwrap_or("已输入的上文: ").to_string(),
            max_slots: v["max_slots"].as_u64().unwrap_or(24) as usize,
            vocab_size,
            next: NextRows::load(dir)?,
        })
    }

    pub fn unit_id(&self, kind: char, spelling: &str) -> Option<u32> {
        self.unit_index.get(&format!("{kind}:{spelling}")).copied()
    }

    pub fn encode(&self, text: &str) -> Vec<i64> {
        self.tok
            .encode(text, false)
            .map(|e| e.get_ids().iter().map(|&i| i as i64).collect())
            .unwrap_or_default()
    }

    pub fn encode_candidate(&self, text: &str) -> Vec<i64> {
        self.ctok
            .encode(text, false)
            .map(|e| e.get_ids().iter().map(|&i| i as i64).collect())
            .unwrap_or_default()
    }

    /// 某个字能否对应这个拼音单位：全拼要求读音相同，部分拼音要求读音以它开头。
    pub fn char_index_of(&self, ch: char) -> Option<&u32> {
        self.char_index.get(&ch)
    }

    pub fn char_allows(&self, ch: char, kind: char, spelling: &str) -> bool {
        let Some(&idx) = self.char_index.get(&ch) else { return false };
        let readings = &self.char_readings[idx as usize];
        match kind {
            'f' => readings.iter().any(|r| r == spelling),
            _ => readings.iter().any(|r| r.starts_with(spelling)),
        }
    }

    /// 简体字的全部读音。
    pub fn readings(&self, idx: u32) -> &[String] {
        &self.char_readings[idx as usize]
    }

    pub fn char_count(&self) -> usize {
        self.char_readings.len()
    }

    pub fn char_allows_idx(&self, idx: u32, kind: char, spelling: &str) -> bool {
        let readings = &self.char_readings[idx as usize];
        match kind {
            'f' => readings.iter().any(|r| r == spelling),
            _ => readings.iter().any(|r| r.starts_with(spelling)),
        }
    }

    /// 文本的每个字是否依次符合这些拼音单位。
    pub fn text_matches(&self, text: &str, units: &[(char, String)]) -> bool {
        let chars: Vec<char> = text.chars().collect();
        chars.len() == units.len()
            && chars.iter().zip(units).all(|(&c, (k, s))| self.char_allows(c, *k, s))
    }
}
