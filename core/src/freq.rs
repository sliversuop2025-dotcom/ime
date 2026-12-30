//! 常用度：结巴分词词典里的词频（MIT，见 `data/LICENSE.jieba`），裁剪到 4 字以内。
//! 只用来给模型生成的候选排序，不从这里产生候选。

use std::collections::HashMap;
use std::sync::OnceLock;

const DATA: &str = include_str!("../data/freq.tsv");
const MAX_WORD: usize = 4;

struct Table {
    words: HashMap<&'static str, f32>,
    /// 词典里没有的单字按这个值算。
    floor: f32,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let rows: Vec<(&str, f64)> = DATA
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .filter_map(|(word, freq)| freq.parse().ok().map(|f| (word, f)))
            .collect();
        let total: f64 = rows.iter().map(|(_, f)| f).sum::<f64>().max(1.0);
        let words = rows.iter().map(|&(w, f)| (w, (f / total).ln() as f32)).collect();
        Table { words, floor: (0.5 / total).ln() as f32 }
    })
}

/// 把文本切成常用词能得到的最高对数概率。词典里没有的组合按拆开后的字词算。
pub fn log_prob(text: &str) -> f32 {
    let table = table();
    let bounds: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
    let mut best = vec![f32::NEG_INFINITY; bounds.len()];
    best[0] = 0.0;
    for end in 1..bounds.len() {
        for start in end.saturating_sub(MAX_WORD)..end {
            let known = table.words.get(&text[bounds[start]..bounds[end]]).copied();
            let Some(p) = known.or((end - start == 1).then_some(table.floor)) else { continue };
            best[end] = best[end].max(best[start] + p);
        }
    }
    best[bounds.len() - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_words_rank_higher() {
        assert!(log_prob("和") > log_prob("核"));
        assert!(log_prob("这个") > log_prob("这哥"));
        assert!(log_prob("我们") > log_prob("我门"));
        // 词典里没有的常见组合按单字算，仍然高过生僻词。
        assert!(log_prob("他是") > log_prob("塌实"));
    }
}
