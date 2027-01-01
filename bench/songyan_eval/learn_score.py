#!/usr/bin/env python3
"""给“学过的词”测试集打分。

    python3 learn_score.py [--split dev|test] 不教=off.tsv 现在=now.tsv ...

第一个结果是没教过词的（跑分时去掉第四列）。同音句只看它原来就打对的那些还剩多少。
"""
import json
import sys


def read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return {c[0]: c[1].split("\x01") for c in (line.rstrip("\n").split("\t") for line in f)}


def main():
    args = sys.argv[1:]
    split = None
    if args[0] == "--split":
        split, args = args[1], args[2:]
    with open("data/learn.jsonl", encoding="utf-8") as f:
        cases = [json.loads(line) for line in f]
    cases = [c for c in cases if split in (None, c["split"])]
    runs = [(a.split("=", 1)[0], read(a.split("=", 1)[1])) for a in args]
    off = runs[0][1]
    for name, rows in runs:
        cells = []
        for times in (1, 3):
            group = [c for c in cases if c["group"] == "hit" and c["times"] == times and not c["known"]]
            for k in (1, 5):
                cells.append(100 * sum(any(c["word"] in t for t in rows[c["id"]][:k]) for c in group) / len(group))
        kept = []
        for group, times in (("harm", 3), ("rival", 2), ("rival", 8)):
            right = [c for c in cases if (c["group"], c["times"]) == (group, times) and off[c["id"]][0] == c["gold"]]
            kept.append("%d/%d" % (sum(rows[c["id"]][0] == c["gold"] for c in right), len(right)))
        print("%-10s 生词进整句 首选/前五 教1次 %5.1f/%5.1f 教3次 %5.1f/%5.1f | 同音句保住 生造词 %s 真词2次 %s 真词8次 %s" %
              (name, *cells, *kept))


if __name__ == "__main__":
    main()
