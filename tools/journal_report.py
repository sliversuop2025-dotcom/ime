#!/usr/bin/env python3
"""统计输入日志，并导出成评测用例。

    python3 tools/journal_report.py [events.jsonl ...] [--cases out.tsv]

不给日志路径时读 macOS 上的默认位置。`--cases` 写出和 bench/cases_pinyin.tsv
相同的三列（上文、拼音、正确结果），只收全拼完整、上屏后没被删掉的汉字结果。
"""
import argparse
import json
import os
import re
import sys
from collections import Counter

DEFAULT_DIR = os.path.expanduser("~/Library/Application Support/PinyinIME")
HAN = re.compile("[\u3400-\u9fff]+")
TOP_MISSES = 20


def load(paths):
    events = []
    broken = 0
    for path in paths:
        with open(path, encoding="utf-8") as f:
            for line in f:
                if not line.strip():
                    continue
                try:
                    events.append(json.loads(line))
                except json.JSONDecodeError:
                    broken += 1
    if broken:
        print(f"跳过 {broken} 行读不出来的内容", file=sys.stderr)
    return events


def chosen_commits(events):
    """用户自己完成的上屏：选词或标点带出，不含输入法收尾、原文回车。"""
    return [e for e in events if e["type"] == "commit" and e["end"] in ("select", "punct")]


def first_choice(commit):
    picks = commit["picks"]
    return len(picks) == 1 and picks[0]["rank"] == 0


def percent(part, whole):
    return f"{part / whole:.1%}" if whole else "-"


def report(events):
    types = Counter(e["type"] for e in events)
    commits = chosen_commits(events)
    erased = {e["ref"] for e in events if e["type"] == "erase"}
    print(f"事件 {len(events)} 条：" + "，".join(f"{k} {v}" for k, v in sorted(types.items())))
    print(f"选词上屏 {len(commits)} 次")
    hit = sum(1 for c in commits if first_choice(c) and c["id"] not in erased)
    print(f"  首选就对 {hit}（{percent(hit, len(commits))}）")
    tags = Counter(tag for c in commits for tag in c["tags"])
    for tag, name in (("not_first", "选了非首选"), ("abbrev", "简拼"), ("split", "分几次拼"), ("retype", "改过重打")):
        print(f"  {name} {tags[tag]}（{percent(tags[tag], len(commits))}）")
    print(f"  上屏后整段删掉 {sum(1 for c in commits if c['id'] in erased)}")
    for layout, count in Counter(c["layout"] for c in commits).most_common():
        right = sum(1 for c in commits if c["layout"] == layout and first_choice(c) and c["id"] not in erased)
        print(f"  {layout}: {count} 次，首选就对 {percent(right, count)}")

    misses = Counter((c["keys"], c["text"]) for c in commits if not first_choice(c))
    if misses:
        print("\n最常没排到第一的（按键 -> 结果，次数）")
        for (keys, text), count in misses.most_common(TOP_MISSES):
            print(f"  {keys} -> {text}  {count}")
    wrong = slips([c for c in commits if c["id"] not in erased])
    if wrong:
        print("\n常按错的键（想按 -> 实际按，次数；开了模糊音时 n/l 这类也算在内）")
        for (wanted, typed), count in wrong.most_common(TOP_MISSES):
            print(f"  {wanted} -> {typed}  {count}")
    dropped = Counter(e["keys"] for e in events if e["type"] == "abandon")
    if dropped:
        print("\n最常打一半放弃的按键")
        for keys, count in dropped.most_common(TOP_MISSES):
            print(f"  {keys}  {count}")


def slips(commits):
    """从用户认可的结果里数出“想按 -> 实际按”，只看长度相同、差一个键的。"""
    found = Counter()
    for pick in (p for c in commits for p in c["picks"]):
        typed, wanted = pick["keys"].replace("'", ""), pick["pinyin"].replace(" ", "")
        if len(typed) != len(wanted) or not typed.isalpha() or not wanted.isalpha():
            continue
        wrong = [(w, t) for t, w in zip(typed, wanted) if t != w]
        if len(wrong) == 1:
            found[wrong[0]] += 1
    return found


def export_cases(events, path):
    erased = {e["ref"] for e in events if e["type"] == "erase"}
    rows = []
    seen = set()
    for commit in chosen_commits(events):
        pinyin = " ".join(p["pinyin"] for p in commit["picks"])
        if commit["id"] in erased or "*" in pinyin or not HAN.fullmatch(commit["text"]):
            continue
        if len(pinyin.split()) != len(commit["text"]):
            continue
        row = (commit["context"].replace("\t", " ").replace("\n", " "), pinyin, commit["text"])
        if row not in seen:
            seen.add(row)
            rows.append(row)
    with open(path, "w", encoding="utf-8") as f:
        f.writelines("\t".join(row) + "\n" for row in rows)
    print(f"\n写出 {len(rows)} 条用例到 {path}")


def main():
    parser = argparse.ArgumentParser(description="统计输入日志，导出评测用例。")
    parser.add_argument("logs", nargs="*", help="events.jsonl 或导出的日志")
    parser.add_argument("--cases", help="把正确结果导出成评测用例")
    args = parser.parse_args()
    paths = args.logs or [
        p for p in (os.path.join(DEFAULT_DIR, n) for n in ("events.1.jsonl", "events.jsonl")) if os.path.exists(p)
    ]
    if not paths:
        sys.exit("没有找到输入日志")
    events = load(paths)
    report(events)
    if args.cases:
        export_cases(events, args.cases)


if __name__ == "__main__":
    main()
