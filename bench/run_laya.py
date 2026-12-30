"""Accuracy and latency of a Zhiyi model (feather or mini) on the shared cases.

usage: run_laya.py feather|mini
Prints one JSON document.
"""
import importlib.util
import json
import os
import sys
import time

import numpy as np
import onnxruntime as ort

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import MODELS, full_pinyin, initials, latency_summary, load_cases, score  # noqa: E402

WHICH = sys.argv[1]
if WHICH == "feather":
    D = os.path.join(MODELS, "feather", "onnx")
    EXAMPLE = os.path.join(MODELS, "feather", "example.py")
    os.environ["FEATHER_DIR"] = D
else:
    D = os.path.join(MODELS, "mini", "onnx", "w4")
    EXAMPLE = os.path.join(MODELS, "mini", "example.py")
    os.environ["MINI_DIR"] = D

# Load the reference implementation without running its demo calls at the bottom.
src = open(EXAMPLE, encoding="utf-8").read()
cut = src.index("composer = Composer(")
spec_globals = {"__name__": "laya_ref", "__file__": EXAMPLE}
import io
import contextlib

with contextlib.redirect_stdout(io.StringIO()):
    exec(compile(src[:cut], EXAMPLE, "exec"), spec_globals)
Composer = spec_globals["Composer"]
GRAPH = spec_globals["GRAPH"]

so = ort.SessionOptions()
so.log_severity_level = 3
so.intra_op_num_threads = 4
session = ort.InferenceSession(os.path.join(D, GRAPH), so, providers=["CPUExecutionProvider"])
composer = Composer(D, session=session)


def units_full(syls):
    return [("f", s) for s in syls]


def units_initials(syls):
    return [("p", s[0]) for s in syls]


def decode(ctx, units, rerank):
    if rerank:
        return [w for w, _ in composer.compose_lm(ctx, units, k=8, beam=8)]
    return [w for w, _ in composer.compose(ctx, units, k=8, beam=8)]


cases = load_cases()
golds = [t for _, t in cases]
out = {"model": WHICH, "graph": GRAPH}

# warm-up
decode("今天", units_full(["tian", "qi"]), True)

for style, to_units in (("full", units_full), ("initials", units_initials)):
    for rerank in (False, True):
        results = []
        for ctx, text in cases:
            syls = full_pinyin(text)
            if len(syls) > 24:
                results.append([])
                continue
            results.append(decode(ctx, to_units(syls), rerank))
        out[f"{style}_{'rerank' if rerank else 'plain'}"] = score(results, golds)
        if style == "full" and rerank:
            out["full_rerank_examples"] = [
                {"gold": g, "top": r[:3]} for g, r in zip(golds, results) if not r or r[0] != g
            ][:12]

# Per-keystroke latency: replay every case key by key (full pinyin), decoding the complete
# syllables typed so far. Only the plain decode is on the key path; rerank runs on pause.
key_ms, key_ms_short, rerank_ms = [], [], []
for ctx, text in cases:
    keys = "".join(full_pinyin(text))
    syls_all = full_pinyin(text)
    for i in range(2, len(keys) + 1):
        prefix = keys[:i]
        # syllables fully typed in this prefix
        acc, done = "", []
        for s in syls_all:
            if len(acc) + len(s) <= len(prefix):
                acc += s
                done.append(s)
            else:
                break
        if not done or len(done) > 24:
            continue
        t0 = time.perf_counter()
        decode(ctx, units_full(done), False)
        dt = (time.perf_counter() - t0) * 1000
        key_ms.append(dt)
        if len(done) <= 10:
            key_ms_short.append(dt)
    t0 = time.perf_counter()
    decode(ctx, units_full(syls_all), True)
    rerank_ms.append((time.perf_counter() - t0) * 1000)

out["latency_key_plain_all"] = latency_summary(key_ms)
out["latency_key_plain_le10"] = latency_summary(key_ms_short)
out["latency_sentence_rerank"] = latency_summary(rerank_ms)
print(json.dumps(out, ensure_ascii=False, indent=1))
