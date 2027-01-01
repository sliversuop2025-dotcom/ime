#!/bin/bash
# 用当前源码编译跑分器，把全部场景跑一遍，结果写到 results/typo/<数据>_<名字>.tsv。
#
#   ./run_all.sh <名字> [模型目录]
#
# 例：./run_all.sh final            用 models/songyan
#     ./run_all.sh lm30m /path/dir  换一个模型目录
# 公文测试集总是跑；corpus/ 下有 Slack 用例（slack_make.py、typo_make.py 生成）时也跑。
# JOBS 是并行的进程数（默认 4）；要看耗时请用 JOBS=1 单独跑，并行时的毫秒数只能互相比。
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
NAME="${1:?用法：run_all.sh <名字> [模型目录]}"
MODEL="${2:-$ROOT/models/songyan}"
JOBS="${JOBS:-4}"
OUT="$HERE/results/typo"
BIN="${EVAL_BIN:-}"

if [ -z "$BIN" ]; then
  (cd "$HERE" && cargo build --release)
  BIN="$HERE/target/release/songyan_eval"
fi
mkdir -p "$OUT"

# run <用例.tsv> <结果.tsv> [跑分器参数]
run() {
  local cases="$1" result="$2" flag="${3:-}" tmp
  tmp="$(mktemp -d)"
  awk -v n="$JOBS" -v p="$tmp/in." '{ print > (p (NR % n)) }' "$cases"
  for part in "$tmp"/in.*; do
    PIME_MODEL="$MODEL" "$BIN" --sources $flag < "$part" > "$part.out" 2>/dev/null &
  done
  wait
  cat "$tmp"/in.*.out > "$result"
  rm -rf "$tmp"
  local want got
  want="$(wc -l < "$cases" | tr -d ' ')"
  got="$(wc -l < "$result" | tr -d ' ')"
  if [ "$want" != "$got" ]; then
    echo "!! $result 只有 $got / $want 行，有进程中途退出" >&2
    exit 1
  fi
  echo "ok $(basename "$result") $got 行"
}

run "$HERE/data/test.tsv" "$OUT/test_${NAME}_all.tsv"
run "$HERE/data/test_t9.tsv" "$OUT/test_${NAME}_t9.tsv" --t9
run "$HERE/data/typo_test.tsv" "$OUT/test_${NAME}_typo.tsv"
SLACK="$ROOT/corpus"
if [ -f "$SLACK/slack_test.tsv" ]; then
  run "$SLACK/slack_test.tsv" "$OUT/slack_${NAME}_clean.tsv"
  run "$SLACK/slack_test_t9.tsv" "$OUT/slack_${NAME}_t9.tsv" --t9
  run "$SLACK/slack_test_ini.tsv" "$OUT/slack_${NAME}_ini.tsv"
  run "$SLACK/slack_test_typo.tsv" "$OUT/slack_${NAME}_typo.tsv"
fi
echo "完成。对比：python3 compare.py data/test.jsonl 旧=results/typo/test_base_clean.tsv,results/typo/test_base_rest.tsv $NAME=results/typo/test_${NAME}_all.tsv"
