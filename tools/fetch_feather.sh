#!/bin/bash
# 下载知意 Feather 的 ONNX 权重和配套 JSON 到 models/feather/onnx。
# 依赖 curl。许可 Apache-2.0。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/models/feather/onnx"
BASE=https://huggingface.co/zhiyi-ime/zhiyi-zhen-feather-E25M/resolve/main/onnx
ONNX_SHA=7537f02420c77e34d5232c3e1f8a1004062a1ba81d4f7419b30eda44bbc66524

mkdir -p "$OUT"
for name in tokenizer.json tokenizer.candidates.json unified_vocab.json next_rows.json laya.feather.onnx; do
  if [ -f "$OUT/$name" ]; then
    if [ "$name" != "laya.feather.onnx" ] || echo "$ONNX_SHA  $OUT/$name" | shasum -a 256 -c - >/dev/null 2>&1; then
      continue
    fi
  fi
  curl -fL --retry 3 -o "$OUT/$name" "$BASE/$name"
done
echo "$ONNX_SHA  $OUT/laya.feather.onnx" | shasum -a 256 -c -
