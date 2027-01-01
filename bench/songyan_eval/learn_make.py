#!/usr/bin/env python3
"""生成“学过的词”测试集：data/learn.jsonl 和 data/learn.tsv（第四列是先教什么）。

    python3 learn_make.py

hit：教一个词库里没有的名字，再放进句首、句中、句尾，看整句里能不能打出来。
harm：从 dev、test 的真实句子里取一个词，教一个同音的生造词，再打原句，看会不会被改坏。
rival：同上，但教的是词库里真有的同音词（公式 / 公事），教 2 次和 8 次。
"""
import json
import random
import struct
from collections import defaultdict

DICT = "../../models/songyan/ice.bin"

NAMES = """芸熙 yun xi|筱茗 xiao ming|梓珩 zi heng|翊涵 yi han|钰琪 yu qi|婧瑜 jing yu|煜宸 yu chen|沐妍 mu yan
昱霖 yu lin|璟雯 jing wen|芷晗 zhi han|皓轩 hao xuan|语桐 yu tong|奕帆 yi fan|歆怡 xin yi|睿哲 rui zhe
王筱茗 wang xiao ming|李昱辰 li yu chen|陈璟瑜 chen jing yu|周芷若兰 zhou zhi ruo lan|赵奕然 zhao yi ran|孙歆玥 sun xin yue
吴梓萌 wu zi meng|郑皓月 zheng hao yue|冯沐阳 feng mu yang|许翊凡 xu yi fan|何语嫣 he yu yan|罗煜祺 luo yu qi|宋婧怡 song jing yi|唐芸菲 tang yun fei
味捷 wei jie|巢步 chao bu|速点单 su dian dan|码尚付 ma shang fu|云膳 yun shan|智厨宝 zhi chu bao|飞单侠 fei dan xia|星禾 xing he
柚见 you jian|鲸选 jing xuan|蜂巧 feng qiao|橙星 cheng xing|麦浪云 mai lang yun|食刻 shi ke|拾味馆 shi wei guan|禾沐 he mu
刚哥 gang ge|涛哥 tao ge|敏姐 min jie|超哥 chao ge|伟叔 wei shu|琳姐 lin jie|阿坤 a kun|小鹿姐 xiao lu jie"""
FRAMES = [("", "", "今天来了", "jintianlaile"), ("我刚才和", "wogangcaihe", "说过了", "shuoguole"),
          ("这个问题可以问一下", "zhegewentikeyiwenyixia", "", "")]


def read_dict():
    with open(DICT, "rb") as f:
        raw = f.read()
    n_syl, n_node, n_entry, _ = struct.unpack_from("<4I", raw, 4)
    syl = [raw[20 + i * 8:28 + i * 8].rstrip(b"\0").decode() for i in range(n_syl)]
    nodes = 20 + n_syl * 8
    entries = nodes + n_node * 20
    blob = entries + (n_entry + 1) * 8
    out = defaultdict(list)

    def words(node, depth, prefix):
        s, count, first, children, _, start, _ = struct.unpack_from("<HHIHHIf", raw, nodes + node * 20)
        here = prefix + ((syl[s],) if node else ())
        for i in range(start, start + count):
            a, freq, b = struct.unpack_from("<IfI", raw, entries + i * 8)
            out[here].append((freq, raw[blob + a:blob + b].decode()))
        if depth:
            for child in range(first, first + children):
                words(child, depth - 1, here)

    words(0, 4, ())
    return out


def homophones(rng, table, split, count, real):
    """真实句子、里面一个词的读音、和它同音的另一个词。"""
    with open(f"data/{split}.jsonl", encoding="utf-8") as f:
        cases = [json.loads(line) for line in f]
    cases = [c for c in cases if c["style"] == "full" and c["level"] == "clause" and len(c["gold"]) == len(c["readings"])]
    rng.shuffle(cases)
    for c in cases:
        spots = []
        for i in range(len(c["gold"]) - 1):
            reading, word = tuple(c["readings"][i:i + 2]), c["gold"][i:i + 2]
            known = {w for _, w in table[reading]}
            if word not in known:
                continue
            if real:
                others = [w for _, w in sorted(table[reading], reverse=True)[:4] if w != word and len(w) == 2]
            else:
                tops = [[w for _, w in sorted(table[(r,)], reverse=True)[:12]] for r in reading]
                others = [a + b for a in tops[0] for b in tops[1] if a + b not in known and a != word[0] and b != word[1]]
            if others:
                spots.append((reading, rng.choice(others)))
        if spots and count:
            count -= 1
            yield (c, *rng.choice(spots))


def main():
    rng = random.Random(7)
    table = read_dict()
    rows = []
    for n, name in enumerate(NAMES.replace("\n", "|").split("|")):
        word, *reading = name.split(" ")
        known = word in {w for _, w in table[tuple(reading)]}
        for times in (1, 3):
            for place, (left, left_keys, right, right_keys) in enumerate(FRAMES):
                rows.append({"id": f"hit-{n}-{times}-{place}", "group": "hit", "times": times, "known": known,
                             "split": "dev" if n % 2 else "test", "input": left_keys + "".join(reading) + right_keys,
                             "gold": left + word + right, "word": word, "context": "",
                             "teach": "%s=%s*%d" % ("".join(reading), "|".join(word), times)})
    for group, sizes, all_times in (("harm", (("dev", 100), ("test", 250)), (3,)), ("rival", (("dev", 100), ("test", 150)), (2, 8))):
        for split, count in sizes:
            for c, reading, other in homophones(rng, table, split, count, group == "rival"):
                for times in all_times:
                    rows.append({"id": f"{group}-{times}-{c['id']}", "group": group, "times": times, "split": split,
                                 "input": c["input"], "gold": c["gold"], "word": other, "context": c["context"],
                                 "teach": "%s=%s*%d" % ("".join(reading), "|".join(other), times)})
    with open("data/learn.jsonl", "w", encoding="utf-8") as f, open("data/learn.tsv", "w", encoding="utf-8") as t:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
            t.write("\t".join([r["id"], r["input"], r["context"].replace("\t", " ").replace("\n", " "), r["teach"]]) + "\n")
    print({k: sum(r["group"] == k for r in rows) for k in ("hit", "harm", "rival")})


if __name__ == "__main__":
    main()
