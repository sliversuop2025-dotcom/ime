//! 按用户的习惯调整候选顺序，并把一次输入到选择的过程记进输入日志。
//!
//! “特意选”指选了非首选、分几次拼出来、或者删掉后改选。两字及以上特意选一次，
//! 下次同一串键直接排第一；单字只在没有上文或前两个字相同时才提前。

use serde_json::{Value, json};

use super::typing::{Committed, is_typo};
use super::{Candidate, Engine, has_context};
use crate::history::parse_units;
use crate::segment::Unit;
use crate::t9::{Pattern, initial_len, to_digits};

/// 日志和放弃记录里每次最多带几个候选。
const SHOWN: usize = 10;
/// 日志里最多带几个字的上文。
const CONTEXT_CHARS: usize = 16;
/// 连续这么多位数字就打码。
const MASKED_DIGITS: usize = 4;

/// 一次选词。
#[derive(Clone)]
pub(super) struct Pick {
    /// 这次选词用掉的按键。
    pub keys: String,
    pub text: String,
    /// 正确拼音；原文和英文为空。
    pub pinyin: String,
    /// 在全部候选里排第几，从 0 开始。
    pub rank: usize,
    pub source: &'static str,
    pub candidates: Vec<String>,
    /// 用户自己选的；标点或收尾带出来的为假。
    pub manual: bool,
}

/// 记进个人词频的一条，撤销时用。
#[derive(Clone)]
pub(super) struct Learned {
    pub units: Vec<Unit>,
    pub text: String,
    pub prev_word: Option<String>,
}

/// 刚结束、还没结算的一次组合。
pub(super) struct Finished {
    /// 敲过的全部按键。
    pub keys: String,
    /// 上屏的内容，不含带出来的标点和空格。
    pub text: String,
    pub picks: Vec<Pick>,
    pub records: Vec<Learned>,
    /// 怎样结束的：select、punct、enter、word、auto。
    pub end: &'static str,
    /// 选词完成的才从里面学习。
    pub learn: bool,
}

impl Finished {
    fn pinyin(&self) -> String {
        if self.picks.iter().any(|p| p.pinyin.is_empty()) {
            return String::new();
        }
        self.picks.iter().map(|p| p.pinyin.as_str()).collect::<Vec<_>>().join(" ")
    }
}

/// `keys` 是不是这些音节的声母简拼。zh、ch、sh 打一个或两个字母都算。
fn is_initials(keys: &str, units: &[Unit], digits: bool) -> bool {
    let Some((unit, rest)) = units.split_first() else { return keys.is_empty() };
    (1..=initial_len(&unit.text)).any(|n| {
        let Some(head) = unit.text.get(..n) else { return false };
        let head = if digits { to_digits(head) } else { head.to_string() };
        keys.strip_prefix(head.as_str()).is_some_and(|left| is_initials(left, rest, digits))
    })
}

/// 日志里的上文：长串数字打码，只留末尾几个字。
fn masked(context: &str) -> String {
    let mut chars: Vec<char> = context.chars().collect();
    let mut start = 0;
    for i in 0..=chars.len() {
        if chars.get(i).is_some_and(|c| c.is_numeric()) {
            continue;
        }
        if i - start >= MASKED_DIGITS {
            chars[start..i].fill('*');
        }
        start = i + 1;
    }
    let skip = chars.len().saturating_sub(CONTEXT_CHARS);
    chars[skip..].iter().collect()
}

fn letters(text: &str) -> usize {
    text.bytes().filter(u8::is_ascii_alphabetic).count()
}

impl Engine {
    /// 习惯记录用的按键串。九宫格里选没选读音都算同一串数字。
    pub(super) fn habit_key(&self, keys: &str) -> String {
        if self.t9 { to_digits(&keys.replace('\'', "")) } else { keys.to_string() }
    }

    /// 当前排在前面的几个候选。
    pub(super) fn shown(&self) -> Vec<String> {
        if self.stale {
            return Vec::new();
        }
        self.candidates.iter().take(SHOWN).map(|c| c.text.clone()).collect()
    }

    /// 这串键以前特意选过什么，就把它放到第一个。
    pub(super) fn apply_habits(&mut self) {
        if !self.options.learning || self.keys.is_empty() {
            return;
        }
        let key = self.habit_key(&self.keys);
        let Some(habit) = self.history.habit(&key) else { return };
        let (text, pinyin, prev2) = (habit.text.clone(), habit.pinyin.clone(), habit.prev2.clone());
        if self.candidates.first().is_some_and(|c| c.text == text) {
            return;
        }
        let units = parse_units(&pinyin);
        // 同音单字要看上文，换了地方就不照搬。
        if text.chars().count() == 1 {
            let context = self.full_context();
            let last2: String = context.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
            if has_context(&context) && (prev2.is_empty() || prev2 != last2) {
                return;
            }
        }
        // 九宫格里已经选定了读音时，习惯词要和它对得上。
        if self.t9 && self.keys.bytes().any(|b| b.is_ascii_alphabetic()) {
            let pattern = Pattern::new(&self.keys);
            let end = units.iter().try_fold(pattern.skip(0), |at, u| pattern.matches(at, &u.text).map(|e| pattern.skip(e)));
            if end != Some(pattern.len()) {
                return;
            }
        }
        self.insert_candidate(0, &text, units, "habit");
    }

    /// 记下一次选词，`used` 是这个词的拼音。
    pub(super) fn add_pick(&mut self, keys: String, candidate: &Candidate, pinyin: String, rank: usize, shown: Vec<String>) {
        self.picks.push(Pick {
            keys,
            text: candidate.text.clone(),
            pinyin,
            rank,
            source: candidate.source,
            candidates: shown,
            manual: !self.auto && !self.forcing,
        });
    }

    /// 组合结束，留到上屏时结算。要在清空组合之前调用。
    pub(super) fn finish(&mut self, text: String, records: Vec<Learned>, end: &'static str, learn: bool) {
        let keys = self.typed();
        let picks = std::mem::take(&mut self.picks);
        self.pending = Some(Finished { keys, text, picks, records, end, learn });
    }

    /// 上屏时学习、写日志，并记住这一段好认出“删掉改选”。要在上文更新之前调用。
    pub(super) fn settle(&mut self, done: Finished, chars: usize) {
        let key = self.habit_key(&done.keys);
        let (drafts, related, replaced) = if done.learn {
            (self.typing.take_drafts(), self.typing.take_related(), self.typing.take_replaced(&key, &done.text))
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        if done.learn && self.options.learning && !self.english {
            self.learn(&done, &key, &drafts, &replaced);
        }
        let id = self.log_commit(&done, &drafts, related, &replaced);
        let commit = Committed::new(done.keys, key, done.text, done.records, id, chars);
        self.typing.committed(commit);
    }

    fn learn(&mut self, done: &Finished, key: &str, drafts: &[String], replaced: &[Committed]) {
        for old in replaced {
            for record in &old.records {
                self.history.unrecord(&record.units, &record.text, record.prev_word.as_deref());
            }
            self.history.uncount_input(&old.key, &old.text);
        }
        let pinyin = done.pinyin();
        let prev2: String = self.context.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
        self.history.record_input(key, &done.text, &pinyin, false);

        let manual = done.picks.iter().filter(|p| p.manual).count();
        let deliberate = done.picks.iter().any(|p| p.manual && p.rank > 0)
            || manual > 1
            || (manual > 0 && !replaced.is_empty());
        // 原文和英文只记两个字符以上的。
        if deliberate && (!pinyin.is_empty() || (!self.t9 && done.text.chars().count() >= 2)) {
            self.history.record_habit(key, &done.text, &pinyin, &prev2);
        }

        if !self.t9 {
            for typo in drafts.iter().filter(|d| is_typo(d, &done.keys)) {
                self.history.record_input(typo, &done.text, &pinyin, true);
            }
        }
        // 先打简拼没找到、删掉改打全拼的，下次简拼也给出来。
        let units = parse_units(&pinyin);
        if units.len() < 2 || self.auto {
            return;
        }
        for draft in drafts {
            let short = self.habit_key(draft);
            if short.len() < key.len() && is_initials(&short, &units, self.t9) {
                self.history.record_habit(&short, &done.text, &pinyin, &prev2);
            }
        }
    }

    fn layout(&self) -> &'static str {
        if self.english {
            "english"
        } else if self.t9 {
            "nine"
        } else {
            "qwerty"
        }
    }

    /// 写一条日志，返回编号；没开日志时返回空串。
    fn log(&mut self, kind: &str, event: Value) -> String {
        if !self.options.journal {
            return String::new();
        }
        self.journal.as_mut().map(|journal| journal.write(kind, event)).unwrap_or_default()
    }

    fn log_commit(&mut self, done: &Finished, drafts: &[String], related: Vec<String>, replaced: &[Committed]) -> String {
        if !self.options.journal {
            return String::new();
        }
        let mut tags: Vec<&str> = Vec::new();
        if done.picks.iter().any(|p| p.manual && p.rank > 0) {
            tags.push("not_first");
        }
        let abbreviated = |p: &Pick| {
            p.pinyin.contains('*') || (!self.t9 && p.source == "habit" && letters(&p.keys) < letters(&p.pinyin))
        };
        if done.picks.iter().any(abbreviated) {
            tags.push("abbrev");
        }
        if done.picks.len() > 1 {
            tags.push("split");
        }
        if !drafts.is_empty() || !related.is_empty() || !replaced.is_empty() {
            tags.push("retype");
        }
        let picks: Vec<Value> = done
            .picks
            .iter()
            .map(|p| {
                json!({"keys": p.keys, "text": p.text, "pinyin": p.pinyin, "rank": p.rank, "source": p.source,
                       "manual": p.manual, "candidates": p.candidates})
            })
            .collect();
        let event = json!({
            "layout": self.layout(),
            "context": masked(&self.context),
            "keys": done.keys,
            "text": done.text,
            "end": done.end,
            "picks": picks,
            "drafts": drafts,
            "prior": related,
            "tags": tags,
        });
        self.log("commit", event)
    }

    /// 打了一半整段不要了。`how` 是 escape 或 backspace。
    pub(super) fn log_abandon(&mut self, how: &str) {
        let Some(draft) = self.typing.last_draft() else { return };
        let event = json!({
            "layout": self.layout(),
            "context": masked(&self.context),
            "keys": draft.keys,
            "how": how,
            "candidates": draft.shown,
        });
        let id = self.log("abandon", event);
        self.typing.relate(id);
    }

    /// 没在组合时按退格：上一次上屏的字删完了就记一条。
    pub(super) fn observe_erase(&mut self) {
        let Some(gone) = self.typing.erase_committed() else { return };
        let (id, keys, text) = (gone.id.clone(), gone.keys.clone(), gone.text.clone());
        self.log("erase", json!({"ref": id, "keys": keys, "text": text}));
        self.typing.relate(id);
    }

    pub(super) fn log_forget(&mut self, keys: &str, text: &str, pinyin: &str) {
        self.log("forget", json!({"keys": keys, "text": text, "pinyin": pinyin}));
    }

    pub(super) fn log_association(&mut self, rank: usize, text: &str) {
        let event = json!({
            "layout": self.layout(),
            "context": masked(&self.context),
            "text": text,
            "rank": rank,
            "candidates": self.shown(),
        });
        self.log("assoc", event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_and_masking() {
        let units = parse_units("zhong guo ren");
        assert!(is_initials("zgr", &units, false));
        assert!(is_initials("zhgr", &units, false));
        assert!(!is_initials("zg", &units, false));
        assert!(!is_initials("zhongr", &units, false));
        assert!(is_initials("947", &units, true));
        assert_eq!(masked("号 20261231 共 3 件"), "号 ******** 共 3 件");
        assert_eq!(masked("一二三四五六七八九十一二三四五六七八").chars().count(), CONTEXT_CHARS);
    }
}
