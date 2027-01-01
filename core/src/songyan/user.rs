//! 个人词表：用户选过的词按音节排成字典树，放在内存里，和雾凇词表一起参加搜索。

use std::collections::BTreeMap;

use super::dict::{Dict, Node};
use crate::backend::UserWord;

/// 节点和词条编号的最高位：1 表示来自个人词表。
const USER: u32 = 1 << 31;
/// 词频对数在解码打分里的权重。个人词的加分折算成词频，跟着词频走完剪枝和打分。
pub const LAM: f32 = 0.2;
/// 词表里没有的词按这个词频对数算。
const UNKNOWN: f32 = -14.0;
/// 个人词的加分：`BASE + GROWTH * ln(1 + 权重)`，不超过 `CAP`。
/// 模型没见过的名字分很低，加得少了出不来；上限保证它压不过明确的上下文。
const BASE: f32 = 8.0;
const GROWTH: f32 = 3.0;
const CAP: f32 = 14.0;
/// 雾凇词表里本来就有的词只加这个比例：模型认得它们，加多了会挤掉同音的常用词。
const KNOWN: f32 = 0.25;

#[derive(Default)]
struct Branch {
    children: BTreeMap<u16, Branch>,
    entries: Vec<(String, f32)>,
}

struct UserNode {
    syllable: u16,
    first_child: u32,
    children: u16,
    first_entry: u32,
    entries: u16,
    best: f32,
}

#[derive(Default)]
pub struct UserLexicon {
    nodes: Vec<UserNode>,
    entries: Vec<(String, f32)>,
}

fn bonus(weight: f32) -> f32 {
    (BASE + GROWTH * weight.max(0.0).ln_1p()).min(CAP)
}

impl UserLexicon {
    pub fn build(dict: &Dict, words: &[UserWord]) -> Self {
        let mut root = Branch::default();
        for word in words {
            let Some(ids) = word.syllables.iter().map(|s| dict.exact(s)).collect::<Option<Vec<u16>>>() else { continue };
            if ids.is_empty() {
                continue;
            }
            let value = match dict.word(&ids, &word.text) {
                Some(known) => known + KNOWN * bonus(word.weight) / LAM,
                None => UNKNOWN + bonus(word.weight) / LAM,
            };
            let branch = ids.iter().fold(&mut root, |at, &id| at.children.entry(id).or_default());
            branch.entries.push((word.text.clone(), value));
        }
        let mut out = Self::default();
        if root.children.is_empty() {
            return out;
        }
        // 按层铺开，同一个节点的子节点挨在一起。
        let mut queue = vec![(0u16, root)];
        let mut at = 0;
        while at < queue.len() {
            let (syllable, branch) = std::mem::take(&mut queue[at]);
            let mut entries = branch.entries;
            entries.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            out.nodes.push(UserNode {
                syllable,
                first_child: queue.len() as u32,
                children: branch.children.len() as u16,
                first_entry: out.entries.len() as u32,
                entries: entries.len() as u16,
                best: entries.first().map_or(f32::NEG_INFINITY, |e| e.1),
            });
            out.entries.extend(entries);
            queue.extend(branch.children);
            at += 1;
        }
        // 子节点都排在父节点后面，倒着走一遍就得到子树里的最高分。
        for i in (0..out.nodes.len()).rev() {
            let node = &out.nodes[i];
            let range = node.first_child as usize..node.first_child as usize + usize::from(node.children);
            let below = out.nodes[range].iter().map(|n| n.best).fold(f32::NEG_INFINITY, f32::max);
            out.nodes[i].best = out.nodes[i].best.max(below);
        }
        out
    }
}

/// 雾凇词表和个人词表合起来看。
#[derive(Clone, Copy)]
pub struct Lexicon<'a> {
    pub dict: &'a Dict,
    pub user: Option<&'a UserLexicon>,
}

impl<'a> Lexicon<'a> {
    /// 每个词表各自的根节点。
    pub fn roots(&self) -> impl Iterator<Item = u32> + use<> {
        let user = self.user.is_some_and(|u| !u.nodes.is_empty());
        std::iter::once(0).chain(user.then_some(USER))
    }

    pub fn node(&self, i: u32) -> Node {
        match self.user {
            Some(user) if i & USER != 0 => {
                let n = &user.nodes[(i & !USER) as usize];
                Node {
                    syllable: n.syllable,
                    entries: n.entries,
                    first_child: n.first_child | USER,
                    children: n.children,
                    first_entry: n.first_entry | USER,
                    best: n.best,
                }
            }
            _ => self.dict.node(i),
        }
    }

    pub fn entry(&self, i: u32) -> (&'a str, f32) {
        match self.user {
            Some(user) if i & USER != 0 => {
                let (text, value) = &user.entries[(i & !USER) as usize];
                (text, *value)
            }
            _ => self.dict.entry(i),
        }
    }

    pub fn children(&self, node: &Node, lo: u16, hi: u16, mut found: impl FnMut(u32, u16)) {
        let Some(user) = self.user.filter(|_| node.first_child & USER != 0) else {
            return self.dict.children(node, lo, hi, found);
        };
        let first = (node.first_child & !USER) as usize;
        let list = &user.nodes[first..first + usize::from(node.children)];
        let from = list.partition_point(|n| n.syllable < lo);
        for (i, n) in list.iter().enumerate().skip(from).take_while(|(_, n)| n.syllable < hi) {
            found((first + i) as u32 | USER, n.syllable);
        }
    }

    pub fn syllable(&self, id: u16) -> &'a str {
        self.dict.syllable(id)
    }
}
