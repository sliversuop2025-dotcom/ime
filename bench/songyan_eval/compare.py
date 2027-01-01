#!/usr/bin/env python3
"""几种配置在同一批用例上的首选 / 前五和逐键耗时，按场景分组。

    python3 compare.py <用例.jsonl> <名字>=<结果.tsv>[,<结果2.tsv>...] ...

结果文件是跑分器的输出（带不带 `--sources` 都行），一个配置可以给几份拼起来。
只统计所有配置都有结果的用例。用例带 `kind`（typo_make.py 造的）时再按错误种类和长度分组。
"""
import json
import sys

KINDS = {"sub": "按到邻键", "del": "漏字母", "ins": "多字母", "swap": "打反"}
STYLES = {"full": "全拼", "mixed": "混打", "initials": "首字母"}
LEVELS = {"clause": "整句", "word": "词语"}
LENGTHS = (("4-10 键", 4, 10), ("11-24 键", 11, 24), ("25 键以上", 25, 999))


def load(spec):
    name, paths = spec.split("=", 1)
    rows = {}
    for path in paths.split(","):
        # 候选偶尔带半个汉字（引擎按字节截断的上文），读不出的字节换掉，不影响比对。
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                cols = line.rstrip("\n").split("\t")
                if len(cols) < 3:
                    continue
                try:
                    ms = [float(x) for x in cols[2].split(",") if x]
                except ValueError:
                    # 进程中途被杀时两行会粘在一起，这种行不算。
                    continue
                rows[cols[0]] = ([c for c in cols[1].split("\x01") if c], ms)
    return name, rows


def percentile(values, p):
    values = sorted(values)
    return values[min(len(values) - 1, int(len(values) * p))] if values else 0.0


def groups_of(cases):
    yield "全部", cases
    if any("kind" in c for c in cases):
        for kind, name in KINDS.items():
            yield name, [c for c in cases if c.get("kind") == kind]
        for name, lo, hi in LENGTHS:
            yield name, [c for c in cases if lo <= len(c.get("clean", c["input"])) <= hi]
    for level, level_name in LEVELS.items():
        for style, style_name in STYLES.items():
            for context, context_name in ((True, "有上文"), (False, "无上文")):
                group = [c for c in cases if c["level"] == level and c["style"] == style
                         and bool(c["context"].strip()) == context]
                yield f"{level_name}{style_name} {context_name}", group


def main():
    with open(sys.argv[1], encoding="utf-8") as f:
        cases = [json.loads(line) for line in f]
    runs = [load(spec) for spec in sys.argv[2:]]
    cases = [c for c in cases if all(c["id"] in rows for _, rows in runs)]
    print("%-16s %5s  %s" % ("首选 / 前五 %", "条数", "  ".join("%13s" % name for name, _ in runs)))
    for name, group in groups_of(cases):
        if not group:
            continue
        cells = []
        for _, rows in runs:
            top1 = sum(rows[c["id"]][0][:1] == [c["gold"]] for c in group)
            top5 = sum(c["gold"] in rows[c["id"]][0][:5] for c in group)
            cells.append("%5.1f / %5.1f" % (100 * top1 / len(group), 100 * top5 / len(group)))
        print("%-16s %5d  %s" % (name, len(group), "  ".join(cells)))
    for label, lo, hi in (("每键毫秒 1-24 键", 0, 24), ("每键毫秒 25 键起", 24, 999)):
        cells = []
        for _, rows in runs:
            ms = [v for c in cases for v in rows[c["id"]][1][lo:hi]]
            cells.append("%5.1f / %5.1f" % (percentile(ms, 0.5), percentile(ms, 0.95)) if ms else "      -      ")
        print("%-16s %5s  %s   (p50 / p95)" % (label, "", "  ".join(cells)))


if __name__ == "__main__":
    main()
