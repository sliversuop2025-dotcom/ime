//! `vendor/songyan` 的打分模型（.sylm）和语法模型（.sygr）接口。

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;

use anyhow::{Result, ensure};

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

fn path(p: &Path) -> Result<CString> {
    Ok(CString::new(p.to_string_lossy().as_bytes())?)
}

/// 一个模型加一个推理会话。只在拥有它的线程上使用。
pub struct Scorer {
    model: *mut c_void,
    session: *mut c_void,
    grammar: *mut c_void,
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
        let mut scorer = Self { model, session, grammar: std::ptr::null_mut() };
        if let Some(p) = grammar {
            scorer.grammar = unsafe { sygr_model_load_mmap(path(p)?.as_ptr()) };
            ensure!(!scorer.grammar.is_null(), "cannot load {}", p.display());
        }
        Ok(scorer)
    }

    pub fn set_context(&mut self, context: &str) -> Result<()> {
        let n = unsafe { sylm_session_set_context(self.session, context.as_ptr().cast(), context.len()) };
        ensure!(n >= 0, "set_context failed");
        Ok(())
    }

    /// 每段文字接在当前上文后面的对数概率之和。
    pub fn score(&mut self, texts: &[&str]) -> Result<Vec<f32>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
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
