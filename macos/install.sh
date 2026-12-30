#!/bin/zsh
# 编译、签名并把“小智”安装到全系统。安装时系统会弹出密码框。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_SRC="$ROOT/macos/build/小智.app"
DEST="/Library/Input Methods/小智.app"
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

"$ROOT/macos/build.sh"

pkill -x Xiaozhi 2>/dev/null || true

osascript - "$APP_SRC" "$DEST" <<'OSA'
on run argv
  set src to quoted form of item 1 of argv
  set dst to quoted form of item 2 of argv
  do shell script "rm -rf " & dst & " && ditto " & src & " " & dst & " && chown -R root:wheel " & dst with prompt "安装“小智”输入法到全系统。" with administrator privileges
end run
OSA

# 删掉只装给当前用户的旧副本，以及编译目录里标识相同的副本。
for old in "$HOME/Library/Input Methods/小智.app" "$HOME/Library/Input Methods/PinyinIME.app" "$APP_SRC"; do
  "$LSREGISTER" -u "$old" 2>/dev/null || true
  rm -rf "$old"
done

swift - "$DEST" <<'SWIFT'
import Carbon
import Foundation
let url = URL(fileURLWithPath: CommandLine.arguments[1]) as CFURL
let status = TISRegisterInputSource(url)
print("TISRegisterInputSource: \(status)")
exit(status == noErr ? 0 : 1)
SWIFT

killall TextInputMenuAgent 2>/dev/null || true
echo "已安装到 $DEST。到 系统设置 → 键盘 → 输入法 → 编辑 → 添加 → 简体中文 里选择小智。"
