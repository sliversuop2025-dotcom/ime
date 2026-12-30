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

# 写进当前用户的第三方输入法启用列表，首次安装不用注销。
# TISEnableInputSource 对第三方输入法会返回成功但不落盘，所以直接写这个列表。
ID=local.xiaozhi.inputmethod.xiaozhi
if ! defaults read com.apple.inputsources AppleEnabledThirdPartyInputSources 2>/dev/null | grep -F "$ID" >/dev/null; then
  defaults write com.apple.inputsources AppleEnabledThirdPartyInputSources -array-add \
    "<dict><key>Bundle ID</key><string>$ID</string><key>InputSourceKind</key><string>Keyboard Input Method</string></dict>" \
    "<dict><key>Bundle ID</key><string>$ID</string><key>Input Mode</key><string>$ID.pinyin</string><key>InputSourceKind</key><string>Input Mode</string></dict>"
fi

# 菜单栏和光标旁指示器都缓存着输入法图标，重启后才会换新。两个进程会自动拉起。
killall TextInputMenuAgent 2>/dev/null || true
# 指示器进程会忽略普通的结束信号。
killall -9 CursorUIViewService 2>/dev/null || true
echo "已安装到 $DEST 并启用。从菜单栏输入法图标里切换到小智；已经打开的应用如果打不出字，退出后重新打开。"
