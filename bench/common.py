"""Shared helpers for the model benchmark: cases, pinyin, readings, scoring."""
import json
import os
import statistics

from pypinyin import Style, pinyin

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MODELS = os.path.join(ROOT, "models")


def load_cases():
    cases = []
    with open(os.path.join(ROOT, "bench", "cases.tsv"), encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if not line.strip():
                continue
            ctx, _, text = line.partition("\t")
            cases.append((ctx, text))
    return cases


def full_pinyin(text):
    return [p[0] for p in pinyin(text, style=Style.NORMAL, heteronym=False, errors=lambda x: [[c] for c in x])]


def initials(syllables):
    return [s[0] for s in syllables]


class Readings:
    """Syllable -> characters, from the Feather model's reading table (a pronunciation table, not a lexicon)."""

    def __init__(self):
        v = json.load(open(os.path.join(MODELS, "feather", "onnx", "unified_vocab.json"), encoding="utf-8"))
        self.by_syl = {}
        old = v["ml"]["old_chars"]
        for ch, syls in v["readings"].items():
            if ch not in v["chars"][:old]:
                continue
            for s in syls:
                self.by_syl.setdefault(s, []).append(ch)

    def chars(self, unit):
        if len(unit) == 1 or unit in ("zh", "ch", "sh"):
            out = []
            for s, cs in self.by_syl.items():
                if s.startswith(unit):
                    out.extend(cs)
            return "".join(dict.fromkeys(out))
        return "".join(self.by_syl.get(unit, []))


def score(results, golds):
    top1 = sum(1 for r, g in zip(results, golds) if r and r[0] == g)
    top3 = sum(1 for r, g in zip(results, golds) if g in r[:3])
    chars = 0
    total = 0
    for r, g in zip(results, golds):
        hyp = r[0] if r else ""
        chars += sum(1 for a, b in zip(hyp, g) if a == b)
        total += len(g)
    n = len(golds)
    return {"n": n, "top1": top1 / n, "top3": top3 / n, "char_acc": chars / total}


def pct(values, q):
    if not values:
        return float("nan")
    s = sorted(values)
    k = min(len(s) - 1, max(0, int(round(q * (len(s) - 1)))))
    return s[k]


def latency_summary(values):
    return {"n": len(values), "p50": statistics.median(values), "p95": pct(values, 0.95), "max": max(values)}
