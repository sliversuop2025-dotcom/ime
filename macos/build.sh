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
cp "$ROOT/models/feather/onnx/"*.onnx "$ROOT/models/feather/onnx/"*.json "$APP/Contents/Resources/models/"

# 菜单栏图标。没有图标时，有的系统版本不会把输入法列出来。
python3 - "$APP/Contents/Resources/xiaozhi.pdf" <<'PY'
import sys
stream = b"0 0 0 RG 1.4 w\n3 3 10 10 re S\n4.2 8.2 m 11.8 8.2 l S\n8 4.2 m 8 11.8 l S\n"
objs = [
    b"<< /Type /Catalog /Pages 2 0 R >>",
    b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
    b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 16 16] /Contents 4 0 R >>",
    b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"endstream",
]
out = bytearray(b"%PDF-1.4\n")
offsets = [0]
for i, obj in enumerate(objs, 1):
    offsets.append(len(out))
    out += b"%d 0 obj\n" % i + obj + b"\nendobj\n"
xref = len(out)
out += b"xref\n0 %d\n" % (len(objs) + 1)
out += b"0000000000 65535 f \n"
for off in offsets[1:]:
    out += b"%010d 00000 n \n" % off
out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
open(sys.argv[1], "wb").write(out)
PY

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
