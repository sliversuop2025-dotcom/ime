//! `vendor/songyan` 的打分模型（.sylm）和语法模型（.sygr）接口。

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;

use anyhow::{Result, ensure};

/// 最多记住多少段文字的分，满了清空重来。
const REMEMBERED: usize = 8192;

#[repr(C)]
#[derive(Clone, Copy)]
struct Prediction {
    text: [c_char; 64],
    score: f32,
}

unsafe extern "C" {
    fn sylm_model_load_mmap(path: *const c_char) -> *mut c_void;
    fn sylm_model_free(model: *mut c_void);
    fn sylm_session_create(model: *const c_void) -> *mut c_void;
    fn sylm_session_free(session: *mut c_void);
    fn sylm_session_set_context(session: *mut c_void, text: *const c_char, len: usize) -> c_int;
    fn sylm_score_candidates(
        session: *mut c_void,
        candidates: *const *const c_char,
        count: usize,
        scores: *mut f32,
        length_norm: c_int,
    ) -> c_int;
    fn sylm_predict_next(session: *mut c_void, beam: c_int, steps: c_int, top_k: c_int, out: *mut Prediction) -> c_int;
    fn sygr_model_load_mmap(path: *const c_char) -> *mut c_void;
    fn sygr_model_free(model: *mut c_void);
    fn sygr_query(model: *const c_void, context: *const c_char, word: *const c_char, is_rear: c_int) -> f64;
}

/// 按最高频率从高到低整组地取核，至少取两颗。频率全都一样或读不到时返回 None，交给系统调度。
#[cfg(any(target_os = "android", test))]
fn fast_cores(speeds: &[u32]) -> Option<u64> {
    let mut order: Vec<u32> = speeds.to_vec();
    order.sort_unstable_by(|a, b| b.cmp(a));
    let floor = *order.get(1)?;
    let mask = speeds.iter().take(64).enumerate().filter(|(_, s)| **s >= floor).fold(0, |m, (i, _)| m | 1u64 << i);
    (mask.count_ones() < speeds.len() as u32).then_some(mask)
}

/// 打字有间隔，系统常把刚醒的线程放在慢核上，算完一个键还没升到快核。
/// 每次打分前都设：应用切换前后台时系统可能把它重置。失败了就照旧由系统调度。
#[cfg(target_os = "android")]
fn use_fast_cores() {
    use std::sync::OnceLock;
    unsafe extern "C" {
        fn sched_setaffinity(pid: c_int, size: usize, mask: *const u64) -> c_int;
    }
    static MASK: OnceLock<Option<u64>> = OnceLock::new();
    let mask = MASK.get_or_init(|| {
        let speed = |i| {
            let file = format!("/sys/devices/system/cpu/cpu{i}/cpufreq/cpuinfo_max_freq");
            std::fs::read_to_string(file).ok()?.trim().parse().ok()
        };
        fast_cores(&(0..64).map_while(speed).collect::<Vec<u32>>())
    });
    if let Some(mask) = mask {
        unsafe { sched_setaffinity(0, size_of::<u64>(), mask) };
    }
}

fn path(p: &Path) -> Result<CString> {
    Ok(CString::new(p.to_string_lossy().as_bytes())?)
}

/// 一个模型加一个推理会话。只在拥有它的线程上使用。
pub struct Scorer {
    model: *mut c_void,
    session: *mut c_void,
    grammar: *mut c_void,
    context: Option<String>,
    /// 当前上文下打过的分。逐键输入时大半候选上一键就打过，直接用。
    scored: HashMap<String, f32>,
}

// 指针只由 Scorer 持有，所有调用都要 &mut 或 &self，不会被两个线程同时用。
unsafe impl Send for Scorer {}

impl Drop for Scorer {
    fn drop(&mut self) {
        unsafe {
            sylm_session_free(self.session);
            sylm_model_free(self.model);
            if !self.grammar.is_null() {
                sygr_model_free(self.grammar);
            }
        }
    }
}

impl Scorer {
    /// `grammar` 不存在时不用语法分。
    pub fn open(lm: &Path, grammar: Option<&Path>) -> Result<Self> {
        let model = unsafe { sylm_model_load_mmap(path(lm)?.as_ptr()) };
        ensure!(!model.is_null(), "cannot load {}", lm.display());
        let session = unsafe { sylm_session_create(model) };
        if session.is_null() {
            unsafe { sylm_model_free(model) };
            anyhow::bail!("cannot create a session");
        }
        let mut scorer = Self { model, session, grammar: std::ptr::null_mut(), context: None, scored: HashMap::new() };
        if let Some(p) = grammar {
            scorer.grammar = unsafe { sygr_model_load_mmap(path(p)?.as_ptr()) };
            ensure!(!scorer.grammar.is_null(), "cannot load {}", p.display());
        }
        Ok(scorer)
    }

    pub fn set_context(&mut self, context: &str) -> Result<()> {
        if self.context.as_deref() == Some(context) {
            return Ok(());
        }
        self.context = None;
        self.scored.clear();
        let n = unsafe { sylm_session_set_context(self.session, context.as_ptr().cast(), context.len()) };
        ensure!(n >= 0, "set_context failed");
        self.context = Some(context.to_string());
        Ok(())
    }

    /// 每段文字接在当前上文后面的对数概率之和。
    pub fn score(&mut self, texts: &[&str]) -> Result<Vec<f32>> {
        if self.scored.len() > REMEMBERED {
            self.scored.clear();
        }
        let fresh: Vec<&str> = texts.iter().copied().filter(|t| !self.scored.contains_key(*t)).collect();
        let scores = self.run(&fresh)?;
        self.scored.extend(fresh.into_iter().map(str::to_string).zip(scores));
        Ok(texts.iter().map(|t| self.scored[*t]).collect())
    }

    fn run(&mut self, texts: &[&str]) -> Result<Vec<f32>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        #[cfg(target_os = "android")]
        use_fast_cores();
        let owned: Vec<CString> = texts.iter().map(|t| CString::new(*t).unwrap_or_default()).collect();
        let pointers: Vec<*const c_char> = owned.iter().map(|t| t.as_ptr()).collect();
        let mut out = vec![0.0; texts.len()];
        let code =
            unsafe { sylm_score_candidates(self.session, pointers.as_ptr(), pointers.len(), out.as_mut_ptr(), 0) };
        ensure!(code == 0, "scoring failed for {} candidates", texts.len());
        Ok(out)
    }

    /// 当前上文之后最可能的词和标点。
    pub fn predict(&mut self, k: usize) -> Vec<(String, f32)> {
        let k = k.clamp(1, 16);
        let mut out = vec![Prediction { text: [0; 64], score: 0.0 }; k];
        let n = unsafe { sylm_predict_next(self.session, 4, 3, k as c_int, out.as_mut_ptr()) };
        out.truncate(usize::try_from(n).unwrap_or(0).min(k));
        out.iter()
            .filter_map(|p| {
                let text = unsafe { CStr::from_ptr(p.text.as_ptr()) }.to_str().ok()?;
                Some((text.to_string(), p.score))
            })
            .collect()
    }

    pub fn has_grammar(&self) -> bool {
        !self.grammar.is_null()
    }

    /// `word` 接在 `context` 后面的语法分，含运行时自带的每词扣分。
    pub fn grammar(&self, context: &CStr, word: &CStr) -> f32 {
        if self.grammar.is_null() {
            return 0.0;
        }
        unsafe { sygr_query(self.grammar, context.as_ptr(), word.as_ptr(), 0) as f32 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_fastest_cores() {
        assert_eq!(fast_cores(&[3101, 3101, 3101, 4351, 4351, 4351, 4551, 4551]), Some(0b1100_0000));
        assert_eq!(fast_cores(&[2000, 2000, 2000, 2000, 2800, 2800, 2800, 3200]), Some(0b1111_0000));
        assert_eq!(fast_cores(&[2000; 8]), None);
        assert_eq!(fast_cores(&[]), None);
    }

    #[test]
    fn remembered_scores_equal_fresh_ones() {
        let lm = Path::new(env!("CARGO_MANIFEST_DIR")).join("../models/songyan/songyan_lm_18m_q4.sylm");
        if !lm.exists() {
            return;
        }
        let mut scorer = Scorer::open(&lm, None).unwrap();
        scorer.set_context("今天").unwrap();
        let first = scorer.score(&["天气", "开会", "天气"]).unwrap();
        assert_eq!(first[0], first[2]);
        assert_eq!(scorer.score(&["开会", "天气"]).unwrap(), [first[1], first[0]]);
        // 换了上文不能再用旧分。
        scorer.set_context("昨天").unwrap();
        assert_ne!(scorer.score(&["天气"]).unwrap()[0], first[0]);
        scorer.set_context("今天").unwrap();
        assert!((scorer.score(&["天气"]).unwrap()[0] - first[0]).abs() < 1e-3);
    }
}
