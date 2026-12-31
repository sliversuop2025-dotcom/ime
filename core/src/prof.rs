//! 分段计时，给 `examples/t9_eval` 看耗时分布。开销只有两次取时间。

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

pub const ENCODE: usize = 0;
pub const DECODE: usize = 1;
pub const STEPS: usize = 2;
pub const STAGES: [&str; 3] = ["编码器", "解码器", "steps_at"];

static NANOS: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];
static CALLS: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

/// 离开作用域时记一次耗时。
pub struct Span {
    stage: usize,
    start: Instant,
}

pub fn span(stage: usize) -> Span {
    Span { stage, start: Instant::now() }
}

impl Drop for Span {
    fn drop(&mut self) {
        NANOS[self.stage].fetch_add(self.start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        CALLS[self.stage].fetch_add(1, Ordering::Relaxed);
    }
}

/// 取出并清零：每一段的 (毫秒, 次数)。
pub fn take() -> [(f64, u64); 3] {
    std::array::from_fn(|i| (NANOS[i].swap(0, Ordering::Relaxed) as f64 / 1e6, CALLS[i].swap(0, Ordering::Relaxed)))
}
