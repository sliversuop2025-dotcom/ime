#!/usr/bin/env python3
"""把导出的 Slack 语料（tools/export_slack_corpus.py）做成全拼用例。数据只留本机。

    python3 slack_make.py ../../corpus/slack.jsonl ../../corpus/slack

写出 `<前缀>_dev.jsonl/.tsv`（时间靠前的 80% 消息）和 `<前缀>_test.jsonl/.tsv`（最后 20%）。
格式和 data/test.jsonl 一样，可以直接交给跑分器、score.py 和 typo_make.py。

一条用例是消息里一段连续的汉字（2 到 20 个字），上文是同一条消息里它前面的内容——
也就是打这段字时光标前面有什么。拼音由 pypinyin 标注，多音字偶尔标错，那几条的答案引擎打不出来。
需要 pypinyin。
"""
import json
import re
import sys

from pypinyin import lazy_pinyin

HAN_RUN = re.compile(r"[\u4e00-\u9fff]+")
MIN_CHARS, MAX_CHARS = 2, 20
# 引擎一次最多接 64 个键。
MAX_KEYS = 64
CONTEXT_CHARS = 64
DEV_SHARE = 0.8


def cases_of(index, message):
    text = message["text"]
    for n, match in enumerate(HAN_RUN.finditer(text)):
        gold = match.group()
        if not MIN_CHARS <= len(gold) <= MAX_CHARS:
            continue
        readings = lazy_pinyin(gold)
        keys = "".join(readings)
        if len(readings) != len(gold) or not keys.isascii() or not keys.isalpha() or len(keys) > MAX_KEYS:
            continue
        # 换行前面的内容和这一行关系不大，上文只取本行。
        context = text[:match.start()].rsplit("\n", 1)[-1][-CONTEXT_CHARS:]
        yield {
            "id": f"s-{index:04d}.{n}",
            "level": "word" if len(gold) <= 4 else "clause",
            "style": "full",
            "input": keys,
            "gold": gold,
            "syllables": len(gold),
            "readings": readings,
            "context": context,
        }


def write(prefix, cases):
    with open(prefix + ".jsonl", "w", encoding="utf-8") as f:
        f.writelines(json.dumps(c, ensure_ascii=False) + "\n" for c in cases)
    with open(prefix + ".tsv", "w", encoding="utf-8") as f:
        for c in cases:
            f.write(f"{c['id']}\t{c['input']}\t{c['context'].replace(chr(9), ' ')}\n")
    print(f"{len(cases)} 条 -> {prefix}.jsonl / .tsv")


def main():
    source, prefix = sys.argv[1], sys.argv[2]
    with open(source, encoding="utf-8") as f:
        messages = [json.loads(line) for line in f]
    cut = int(len(messages) * DEV_SHARE)
    seen = set()
    parts = {"dev": [], "test": []}
    for index, message in enumerate(messages):
        for case in cases_of(index, message):
            key = (case["context"], case["gold"])
            if key not in seen:
                seen.add(key)
                parts["dev" if index < cut else "test"].append(case)
    for name, cases in parts.items():
        write(f"{prefix}_{name}", cases)


if __name__ == "__main__":
    main()
