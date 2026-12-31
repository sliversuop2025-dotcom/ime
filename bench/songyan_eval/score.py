"""Top-1 / top-5 accuracy by stratum and per-key latency of runner outputs.

    python score.py cases.jsonl run.tsv [more.tsv ...]
"""
import json
import sys

ORDER = [("clause", "full", True), ("clause", "full", False), ("clause", "mixed", None),
         ("clause", "initials", None), ("word", "full", None), ("word", "mixed", None), ("word", "initials", None)]


def read(path):
    rows = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            if not line.endswith("\n"):
                continue
            cols = line.rstrip("\n").split("\t")
            rows[cols[0]] = ([c for c in cols[1].split("\x01") if c],
                             [[float(x) for x in c.split(",") if x] for c in cols[2:]])
    return rows


def percentile(values, p):
    values = sorted(values)
    return values[min(len(values) - 1, int(len(values) * p))] if values else 0.0


def main():
    cases = [json.loads(l) for l in open(sys.argv[1], encoding="utf-8")]
    for path in sys.argv[2:]:
        rows = read(path)
        print("==", path)
        done = [c for c in cases if c["id"] in rows]
        for level, style, context in ORDER:
            group = [c for c in done if c["level"] == level and c["style"] == style
                     and (context is None or bool(c["context"]) == context)]
            if not group:
                continue
            top1 = sum(rows[c["id"]][0][:1] == [c["gold"]] for c in group)
            top5 = sum(c["gold"] in rows[c["id"]][0][:5] for c in group)
            name = "%s %s%s" % (level, style, "" if context is None else (" ctx" if context else " noctx"))
            print("  %-22s n=%-4d top1 %5.1f%%  top5 %5.1f%%" % (name, len(group), 100 * top1 / len(group), 100 * top5 / len(group)))
        top1 = sum(rows[c["id"]][0][:1] == [c["gold"]] for c in done)
        print("  %-22s n=%-4d top1 %5.1f%%" % ("all", len(done), 100 * top1 / max(len(done), 1)))
        for i, label in enumerate(("per key", "scorer", "grammar")):
            values = [v for c in done for t in rows[c["id"]][1][i:i + 1] for v in t]
            if values:
                print("  %-8s ms p50 %6.2f  p95 %6.2f  p99 %6.2f  (%d keys)" % (
                    label, percentile(values, 0.5), percentile(values, 0.95), percentile(values, 0.99), len(values)))


if __name__ == "__main__":
    main()
