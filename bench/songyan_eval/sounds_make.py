#!/usr/bin/env python3
"""生成模糊音测试集 data/sounds.tsv：把真实句子里能混的音全部打成另一个，每类 20 条。

    python3 sounds_make.py
    songyan_eval --fast --sounds 2047 < data/sounds.tsv > out.tsv
    python3 sounds_make.py --score out.tsv

只有原句本来就能打对（data/sounds_clean.tsv 跑出来首选正确）的用例才说明问题，
打分时用 --clean 给出那次结果。
"""
import json
import random
import re
import sys

INITIALS = [("z", "zh"), ("c", "ch"), ("s", "sh"), ("n", "l"), ("f", "h"), ("r", "l")]
FINALS = [("an", "ang"), ("en", "eng"), ("in", "ing"), ("ian", "iang"), ("uan", "uang")]


def swap(syllable, pair, initial):
    head, tail = re.fullmatch(r"([^aeiouv]*)(.*)", syllable).groups()
    part = head if initial else tail
    if part not in pair:
        return syllable
    other = pair[1 - pair.index(part)]
    return other + tail if initial else head + other


def make():
    rng = random.Random(11)
    with open("data/dev.jsonl", encoding="utf-8") as f:
        cases = [c for c in map(json.loads, f) if c["level"] == "clause"]
    seen = {c["gold"]: c for c in cases}
    cases = list(seen.values())
    with open("data/sounds.tsv", "w", encoding="utf-8") as t, open("data/sounds_clean.tsv", "w", encoding="utf-8") as o:
        for initial, pairs in ((True, INITIALS), (False, FINALS)):
            for pair in pairs:
                rng.shuffle(cases)
                left = 20
                for c in cases:
                    typed = [swap(s, pair, initial) for s in c["readings"]]
                    if typed == c["readings"] or not left:
                        continue
                    left -= 1
                    name = f"{pair[0]}-{pair[1]}@{c['gold']}@{left}"
                    context = c["context"].replace("\t", " ").replace("\n", " ")
                    # 音节之间不加分隔符，和真实打字一样。
                    t.write(f"{name}\t{''.join(typed)}\t{context}\n")
                    o.write(f"{name}\t{''.join(c['readings'])}\t{context}\n")


def read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return {c[0]: c[1].split("\x01") for c in (line.rstrip("\n").split("\t") for line in f)}


def score(args):
    clean = read(args[args.index("--clean") + 1]) if "--clean" in args else None
    rows = read(args[args.index("--score") + 1])
    groups = {}
    for name, texts in rows.items():
        kind, gold, _ = name.split("@")
        if clean is None or clean[name][0] == gold:
            groups.setdefault(kind, []).append((texts[0] == gold, gold in texts[:5]))
    groups["合计"] = [hit for hits in groups.values() for hit in hits]
    for kind, hits in groups.items():
        print("%-9s %3d 条  首选 %5.1f  前五 %5.1f" % (kind, len(hits), *(100 * sum(h[i] for h in hits) / len(hits) for i in (0, 1))))


if __name__ == "__main__":
    score(sys.argv) if "--score" in sys.argv else make()
