"""Prototype: initials / nine-key decoding with a word list proposing text and songyan-lm scoring it.

At each key position the word list proposes words ending there, they are appended to the paths that
end where the word starts, and songyan scores each whole text. The best `width` paths survive.

    python bench/proto_songyan_lattice.py t9 [--keys]
    python bench/proto_songyan_lattice.py initials [--cases bench/cases_holdout.tsv]

Environment: SONGYAN_CLI (built from bench/songyan_cli.c), SONGYAN_MODEL (.sylm),
RIME_DICT (a rime-ice checkout; unset uses core/data/freq.tsv).
"""
import argparse
import collections
import heapq
import itertools
import math
import os
import pickle
import re
import subprocess
import sys
import time

from pypinyin import Style, lazy_pinyin, pinyin

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import MODELS, ROOT, latency_summary  # noqa: E402

CLI = os.environ.get("SONGYAN_CLI", os.path.join(ROOT, "bench", "songyan_cli"))
MODEL = os.environ.get("SONGYAN_MODEL", os.path.join(MODELS, "songyan", "models", "songyan_lm_30m_q4.sylm"))
# Penalty for a nine-key reading whose last syllable is still being typed (same as core/src/lattice.rs).
UNFINISHED = 0.5
HAN = re.compile("[\u3400-\u9fff]+")
DIGITS = {c: d for d, group in zip("23456789", ["abc", "def", "ghi", "jkl", "mno", "pqrs", "tuv", "wxyz"]) for c in group}


def to_digits(letters):
    return "".join(DIGITS[c] for c in letters)


def load_rime(root):
    """rime-ice tables imported by rime_ice.dict.yaml. Entries without pinyin get it from pypinyin."""
    cache = os.path.join(root, ".words.pickle")
    if os.path.exists(cache):
        with open(cache, "rb") as f:
            return pickle.load(f)
    rows = []
    for name in ("8105", "base", "ext", "tencent", "others"):
        body = False
        with open(os.path.join(root, "cn_dicts", name + ".dict.yaml"), encoding="utf-8") as f:
            for line in f:
                line = line.rstrip("\n")
                if not body:
                    body = line == "..."
                    continue
                cols = line.split("\t")
                if line.startswith("#") or len(cols) < 2 or not HAN.fullmatch(cols[0]):
                    continue
                weight = float(cols[-1]) if cols[-1].isdigit() else 1.0
                spelled = None if cols[1].isdigit() else cols[1].split()
                rows.append((cols[0], spelled, max(weight, 1.0)))
    total = sum(weight for _, _, weight in rows)
    words = []
    for word, syllables, weight in rows:
        syllables = syllables or lazy_pinyin(word)
        if len(syllables) == len(word) and all(s.isascii() and s.isalpha() and s.islower() for s in syllables):
            words.append((word, syllables, math.log(weight / total)))
    with open(cache, "wb") as f:
        pickle.dump(words, f)
    return words


def load_words():
    """(word, syllables, log frequency). Single characters keep every reading."""
    if os.environ.get("RIME_DICT"):
        return load_rime(os.environ["RIME_DICT"])
    path = os.path.join(ROOT, "core", "data", "freq.tsv")
    with open(path, encoding="utf-8") as f:
        rows = [line.rstrip("\n").split("\t") for line in f if "\t" in line]
    total = sum(float(freq) for _, freq in rows)
    words = []
    for word, freq in rows:
        if len(word) == 1:
            readings = [[r] for r in pinyin(word, style=Style.NORMAL, heteronym=True)[0]]
        else:
            readings = [lazy_pinyin(word)]
        for syllables in readings:
            if len(syllables) == len(word) and all(s.isascii() and s.isalpha() for s in syllables):
                words.append((word, syllables, math.log(float(freq) / total)))
    return words


class Index:
    """Key string -> the most frequent words typed that way."""

    def __init__(self, mode, limit):
        complete = collections.defaultdict(dict)
        unfinished = collections.defaultdict(dict)
        for word, syllables, lf in load_words():
            if mode == "initials":
                # zh, ch and sh may be typed with one letter or two.
                choices = [[s[0], s[:2]] if s[:2] in ("zh", "ch", "sh") else [s[0]] for s in syllables]
                for parts in itertools.product(*choices):
                    self._add(complete, "".join(parts), word, lf)
            else:
                code = to_digits("".join(syllables))
                self._add(complete, code, word, lf)
                for end in range(len(code) - len(syllables[-1]) + 1, len(code)):
                    self._add(unfinished, code[:end], word, lf)
        self.complete = self._top(complete, limit)
        self.unfinished = self._top(unfinished, limit)
        self.longest = max(map(len, self.complete))

    @staticmethod
    def _add(table, code, word, lf):
        if lf > table[code].get(word, -math.inf):
            table[code][word] = lf

    @staticmethod
    def _top(table, limit):
        return {code: heapq.nlargest(limit, words.items(), key=lambda x: x[1]) for code, words in table.items()}


class Scorer:
    def __init__(self):
        self.proc = subprocess.Popen(
            [CLI, MODEL, "score"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        self.ms = 0.0
        self.count = 0

    def score(self, context, texts):
        self.proc.stdin.write("\t".join([context] + texts) + "\n")
        self.proc.stdin.flush()
        parts = self.proc.stdout.readline().rstrip("\n").split("\t")
        if len(parts) != len(texts) + 1:
            raise RuntimeError("scoring failed for %d candidates" % len(texts))
        self.ms += float(parts[0])
        self.count += len(texts)
        return [float(x) for x in parts[1:]]

    def close(self):
        self.proc.stdin.close()
        self.proc.wait()


class Decoder:
    def __init__(self, index, scorer, args):
        self.index = index
        self.scorer = scorer
        self.args = args

    def extend(self, context, key, end, buckets, table, penalty):
        """Paths made by ending a word from `table` at position `end`, best first."""
        args = self.args
        picked = {}
        for start in range(max(0, end - self.index.longest), end):
            words = table.get(key[start:end])
            if not words or not buckets[start]:
                continue
            span = []
            for score, text, freq in buckets[start]:
                for word, lf in words:
                    prior = score + args.lam * lf + args.mu * len(word)
                    span.append((prior, text + word, freq + lf))
            # A quota per starting position keeps long words from being crowded out by single characters.
            for prior, text, freq in heapq.nlargest(args.quota, span):
                if text not in picked or prior > picked[text][0]:
                    picked[text] = (prior, freq)
        if not picked:
            return []
        texts = list(picked)
        scores = self.scorer.score(context, texts)
        paths = []
        for text, lm in zip(texts, scores):
            freq = picked[text][1]
            paths.append((lm + args.lam * freq + args.mu * len(text) - penalty, text, freq))
        paths.sort(reverse=True)
        return paths

    def step(self, context, key, end, buckets):
        """Fills buckets[end] and returns what the candidate bar would show after `end` keys."""
        buckets[end] = self.extend(context, key, end, buckets, self.index.complete, 0.0)[:self.args.width]
        shown = list(buckets[end])
        if self.index.unfinished:
            shown += self.extend(context, key, end, buckets, self.index.unfinished, UNFINISHED)[:self.args.width]
            shown.sort(reverse=True)
        return list(dict.fromkeys(text for _, text, _ in shown))


def load_cases(path):
    with open(path, encoding="utf-8") as f:
        return [line.rstrip("\n").split("\t") for line in f if line.count("\t") >= 2]


def keys_for(mode, spelled):
    syllables = spelled.split()
    if mode == "initials":
        return "".join(s[0] for s in syllables)
    return to_digits("".join(syllables))


def parse_args():
    p = argparse.ArgumentParser()
    p.add_argument("mode", choices=["t9", "initials"])
    p.add_argument("--cases", default=os.path.join(ROOT, "bench", "cases_pinyin.tsv"))
    p.add_argument("--width", type=int, default=8, help="paths kept per key position")
    p.add_argument("--words", type=int, default=24, help="words looked up per key string")
    p.add_argument("--quota", type=int, default=32, help="texts scored per starting position")
    p.add_argument("--lam", type=float, default=0.3, help="weight of word log frequency")
    p.add_argument("--mu", type=float, default=0.0, help="bonus per character")
    p.add_argument("--keys", action="store_true", help="decode after every key and report latency")
    p.add_argument("--errors", action="store_true", help="print wrong first candidates")
    return p.parse_args()


def main():
    args = parse_args()
    index = Index(args.mode, args.words)
    scorer = Scorer()
    decoder = Decoder(index, scorer, args)
    cases = load_cases(args.cases)
    hits = collections.Counter()
    model_ms, wall_ms, errors = [], [], []
    for context, spelled, gold in cases:
        key = keys_for(args.mode, spelled)
        buckets = [[] for _ in range(len(key) + 1)]
        buckets[0] = [(0.0, "", 0.0)]
        shown = []
        for end in range(1, len(key) + 1):
            before, start = scorer.ms, time.perf_counter()
            # Without --keys the last position still needs the unfinished readings.
            if args.keys or end == len(key):
                shown = decoder.step(context, key, end, buckets)
                model_ms.append(scorer.ms - before)
                wall_ms.append((time.perf_counter() - start) * 1000)
            else:
                buckets[end] = decoder.extend(context, key, end, buckets, index.complete, 0.0)[:args.width]
        for k in (1, 3, 5):
            hits[k] += gold in shown[:k]
        if not shown or shown[0] != gold:
            errors.append((gold, shown[:3]))
    scorer.close()
    n = len(cases)
    print("%s n=%d top1=%d top3=%d top5=%d  width=%d words=%d quota=%d lam=%g mu=%g  scored=%d" % (
        args.mode, n, hits[1], hits[3], hits[5], args.width, args.words, args.quota, args.lam, args.mu, scorer.count))
    if args.keys:
        for label, values in (("model", model_ms), ("wall", wall_ms)):
            s = latency_summary(values)
            print("  per key %-5s ms: p50 %.1f  p95 %.1f  max %.1f  (n=%d)" % (label, s["p50"], s["p95"], s["max"], s["n"]))
    if args.errors:
        for gold, top in errors:
            print("  %s -> %s" % (gold, " | ".join(top)))


if __name__ == "__main__":
    main()
