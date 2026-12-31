# 以管理员身份运行。先编好 x64 和 Win32 两份 DLL，以及对应的 pime-server.exe。
param(
    [string]$InstallDir = "$env:LOCALAPPDATA\PinyinIME"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
New-Item -ItemType Directory -Force -Path "$InstallDir\models" | Out-Null

$root = Split-Path -Parent $PSScriptRoot
Remove-Item "$InstallDir\models\*" -Force -ErrorAction SilentlyContinue
if (Test-Path "$root\models\songyan\ice.bin") {
    Copy-Item "$root\models\songyan\*" "$InstallDir\models\" -Force
} else {
    Copy-Item "$root\models\feather\onnx\*" "$InstallDir\models\" -Force
}
Copy-Item "$PSScriptRoot\build\Release\PinyinIME.dll" "$InstallDir\PinyinIME.dll" -Force
Copy-Item "$root\core\target\release\pime-server.exe" "$InstallDir\pime-server.exe" -Force

# 64 位和 32 位应用分别加载对应 DLL。32 位 DLL 放到 SysWOW64 能看到的目录。
regsvr32 /s "$InstallDir\PinyinIME.dll"
if (Test-Path "$PSScriptRoot\build32\Release\PinyinIME.dll") {
    Copy-Item "$PSScriptRoot\build32\Release\PinyinIME.dll" "$InstallDir\PinyinIME32.dll" -Force
    & "$env:WINDIR\SysWOW64\regsvr32.exe" /s "$InstallDir\PinyinIME32.dll"
}

Write-Host "已安装到 $InstallDir 。请在系统设置的语言选项里添加“小智”。"
