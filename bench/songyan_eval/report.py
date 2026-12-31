"""汇总准确率和耗时。

    python report.py acc <test.jsonl> <名字>=<结果1.tsv>[,<结果2.tsv>...] ...
    python report.py lat <名字>=<结果.tsv>[,...] ...

`acc` 只在各组结果都有的用例上比较。
"""
import json
import sys

from score import ORDER, percentile, read


def load(spec):
    name, paths = spec.split("=", 1)
    rows = {}
    for path in paths.split(","):
        rows.update(read(path))
    rows.pop("warm", None)
    return name, rows


def accuracy(cases_path, specs):
    with open(cases_path, encoding="utf-8") as f:
        cases = [json.loads(line) for line in f]
    runs = [load(s) for s in specs]
    cases = [c for c in cases if all(c["id"] in rows for _, rows in runs)]
    groups = [("全部", cases)]
    for level, style, context in ORDER:
        group = [c for c in cases if c["level"] == level and c["style"] == style
                 and (context is None or bool(c["context"]) == context)]
        if group:
            suffix = "" if context is None else (" ctx" if context else " noctx")
            groups.append((f"{level} {style}{suffix}", group))
    print(f"{'group':<22} {'n':>5}  " + "  ".join(f"{name:>16}" for name, _ in runs))
    for label, group in groups:
        cells = []
        for _, rows in runs:
            top1 = sum(rows[c["id"]][0][:1] == [c["gold"]] for c in group)
            top5 = sum(c["gold"] in rows[c["id"]][0][:5] for c in group)
            cells.append(f"{100 * top1 / len(group):6.1f} / {100 * top5 / len(group):5.1f}")
        print(f"{label:<22} {len(group):>5}  " + "  ".join(f"{c:>16}" for c in cells))


def latency(specs):
    for name, rows in map(load, specs):
        values = [v for _, timings in rows.values() for v in timings[0]]
        print(f"{name:<24} keys {len(values):>6}  p50 {percentile(values, 0.5):6.1f}  "
              f"p95 {percentile(values, 0.95):6.1f}  p99 {percentile(values, 0.99):6.1f}  max {max(values):7.1f}")


if __name__ == "__main__":
    if sys.argv[1] == "acc":
        accuracy(sys.argv[2], sys.argv[3:])
    else:
        latency(sys.argv[2:])
