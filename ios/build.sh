#!/bin/zsh
# 编译核心和键盘扩展，生成模拟器用的 小智.app。需要完整的 Xcode。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IOS="$ROOT/ios"
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$PATH"
if command -v rustup >/dev/null; then
  export PATH="$(dirname "$(rustup which cargo)"):$PATH"
fi
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
TARGET=aarch64-apple-ios-sim

if ! command -v xcodegen >/dev/null; then
  if [[ ! -d "$IOS/Xiaozhi.xcodeproj" ]]; then
    echo "需要 xcodegen：brew install xcodegen" >&2
    exit 1
  fi
  echo "未找到 xcodegen，使用已有的 Xiaozhi.xcodeproj"
fi

if command -v rustup >/dev/null; then
  rustup target add "$TARGET"
elif [[ ! -d "$(rustc --print target-libdir --target "$TARGET")" ]]; then
  echo "缺少 iOS Rust 目标 $TARGET，且本机没有 rustup。" >&2
  exit 1
fi
(cd "$ROOT/core" && IPHONEOS_DEPLOYMENT_TARGET=16.0 cargo build --release --lib --target "$TARGET")
mkdir -p "$IOS/build/lib"
cp "$ROOT/core/target/$TARGET/release/libpime_core.a" "$IOS/build/lib/"

# 有雾凇 + Songyan 资源就打包它，否则打包知意 Feather。和 Android、macOS 一致。
rm -rf "$IOS/build/models"
mkdir -p "$IOS/build/models"
if [[ -f "$ROOT/models/songyan/ice.bin" ]]; then
  cp "$ROOT/models/songyan/ice.bin" "$ROOT/models/songyan/"*.sylm "$ROOT/models/songyan/"*.sygr \
     "$ROOT/models/songyan/en.txt" "$ROOT/models/songyan/LICENSE" "$IOS/build/models/"
else
  cp "$ROOT/models/feather/onnx/"*.onnx "$ROOT/models/feather/onnx/"*.json "$IOS/build/models/"
fi

if command -v xcodegen >/dev/null; then
  (cd "$IOS" && xcodegen generate --quiet)
fi
# xcodegen 2.49 不会把场景配置写进 App 的 Info.plist，缺了它 iOS 27 会直接退出。
if ! plutil -extract UIApplicationSceneManifest raw "$IOS/App/Info.plist" >/dev/null 2>&1; then
  plutil -insert UIApplicationSceneManifest -json '{"UIApplicationSupportsMultipleScenes":false,"UISceneConfigurations":{"UIWindowSceneSessionRoleApplication":[{"UISceneConfigurationName":"Default","UISceneDelegateClassName":"$(PRODUCT_MODULE_NAME).SceneDelegate"}]}}' "$IOS/App/Info.plist"
fi
xcodebuild -project "$IOS/Xiaozhi.xcodeproj" -scheme Xiaozhi -configuration Debug \
  -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath "$IOS/build/DerivedData" ARCHS=arm64 EXCLUDED_ARCHS=x86_64 build | tail -n 3

APP="$IOS/build/DerivedData/Build/Products/Debug-iphonesimulator/Xiaozhi.app"
[[ -d "$APP" ]] || { echo "没有生成 $APP" >&2; exit 1; }
echo "built $APP"
