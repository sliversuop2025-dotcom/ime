#!/usr/bin/env python3
"""从测试集的全拼用例造出"打错一处"的用例，四种错各一份。

    python3 typo_make.py data/dev.jsonl data/typo_dev
    python3 typo_make.py data/test.jsonl data/typo_test

写出 `<前缀>.jsonl`（给 typo_score.py）和 `<前缀>.tsv`（给跑分器）。
错误是模拟的：位置均匀随机（不动第一个字母），按到邻键和多打的字母取自 QWERTY 相邻键。
造出来的串偶尔恰好是另一句通顺的拼音，那几条的"正确答案"本身有歧义，没有剔除。
"""
import json
import random
import sys

NEAR = dict(zip("qwertyuiopasdfghjklzxcvbnm", [
    "wa", "qes", "wrd", "etf", "ryg", "tuh", "yij", "uok", "ipl", "ol",
    "qsz", "awdxz", "sefcx", "drgvc", "fthbv", "gyjnb", "hukmn", "jilm", "kop",
    "asx", "zsdc", "xdfv", "cfgb", "vghn", "bhjm", "njk",
]))
KINDS = ("sub", "del", "ins", "swap")
# 引擎只在 4 到 24 个字母时纠错；更长的也造，用来看长句的情况。
MIN_KEYS = 4


def typo(rng, keys, kind):
    i = rng.randrange(1, len(keys))
    if kind == "sub":
        return keys[:i] + rng.choice(NEAR[keys[i]]) + keys[i + 1:]
    if kind == "del":
        return keys[:i] + keys[i + 1:]
    if kind == "ins":
        # 一半是带到旁边的键，一半是同一个键按了两下。
        extra = rng.choice(NEAR[keys[i]]) if rng.random() < 0.5 else keys[i]
        return keys[:i] + extra + keys[i:]
    spots = [j for j in range(1, len(keys) - 1) if keys[j] != keys[j + 1]]
    if not spots:
        return None
    j = rng.choice(spots)
    return keys[:j] + keys[j + 1] + keys[j] + keys[j + 2:]


def main():
    source, prefix = sys.argv[1], sys.argv[2]
    rng = random.Random(20261231)
    cases = []
    with open(source, encoding="utf-8") as f:
        for line in f:
            case = json.loads(line)
            keys = case["input"]
            if case["style"] != "full" or len(keys) < MIN_KEYS or not keys.isalpha():
                continue
            for kind in KINDS:
                typed = typo(rng, keys, kind)
                if typed is None or typed == keys:
                    continue
                cases.append({**case, "id": f"{case['id']}#{kind}", "kind": kind, "clean": keys, "input": typed})
    with open(prefix + ".jsonl", "w", encoding="utf-8") as f:
        f.writelines(json.dumps(c, ensure_ascii=False) + "\n" for c in cases)
    with open(prefix + ".tsv", "w", encoding="utf-8") as f:
        for c in cases:
            context = c["context"].replace("\t", " ").replace("\n", " ")
            f.write(f"{c['id']}\t{c['input']}\t{context}\n")
    print(f"{len(cases)} 条 -> {prefix}.jsonl / .tsv")


if __name__ == "__main__":
    main()
