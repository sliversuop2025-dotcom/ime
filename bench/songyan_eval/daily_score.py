"""日常测试集打分。运行结果要用 `songyan_eval --sources` 生成。

    python daily_score.py cases.jsonl 名称=run.tsv ...            分组准确率、误纠和耗时
    python daily_score.py cases.jsonl --diff a.tsv b.tsv          首选发生变化的用例
    加 --split dev 或 --split test 只看一部分。
"""
import json
import sys

GROUPS = ["short", "long", "reply", "after_en", "english", "initials", "mixed", "typo", "typo2"]


def read(path):
    rows = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            cols = line.rstrip("\n").split("\t")
            sources = cols[3].split(",") if len(cols) > 3 else []
            rows[cols[0]] = (cols[1].split("\x01"), [float(x) for x in cols[2].split(",") if x], sources)
    return rows


def percentile(values, p):
    values = sorted(values)
    return values[min(len(values) - 1, int(len(values) * p))] if values else 0.0


def hit(case, row, k):
    return case["gold"] in row[0][:k]


def fixed_first(case, row):
    """首选是纠错插进来的，而且不是正确答案。"""
    return row[2][:1] == ["fix"] and row[0][:1] != [case["gold"]]


def report(cases, name, rows):
    done = [c for c in cases if c["id"] in rows]
    print("==", name)
    print("  %-10s %4s %7s %7s %7s %7s" % ("group", "n", "top1", "top2", "top5", "误纠首位"))
    clean = [c for c in done if not c["group"].startswith("typo")]
    for label, group in [(g, [c for c in done if c["group"] == g]) for g in GROUPS] + [("正确输入", clean)]:
        if not group:
            continue
        rates = [100 * sum(hit(c, rows[c["id"]], k) for c in group) / len(group) for k in (1, 2, 5)]
        wrong = sum(fixed_first(c, rows[c["id"]]) for c in group)
        print("  %-10s %4d %6.1f%% %6.1f%% %6.1f%% %5d" % (label, len(group), *rates, wrong))
    typo = [c for c in done if c["group"] == "typo"]
    for key, values in (("kind", ["neighbor", "swap", "missing", "extra"]), ("parsable", [True, False])):
        for value in values:
            group = [c for c in typo if c[key] == value]
            if group:
                top2 = sum(hit(c, rows[c["id"]], 2) for c in group)
                print("  typo %s=%-9s n=%-3d top2 %5.1f%%" % (key, value, len(group), 100 * top2 / len(group)))
    ms = [t for c in done for t in rows[c["id"]][1]]
    print("  每键 ms p50 %.2f  p95 %.2f  p99 %.2f  (%d 键)" % (
        percentile(ms, 0.5), percentile(ms, 0.95), percentile(ms, 0.99), len(ms)))


def diff(cases, before, after):
    lost, gained = [], []
    for c in cases:
        if c["id"] in before and c["id"] in after:
            a, b = before[c["id"]][0][0], after[c["id"]][0][0]
            if a != b and c["gold"] in (a, b):
                (lost if a == c["gold"] else gained).append((c, a, b))
    for title, rows in (("原来对、现在错", lost), ("原来错、现在对", gained)):
        print("== %s: %d" % (title, len(rows)))
        for c, a, b in rows:
            print("  %-9s %-28s %s -> %s" % (c["group"], c["input"], a, b))


def main():
    args = sys.argv[1:]
    split = None
    if "--split" in args:
        at = args.index("--split")
        split = args[at + 1]
        del args[at:at + 2]
    cases = [json.loads(line) for line in open(args[0], encoding="utf-8")]
    if split:
        cases = [c for c in cases if c["split"] == split]
    if args[1] == "--diff":
        diff(cases, read(args[2]), read(args[3]))
        return
    for arg in args[1:]:
        name, path = arg.split("=", 1)
        report(cases, name, read(path))


if __name__ == "__main__":
    main()
