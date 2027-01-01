#!/bin/zsh
# 编译、签名并把“小智”安装到全系统。安装时系统会弹出密码框。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_SRC="$ROOT/macos/build/小智.app"
DEST="/Library/Input Methods/小智.app"
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

"$ROOT/macos/build.sh"

osascript - "$APP_SRC" "$DEST" <<'OSA'
on run argv
  set src to quoted form of item 1 of argv
  set dst to quoted form of item 2 of argv
  do shell script "rm -rf " & dst & " && ditto " & src & " " & dst & " && chown -R root:wheel " & dst with prompt "安装“小智”输入法到全系统。" with administrator privileges
end run
OSA

# 文件换好之后再结束旧进程。放在前面的话，系统会在等密码时把旧版重新拉起来。
pkill -x Xiaozhi 2>/dev/null || true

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

# 启用列表整表重写，只留小智的中文和英文各一个。反复 array-add 会在菜单里堆出几百个同名输入法。
# TISEnableInputSource 对第三方输入法会返回成功但不落盘，所以直接写 HIToolbox。
python3 - <<'PY'
import os, plistlib, subprocess, tempfile
bundle = "local.xiaozhi.inputmethod.xiaozhi"
raw = subprocess.check_output(["defaults", "export", "com.apple.HIToolbox", "-"])
data = plistlib.loads(raw)
enabled = [item for item in (data.get("AppleEnabledInputSources") or [])
           if item.get("Bundle ID") != bundle]
for mode in ("pinyin", "english"):
    enabled.append({
        "Bundle ID": bundle,
        "Input Mode": bundle + "." + mode,
        "InputSourceKind": "Input Mode",
    })
data["AppleEnabledInputSources"] = enabled
fd, tmp = tempfile.mkstemp(suffix=".plist")
os.close(fd)
with open(tmp, "wb") as f:
    plistlib.dump(data, f)
subprocess.check_call(["defaults", "import", "com.apple.HIToolbox", tmp])
os.remove(tmp)
print("已写入小智的中文和英文模式")
PY
killall cfprefsd 2>/dev/null || true

# 菜单栏用的是登录时建好的输入法列表，新启用的输入法不会自己进去。
# 临时开关一个原本没启用的系统键盘布局，让系统重建这份列表，然后恢复原样。
swift - <<'SWIFT'
import Carbon
import Foundation
func enabled(_ s: TISInputSource) -> Bool {
    guard let p = TISGetInputSourceProperty(s, kTISPropertyInputSourceIsEnabled) else { return false }
    return CFBooleanGetValue(Unmanaged<CFBoolean>.fromOpaque(p).takeUnretainedValue())
}
for id in ["com.apple.keylayout.US", "com.apple.keylayout.British", "com.apple.keylayout.Australian"] {
    let filter = [kTISPropertyInputSourceID as String: id] as CFDictionary
    guard let s = (TISCreateInputSourceList(filter, true)?.takeRetainedValue() as? [TISInputSource])?.first, !enabled(s) else { continue }
    TISEnableInputSource(s)
    RunLoop.main.run(until: Date().addingTimeInterval(1.5))
    TISDisableInputSource(s)
    RunLoop.main.run(until: Date().addingTimeInterval(1.5))
    print("已重建输入法列表")
    exit(0)
}
print("没有可临时开关的键盘布局，跳过列表重建")
SWIFT

# 菜单栏列表要重启菜单服务后才会换成当前启用结果。系统设置里的语言列表会滞后，以菜单栏为准。
killall TextInputMenuAgent 2>/dev/null || true
killall TextInputSwitcher 2>/dev/null || true
# 指示器进程会忽略普通的结束信号。
killall -9 CursorUIViewService 2>/dev/null || true
echo "已安装到 $DEST 并启用。从菜单栏输入法图标里切换到小智；已经打开的应用如果打不出字，退出后重新打开。"
