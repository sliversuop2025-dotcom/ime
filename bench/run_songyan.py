"""Accuracy and latency of songyan-lm 30M (constrained generation, beam 8) on the shared cases."""
import json
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import MODELS, ROOT, Readings, full_pinyin, latency_summary, load_cases, score  # noqa: E402

CLI = os.path.join(ROOT, "bench", "songyan_cli")
MODEL = os.path.join(MODELS, "songyan", "models", "songyan_lm_30m_q4.sylm")
readings = Readings()
proc = subprocess.Popen([CLI, MODEL], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")


def decode(ctx, syls):
    fields = [ctx, ",".join(syls)] + [readings.chars(s) for s in syls]
    proc.stdin.write("\t".join(fields) + "\n")
    proc.stdin.flush()
    parts = proc.stdout.readline().rstrip("\n").split("\t")
    return float(parts[0]), parts[1:]


cases = load_cases()
golds = [t for _, t in cases]
decode("今天", ["tian", "qi"])
results, sent_ms = [], []
for ctx, text in cases:
    ms, hyps = decode(ctx, full_pinyin(text))
    results.append(hyps)
    sent_ms.append(ms)

key_ms, key_ms_short = [], []
for ctx, text in cases:
    syls_all = full_pinyin(text)
    keys = "".join(syls_all)
    for i in range(2, len(keys) + 1):
        acc, done = "", []
        for s in syls_all:
            if len(acc) + len(s) <= i:
                acc += s
                done.append(s)
            else:
                break
        if not done:
            continue
        ms, _ = decode(ctx, done)
        key_ms.append(ms)
        if len(done) <= 10:
            key_ms_short.append(ms)

out = {
    "model": "songyan-30m",
    "full_plain": score(results, golds),
    "initials": "unsupported: the runtime needs full syllables",
    "latency_key_all": latency_summary(key_ms),
    "latency_key_le10": latency_summary(key_ms_short),
    "latency_sentence": latency_summary(sent_ms),
    "errors": [{"gold": g, "top": r[:3]} for g, r in zip(golds, results) if not r or r[0] != g][:12],
}
proc.stdin.close()
proc.wait()
print(json.dumps(out, ensure_ascii=False, indent=1))
