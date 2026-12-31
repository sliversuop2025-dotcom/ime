#!/usr/bin/env python3
"""给常用词模拟一处按键错误，统计正确词进前 1、前 5 的比例。

用法：先 cargo build --release，再运行 python3 bench/run_typos.py [-v]
"""
import random
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PIME = ROOT / "core/target/release/pime"
MODEL = ROOT / "models/feather/onnx"

WORDS = [
    ("wenti", "问题"), ("youhua", "优化"), ("shifou", "是否"), ("tuijian", "推荐"), ("zhengque", "正确"),
    ("meiyou", "没有"), ("houxuan", "候选"), ("cuowu", "错误"), ("shuru", "输入"), ("xianzai", "现在"),
    ("daimaku", "代码库"), ("shurukuang", "输入框"), ("danshi", "但是"), ("nihao", "你好"), ("women", "我们"),
    ("shenme", "什么"), ("keyi", "可以"), ("jintian", "今天"), ("gongzuo", "工作"), ("diannao", "电脑"),
    ("xiexie", "谢谢"), ("zhidao", "知道"), ("yinggai", "应该"), ("xuyao", "需要"), ("mingtian", "明天"),
    ("shijian", "时间"), ("yijing", "已经"), ("kaishi", "开始"), ("juede", "觉得"), ("dajia", "大家"),
    ("faxian", "发现"), ("huiyi", "会议"), ("wenjian", "文件"), ("gongsi", "公司"), ("pengyou", "朋友"),
    ("chifan", "吃饭"), ("xiawu", "下午"), ("zhoumo", "周末"), ("anpai", "安排"), ("queren", "确认"),
]

NEAR = dict(zip("qwertyuiopasdfghjklzxcvbnm", [
    "wa", "qes", "wrd", "etf", "ryg", "tuh", "yij", "uok", "ipl", "ol",
    "qsz", "awdxz", "sefcx", "drgvc", "fthbv", "gyjnb", "hukmn", "jilm", "kop",
    "asx", "zsdc", "xdfv", "cfgb", "vghn", "bhjm", "njk",
]))

KINDS = {"sub": "按到邻键", "del": "漏字母", "ins": "多字母", "swap": "打反"}


def typo(rng, keys, kind):
    """在首尾之外的位置制造一处错误。"""
    i = rng.randrange(1, len(keys) - 1)
    if kind == "sub":
        return keys[:i] + rng.choice(NEAR[keys[i]]) + keys[i + 1:]
    if kind == "del":
        return keys[:i] + keys[i + 1:]
    if kind == "ins":
        return keys[:i] + rng.choice(NEAR[keys[i]]) + keys[i:]
    spots = [j for j in range(len(keys) - 1) if keys[j] != keys[j + 1]]
    j = rng.choice([j for j in spots if j >= 1] or spots)
    return keys[:j] + keys[j + 1] + keys[j] + keys[j + 2:]


def candidates(keys):
    out = subprocess.run([PIME, "--model", MODEL, "--no-learn", "--threads", "1", "--keys", keys],
                         capture_output=True, text=True, check=True).stdout.splitlines()
    return [line.split()[1] for line in out[1:6]]


def main():
    verbose = "-v" in sys.argv
    seeds = [7, 2024]
    print(f"{len(WORDS)} 个词，每类 {len(WORDS) * len(seeds)} 次")
    with ThreadPoolExecutor(max_workers=6) as pool:
        for kind, name in KINDS.items():
            cases = []
            for seed in seeds:
                rng = random.Random(seed)
                cases += [(typo(rng, keys, kind), want) for keys, want in WORDS]
            results = list(pool.map(candidates, [keys for keys, _ in cases]))
            top1 = sum(got[:1] == [want] for got, (_, want) in zip(results, cases))
            top5 = sum(want in got for got, (_, want) in zip(results, cases))
            print(f"{name:<6} 前1 {top1 / len(cases):6.1%}   前5 {top5 / len(cases):6.1%}")
            if verbose:
                for got, (keys, want) in zip(results, cases):
                    if want not in got:
                        print(f"    {keys:<12} {want:<5} -> {' '.join(got[:3])}")


if __name__ == "__main__":
    main()
