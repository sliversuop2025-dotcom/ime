#!/usr/bin/env python3
"""打错一处的用例：按错误种类和按键长度统计前 1、前 5。

    python3 typo_score.py data/typo_dev.jsonl run.tsv [more.tsv ...]

每个结果文件一列。再给 `--clean 原用例.jsonl 原结果.tsv` 时，加一行不打错时的准确率作参照。
"""
import json
import sys



def read(path):
    """结果文件：id、候选（\x01 分隔）、每键毫秒，可能还有一列候选来源。只用前两列。"""
    rows = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            cols = line.rstrip("\n").split("\t")
            if len(cols) >= 2:
                rows[cols[0]] = ([c for c in cols[1].split("\x01") if c],)
    return rows


NAMES = {"sub": "按到邻键", "del": "漏字母", "ins": "多字母", "swap": "打反"}
LENGTHS = (("4-10 键", 4, 10), ("11-24 键", 11, 24), ("25 键以上", 25, 999))


def rate(cases, rows):
    done = [c for c in cases if c["id"] in rows]
    if not done:
        return "      -      "
    top1 = sum(rows[c["id"]][0][:1] == [c["gold"]] for c in done)
    top5 = sum(c["gold"] in rows[c["id"]][0][:5] for c in done)
    return "%5.1f / %5.1f" % (100 * top1 / len(done), 100 * top5 / len(done))


def main():
    args = sys.argv[1:]
    clean = None
    if "--clean" in args:
        i = args.index("--clean")
        clean = (args[i + 1], args[i + 2])
        del args[i:i + 3]
    cases = [json.loads(l) for l in open(args[0], encoding="utf-8")]
    runs = [(path, read(path)) for path in args[1:]]
    for n, (path, _) in enumerate(runs):
        print(f"[{n}] {path}")
    groups = [("全部", cases)]
    groups += [(NAMES[k], [c for c in cases if c["kind"] == k]) for k in NAMES]
    groups += [(name, [c for c in cases if lo <= len(c["clean"]) <= hi]) for name, lo, hi in LENGTHS]
    groups += [("词语", [c for c in cases if c["level"] == "word"]), ("整句", [c for c in cases if c["level"] == "clause"])]
    print("%-10s %5s  %s" % ("首选/前五 %", "条数", "  ".join("     [%d]     " % n for n in range(len(runs)))))
    for name, group in groups:
        print("%-10s %5d  %s" % (name, len(group), "  ".join(rate(group, rows) for _, rows in runs)))
    if clean:
        originals = [json.loads(l) for l in open(clean[0], encoding="utf-8")]
        used = {c["id"].rsplit("#", 1)[0] for c in cases}
        originals = [c for c in originals if c["id"] in used]
        print("%-10s %5d  %s" % ("不打错", len(originals), rate(originals, read(clean[1]))))


if __name__ == "__main__":
    main()
