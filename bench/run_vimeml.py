"""Accuracy and latency of VimeML zh v3 20M on the shared cases (PyTorch CPU, 4 threads).

Full decode = beam 16 + LM rescoring of the top 10 (the reference infer.py path).
Incremental = the v3_s7_b12_g4 keystroke policy, timed key by key.
"""
import json
import os
import sys
import time

ROOT_V = None
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import MODELS, full_pinyin, initials, latency_summary, load_cases, score  # noqa: E402

V = os.path.join(MODELS, "vimeml")
sys.path.insert(0, os.path.join(V, "source", "src"))
import torch  # noqa: E402
from vimeml.benchmarks import pinyin_gen_zh  # noqa: E402
from vimeml.deployment import zh_inc_search, zh_search  # noqa: E402
from vimeml.deployment.zh_torch_backend import ModelBatchBackend  # noqa: E402
from vimeml.deployment.zh_v3_coreml import BundleLMZhV3  # noqa: E402
from vimeml.posttraining.zh_readings import ReadingTable  # noqa: E402

torch.set_num_threads(4)
bundle = BundleLMZhV3(os.path.join(V, "20m", "inference"))
model, sp = bundle.model.float().eval(), bundle.processor
table = ReadingTable(os.path.join(V, "readings", "vime_pinyin.dict.yaml"))
index = zh_search.Index(sp, table)
backend = ModelBatchBackend(model, "cpu")
BEAM, TOPK, LAMBDA = 16, 10, 1.6


def decode(ctx, keys):
    ranked, _ = zh_search.search(backend, sp, index, keys, ctx, "task", BEAM, TOPK)
    texts = [t for t, _, _ in ranked]
    if not texts:
        return []
    lm = pinyin_gen_zh.prior_scores(model, sp, ctx, texts, "cpu")
    rows = sorted(zip(texts, [s + LAMBDA * l for (_, s, _), l in zip(ranked, lm)]), key=lambda r: -r[1])
    return [t for t, _ in rows]


cases = load_cases()
golds = [t for _, t in cases]
decode("今天", "tianqi")
out = {"model": "vimeml-zh-v3-20m"}
for style in ("full", "initials"):
    results, ms_all = [], []
    for ctx, text in cases:
        syls = full_pinyin(text)
        keys = "".join(syls) if style == "full" else "".join(initials(syls))
        t0 = time.perf_counter()
        results.append(decode(ctx, keys))
        ms_all.append((time.perf_counter() - t0) * 1000)
    out[style] = score(results, golds)
    out[f"latency_sentence_{style}"] = latency_summary(ms_all)
    if style == "full":
        out["errors"] = [{"gold": g, "top": r[:3]} for g, r in zip(golds, results) if not r or r[0] != g][:12]

# Incremental keystroke policy on full pinyin.
char_map, _, valid_syls, valid_inits = zh_inc_search.build_char_spellings_map(table)
pol = zh_inc_search.named_policy("v3_s7_b12_g4")
cont_id = zh_inc_search.resolve_cont_id(sp)
key_ms, key_ms_short, final_hits = [], [], 0
for ctx, text in cases:
    syls = full_pinyin(text)
    keys = "".join(syls)
    dec = zh_inc_search.TrajectoryDecoder(backend, sp, index, pol, ctx, char_map, valid_syls, valid_inits, cont_id=cont_id)
    pred = ""
    bounds, acc = set(), 0
    for s in syls:
        acc += len(s)
        bounds.add(acc)
    for i in range(1, len(keys) + 1):
        t0 = time.perf_counter()
        pred, _ = dec.step(keys[:i])
        dt = (time.perf_counter() - t0) * 1000
        key_ms.append(dt)
        if sum(1 for b in bounds if b <= i) <= 10:
            key_ms_short.append(dt)
    final_hits += pred == text
out["incremental_final_top1"] = final_hits / len(cases)
out["latency_key_incremental_all"] = latency_summary(key_ms)
out["latency_key_incremental_le10"] = latency_summary(key_ms_short)
print(json.dumps(out, ensure_ascii=False, indent=1))
