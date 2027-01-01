//! Android JNI：把现有 C 接口转成 Java 可调用的函数。返回的 JSON 在 C 接口的格式上
//! 加了 `all`（全部候选）和 `syllables`（九宫格可选读法），移动端按序号选词。

use std::ffi::CString;
use std::ptr;

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jlong, jstring};

use crate::engine::{Engine, Key, KeyResult};
use crate::ffi::{
    mobile_draft, mobile_json, mobile_prepare, mobile_step, pime_clear_context, pime_clear_history, pime_close, pime_open, pime_set_english,
    pime_set_journal,
};

fn jstring_to_cstring(env: &mut JNIEnv, value: &JString) -> Option<CString> {
    if value.is_null() {
        return CString::new("").ok();
    }
    let text: String = env.get_string(value).ok()?.into();
    CString::new(text).ok()
}

/// 执行一步操作并把结果转成 Java 字符串。
fn respond(env: &mut JNIEnv, handle: jlong, operation: impl FnOnce(&mut Engine) -> KeyResult) -> jstring {
    let Some(engine) = (unsafe { engine_ptr(handle).as_mut() }) else {
        return ptr::null_mut();
    };
    let result = operation(engine);
    let value = mobile_json(engine, &result);
    env.new_string(value.to_string()).map(|s| s.into_raw()).unwrap_or(ptr::null_mut())
}

fn engine_ptr(handle: jlong) -> *mut Engine {
    handle as *mut Engine
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeOpen(
    mut env: JNIEnv,
    _class: JClass,
    model_dir: JString,
    history_path: JString,
    threads: jint,
) -> jlong {
    let Some(dir) = jstring_to_cstring(&mut env, &model_dir) else {
        return 0;
    };
    let Some(hist) = jstring_to_cstring(&mut env, &history_path) else {
        return 0;
    };
    let engine = pime_open(dir.as_ptr(), hist.as_ptr(), threads.max(1) as u32);
    engine as jlong
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeClose(_env: JNIEnv, _class: JClass, handle: jlong) {
    if handle != 0 {
        pime_close(engine_ptr(handle));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeKey(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    key: JString,
    context: JString,
    more: jboolean,
) -> jstring {
    let Some(key) = jstring_to_cstring(&mut env, &key) else {
        return ptr::null_mut();
    };
    let context = if context.is_null() { None } else { jstring_to_cstring(&mut env, &context) };
    respond(&mut env, handle, |engine| {
        let context = context.as_ref().and_then(|c| c.to_str().ok());
        mobile_step(engine, key.to_str().unwrap_or_default(), context, more != 0)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeSelect(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    index: jint,
    text: JString,
) -> jstring {
    let Some(text) = jstring_to_cstring(&mut env, &text) else {
        return ptr::null_mut();
    };
    respond(&mut env, handle, |engine| {
        engine.select_shown(usize::try_from(index).unwrap_or(usize::MAX), text.to_str().unwrap_or_default())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeDraft(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    key: JString,
    context: JString,
    more: jboolean,
) -> jstring {
    let Some(key) = jstring_to_cstring(&mut env, &key) else {
        return ptr::null_mut();
    };
    let context = if context.is_null() { None } else { jstring_to_cstring(&mut env, &context) };
    respond(&mut env, handle, |engine| {
        let context = context.as_ref().and_then(|c| c.to_str().ok());
        mobile_draft(engine, key.to_str().unwrap_or_default(), context, more != 0)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeSettle(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jstring {
    respond(&mut env, handle, Engine::settle_draft)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativePrepare(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    key: JString,
    context: JString,
) {
    let Some(key) = jstring_to_cstring(&mut env, &key) else { return };
    let context = if context.is_null() { None } else { jstring_to_cstring(&mut env, &context) };
    if let Some(engine) = unsafe { engine_ptr(handle).as_mut() } {
        mobile_prepare(engine, key.to_str().unwrap_or_default(), context.as_ref().and_then(|c| c.to_str().ok()));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativePickSyllable(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    syllable: JString,
) -> jstring {
    let Some(syllable) = jstring_to_cstring(&mut env, &syllable) else {
        return ptr::null_mut();
    };
    respond(&mut env, handle, |engine| engine.pick_syllable(syllable.to_str().unwrap_or_default()))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeReset(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jstring {
    respond(&mut env, handle, |engine| engine.handle_auto(Key::Escape))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeSetT9(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    on: jboolean,
) {
    if let Some(engine) = unsafe { engine_ptr(handle).as_mut() } {
        engine.set_t9(on != 0);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeSetEnglish(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    on: jboolean,
) {
    if handle != 0 {
        pime_set_english(engine_ptr(handle), on != 0);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeSetLearning(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    on: jboolean,
) {
    if let Some(engine) = unsafe { engine_ptr(handle).as_mut() } {
        engine.set_learning(on != 0);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeClearContext(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    if handle != 0 {
        pime_clear_context(engine_ptr(handle));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeClearHistory(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    if handle != 0 {
        pime_clear_history(engine_ptr(handle));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeSetFuzzy(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    flags: jint,
) {
    if let Some(engine) = unsafe { engine_ptr(handle).as_mut() } {
        engine.set_sounds(flags as u32);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_local_xiaozhi_ime_PimeNative_nativeSetJournal(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    on: jboolean,
) {
    if handle != 0 {
        pime_set_journal(engine_ptr(handle), on != 0);
    }
}
