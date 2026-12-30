#!/bin/zsh
# 编译并安装“小智”。装完需要退出登录一次，再到系统设置里添加。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_SRC="$ROOT/macos/build/小智.app"
DEST="$HOME/Library/Input Methods/小智.app"
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

"$ROOT/macos/build.sh"

mkdir -p "$HOME/Library/Input Methods"
pkill -x Xiaozhi 2>/dev/null || true
rm -rf "$HOME/Library/Input Methods/PinyinIME.app" "$DEST"
cp -R "$APP_SRC" "$DEST"

# 编译目录里的副本和已安装的包标识相同，注销并删掉，免得系统认错位置。
"$LSREGISTER" -u "$APP_SRC" 2>/dev/null || true
"$LSREGISTER" -u "$ROOT/macos/build/PinyinIME.app" 2>/dev/null || true
rm -rf "$APP_SRC"

# 用系统接口登记已安装的包。
swift - "$DEST" <<'SWIFT'
import Carbon
import Foundation
let url = URL(fileURLWithPath: CommandLine.arguments[1]) as CFURL
let status = TISRegisterInputSource(url)
print("TISRegisterInputSource: \(status)")
exit(status == noErr ? 0 : 1)
SWIFT

killall TextInputMenuAgent 2>/dev/null || true
echo "已安装 小智。请退出登录再进来，然后到 系统设置 → 键盘 → 输入法 → 编辑 → 添加 → 简体中文 里选择小智。"
