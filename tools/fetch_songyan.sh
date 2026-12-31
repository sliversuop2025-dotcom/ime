#!/bin/bash
# 准备雾凇 + Songyan 的资源目录 models/songyan：下载打分模型和语法模型，用雾凇词库生成词表。
# 依赖 git、curl、python3 和 pypinyin。三份资源都是 GPL-3.0。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/models/songyan"
ICE="${RIME_ICE_DIR:-$ROOT/models/.cache/rime-ice}"
ICE_COMMIT=ec9fcfc1da840902373c73ca82aa505d7bab2bdf
BASE=https://huggingface.co/Suzukaa-a/songyan-lm/resolve/main/models

fetch() {
  local name="$1" sum="$2"
  if [ -f "$OUT/$name" ] && echo "$sum  $OUT/$name" | shasum -a 256 -c - >/dev/null 2>&1; then
    return
  fi
  curl -fL --retry 3 -o "$OUT/$name" "$BASE/$name"
  echo "$sum  $OUT/$name" | shasum -a 256 -c -
}

mkdir -p "$OUT"
if [ ! -d "$ICE/cn_dicts" ]; then
  git clone https://github.com/iDvel/rime-ice.git "$ICE"
  git -C "$ICE" checkout "$ICE_COMMIT"
fi
python3 "$ROOT/tools/build_dict.py" "$ICE" "$OUT/ice.bin"
fetch songyan_lm_18m_q4.sylm c251af8544ed41e0e6a4d309a4a4c76eb5fb68e97ef11f246fbaef49eb4eb6a6
fetch songyan_gram_2m.sygr 53d1ff5fba37347fa263fca1838786a282967f237483b042c782ac52b05c03e6
cp "$ROOT/core/vendor/songyan/LICENSE" "$OUT/LICENSE"
