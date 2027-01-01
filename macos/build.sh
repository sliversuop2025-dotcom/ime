#!/bin/zsh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="/opt/homebrew/bin:$PATH"
cd "$ROOT/core"
cargo build --release

APP="$ROOT/macos/build/小智.app"
rm -rf "$ROOT/macos/build/PinyinIME.app" "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/models" \
  "$APP/Contents/Resources/zh-Hans.lproj" "$APP/Contents/Resources/en.lproj"
cp "$ROOT/macos/Info.plist" "$APP/Contents/Info.plist"
cp "$ROOT/macos/zh-Hans.lproj/InfoPlist.strings" "$APP/Contents/Resources/zh-Hans.lproj/"
cp "$ROOT/macos/en.lproj/InfoPlist.strings" "$APP/Contents/Resources/en.lproj/"
# 有雾凇 + Songyan 资源（tools/fetch_songyan.sh 生成）就打包它，否则打包知意 Feather。PIME_BACKEND=feather 强制用后者。
SONGYAN="$ROOT/models/songyan"
if [[ "${PIME_BACKEND:-songyan}" == "songyan" && -f "$SONGYAN/ice.bin" ]]; then
  cp "$SONGYAN/ice.bin" "$SONGYAN/"*.sylm "$SONGYAN/"*.sygr "$SONGYAN/en.txt" "$SONGYAN/LICENSE" "$APP/Contents/Resources/models/"
else
  cp "$ROOT/models/feather/onnx/"*.onnx "$ROOT/models/feather/onnx/"*.json "$APP/Contents/Resources/models/"
fi
cp "$ROOT/macos/xiaozhi.pdf" "$ROOT/macos/xiaozhi_en.pdf" "$APP/Contents/Resources/"
cp "$ROOT/macos/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"

swiftc -O \
  -import-objc-header "$ROOT/macos/PinyinIME-Bridging-Header.h" \
  -I "$ROOT/core/include" \
  -framework Cocoa -framework InputMethodKit \
  "$ROOT/core/target/release/libpime_core.a" \
  -lc++ -liconv \
  -framework Foundation -framework CoreML -framework CoreFoundation \
  "$ROOT/macos/main.swift" \
  "$ROOT/macos/AppDelegate.swift" \
  "$ROOT/macos/InputController.swift" \
  "$ROOT/macos/CandidatePanel.swift" \
  "$ROOT/macos/TypingStats.swift" \
  "$ROOT/macos/SettingsWindow.swift" \
  -o "$APP/Contents/MacOS/Xiaozhi"

# 签名证书优先级：Developer ID Application > Apple Development > 本地临时签名。
find_identity() {
  security find-identity -v -p codesigning | awk -F'"' -v kind="$1" 'index($2, kind) == 1 {print $2; exit}'
}
IDENTITY="${SIGN_IDENTITY:-$(find_identity 'Developer ID Application')}"
IDENTITY="${IDENTITY:-$(find_identity 'Apple Development')}"
if [[ -n "$IDENTITY" ]]; then
  codesign --force --options runtime --timestamp -s "$IDENTITY" "$APP"
  echo "签名：$IDENTITY"
else
  codesign --force -s - "$APP"
  echo "签名：本地临时签名（钥匙串里没有可用的开发者证书）"
fi
echo "built $APP"
