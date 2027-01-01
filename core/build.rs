//! 编译 `vendor/songyan` 里的打分模型和语法模型运行时。

fn main() {
    println!("cargo:rerun-if-changed=vendor/songyan");
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++20")
        .opt_level(3)
        .warnings(false)
        // 前缀缓存从上游的 256 调到 1024：逐键耗时下降，打分结果不变。
        .define("SYLM_CAND_NODES", "1024")
        .include("vendor/songyan/include")
        .file("vendor/songyan/src/sylm_engine.cc")
        .file("vendor/songyan/src/sygr_engine.cc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        // 打字有间隔，每个键都要重新叫醒休眠的工作线程，手机上这个开销比分摊掉的计算还大：
        // 天玑 9500 九宫格每键 p50，4 线程 42 ms，2 线程 29 ms，单线程 19 ms。
        build.define("SYLM_DEFAULT_THREADS", "1");
    }
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64") {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            build.flag_if_supported("/arch:AVX2");
        } else {
            build.flag_if_supported("-mavx2").flag_if_supported("-mfma");
        }
    }
    build.compile("songyan");
}
