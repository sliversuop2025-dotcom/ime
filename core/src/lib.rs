//! 超小模型拼音输入法核心。
//!
//! 拼音切分、整句解码（知意 Feather，或雾凇 + Songyan）、候选组装和个人词频学习都在这里，
//! macOS 与 Windows 外壳只负责按键和显示。

#[cfg(target_os = "android")]
pub mod android;
pub mod backend;
pub mod engine;
pub mod ffi;
pub mod freq;
pub mod fuzzy;
pub mod history;
pub mod journal;
pub mod lattice;
pub mod model;
pub mod prof;
pub mod segment;
pub mod sounds;
pub mod songyan;
pub mod t9;
pub mod vocab;

pub use engine::{Engine, EngineOptions, Key, KeyResult, Snapshot};
