//! FFI to the Songyan scorer (.sylm) and grammar (.sygr) runtimes.

use std::ffi::{CString, c_char, c_int, c_void};
use std::path::Path;

use anyhow::{Result, ensure};

unsafe extern "C" {
    fn sylm_model_load_mmap(path: *const c_char) -> *mut c_void;
    fn sylm_session_create(model: *const c_void) -> *mut c_void;
    fn sylm_session_set_context(session: *mut c_void, text: *const c_char, len: usize) -> c_int;
    fn sylm_score_candidates(
        session: *mut c_void,
        candidates: *const *const c_char,
        count: usize,
        scores: *mut f32,
        length_norm: c_int,
    ) -> c_int;
    fn sygr_model_load_mmap(path: *const c_char) -> *mut c_void;
    fn sygr_query(model: *const c_void, context: *const c_char, word: *const c_char, is_rear: c_int) -> f64;
}

fn path(p: &Path) -> Result<CString> {
    Ok(CString::new(p.to_string_lossy().as_bytes())?)
}

/// Both runtimes live for the whole process.
pub struct Songyan {
    session: *mut c_void,
    grammar: *mut c_void,
}

impl Songyan {
    pub fn open(lm: &Path, grammar: Option<&Path>) -> Result<Self> {
        let model = unsafe { sylm_model_load_mmap(path(lm)?.as_ptr()) };
        ensure!(!model.is_null(), "cannot load {}", lm.display());
        let session = unsafe { sylm_session_create(model) };
        ensure!(!session.is_null(), "cannot create a session");
        let grammar = match grammar {
            Some(p) => {
                let g = unsafe { sygr_model_load_mmap(path(p)?.as_ptr()) };
                ensure!(!g.is_null(), "cannot load {}", p.display());
                g
            }
            None => std::ptr::null_mut(),
        };
        Ok(Self { session, grammar })
    }

    pub fn set_context(&mut self, context: &str) -> Result<()> {
        let n = unsafe { sylm_session_set_context(self.session, context.as_ptr().cast(), context.len()) };
        ensure!(n >= 0, "set_context failed");
        Ok(())
    }

    /// Summed log probability of every text after the current context.
    pub fn score(&mut self, texts: &[&str]) -> Result<Vec<f32>> {
        let owned: Vec<CString> = texts.iter().map(|t| CString::new(*t)).collect::<Result<_, _>>()?;
        let pointers: Vec<*const c_char> = owned.iter().map(|t| t.as_ptr()).collect();
        let mut out = vec![0.0; texts.len()];
        let code = unsafe {
            sylm_score_candidates(self.session, pointers.as_ptr(), pointers.len(), out.as_mut_ptr(), 0)
        };
        ensure!(code == 0, "scoring failed for {} candidates", texts.len());
        Ok(out)
    }

    pub fn has_grammar(&self) -> bool {
        !self.grammar.is_null()
    }

    /// Grammar score of `word` after `context`, including the runtime's per-word penalty.
    pub fn grammar(&self, context: &CString, word: &CString) -> f32 {
        unsafe { sygr_query(self.grammar, context.as_ptr(), word.as_ptr(), 0) as f32 }
    }
}
