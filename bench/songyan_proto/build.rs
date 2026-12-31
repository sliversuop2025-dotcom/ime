//! Compiles the Songyan runtimes. SONGYAN_RUNTIME points at a directory with `include/` and
//! `src/`; SYLM_CAND_NODES sets the prefix cache size (needs a source tree with that macro).

use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=SONGYAN_RUNTIME");
    println!("cargo:rerun-if-env-changed=SYLM_CAND_NODES");
    let root = PathBuf::from(env::var("SONGYAN_RUNTIME").expect("set SONGYAN_RUNTIME"));
    let nodes = env::var("SYLM_CAND_NODES").unwrap_or_else(|_| "1024".into());
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++20")
        .opt_level(3)
        .warnings(false)
        .define("SYLM_CAND_NODES", nodes.as_str())
        .include(root.join("include"))
        .file(root.join("src/sylm_engine.cc"))
        .file(root.join("src/sygr_engine.cc"))
        .compile("songyan");
}
