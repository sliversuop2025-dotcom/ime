#!/bin/zsh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$PATH"
if command -v rustup >/dev/null; then
  export PATH="$(dirname "$(rustup which cargo)"):$PATH"
fi

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
# 本机 NDK 28.2 目录不完整，优先用已装好的 27.2。
if [[ -n "${ANDROID_NDK_HOME:-}" && -d "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt" ]]; then
  NDK="$ANDROID_NDK_HOME"
elif [[ -d "$SDK/ndk/27.2.12479018/toolchains/llvm/prebuilt" ]]; then
  NDK="$SDK/ndk/27.2.12479018"
else
  NDK="$(ls -d "$SDK"/ndk/*/toolchains/llvm/prebuilt 2>/dev/null | sed 's#/toolchains/llvm/prebuilt##' | tail -1 || true)"
fi
if [[ -z "${NDK:-}" || ! -d "$NDK/toolchains/llvm/prebuilt" ]]; then
  echo "找不到可用的 Android NDK。请安装 NDK 27 或完整的 NDK 28。" >&2
  exit 1
fi

HOST_TAG="darwin-x86_64"
if [[ ! -d "$NDK/toolchains/llvm/prebuilt/$HOST_TAG" ]]; then
  HOST_TAG="$(ls "$NDK/toolchains/llvm/prebuilt" | head -1)"
fi
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/$HOST_TAG"
API=28
TARGET=aarch64-linux-android
CLANG="$TOOLCHAIN/bin/${TARGET}${API}-clang"

if [[ ! -x "$CLANG" ]]; then
  echo "找不到交叉编译器：$CLANG" >&2
  exit 1
fi

if command -v rustup >/dev/null; then
  rustup target add "$TARGET"
elif [[ ! -d "$(rustc --print target-libdir --target "$TARGET")" ]]; then
  echo "缺少 Android Rust 目标 $TARGET，且本机没有 rustup。" >&2
  exit 1
fi

export ANDROID_NDK_HOME="$NDK"
export CC_aarch64_linux_android="$CLANG"
export CXX_aarch64_linux_android="${CLANG}++"
export AR_aarch64_linux_android="$TOOLCHAIN/bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CLANG"
export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384"

cd "$ROOT/core"
cargo build --release --lib --target "$TARGET"

OUT="$ROOT/android/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$OUT"
cp "$ROOT/core/target/$TARGET/release/libpime_core.so" "$OUT/"
cp "$TOOLCHAIN/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" "$OUT/"
echo "built $OUT/libpime_core.so"
