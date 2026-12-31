"""从本机的 AI 对话记录里抽日常用语，生成测试集。数据只留本机，不提交。

    python daily_make.py ~/.cursor/projects data/daily

需要 pypinyin 和 jieba。
"""
import collections
import glob
import hashlib
import json
import logging
import os
import random
import re
import sys

import jieba
import jieba.posseg
from pypinyin import lazy_pinyin
from pypinyin.constants import PINYIN_DICT
from pypinyin.style import convert
from pypinyin import Style

jieba.setLogLevel(logging.ERROR)

HAN = r"\u4e00-\u9fff"
CLAUSE_BREAK = r"[，。！？、；：,!?;:（）()\[\]【】“”\"\n]+|\.(?=\s|$)"
SENSITIVE = re.compile(
    "绩效|晋升|离职|裁员|薪|工资|面试|简历|候选人|评价|缺乏|缺失|短板|述职|汇报对象|密码|账号|账户|口令|密钥|token|password|secret|身份证|手机号|邮箱|发票",
    re.I,
)
NOT_TYPED = re.compile(r"https?://|```|@|\d{1,3}(\.\d{1,3}){3}|/[\w.-]+/|[A-Za-z0-9_-]{24,}|<[^>]+>|\t")
NEIGHBORS = ["qwsz", "vghn", "xdfv", "serfcx", "wsdr", "drtgvc", "ftyhbv", "gyujnb", "ujko", "huikmn", "jiolm", "kop", "njk",
             "bhjm", "iklp", "ol", "wa", "edft", "awedxz", "rfgy", "yhji", "cfgb", "qase", "zsdc", "tghu", "asx"]
T9 = str.maketrans("abcdefghijklmnopqrstuvwxyz", "22233344455566677778889999")


def messages(root):
    seen = set()
    for path in sorted(glob.glob(os.path.join(root, "*/agent-transcripts/*/*.jsonl"))):
        for line in open(path, errors="ignore", encoding="utf-8"):
            try:
                event = json.loads(line)
            except ValueError:
                continue
            if event.get("role") != "user":
                continue
            content = event.get("message", {}).get("content", [])
            if not isinstance(content, list):
                continue
            text = "".join(x.get("text", "") for x in content if isinstance(x, dict) and x.get("type") == "text")
            for query in re.findall(r"<user_query>(.*?)</user_query>", text, re.S):
                query = query.strip()
                if query in seen:
                    continue
                seen.add(query)
                if len(query) > 200 or query.count("\n") > 3 or not re.search("[%s]" % HAN, query):
                    continue
                if NOT_TYPED.search(query) or SENSITIVE.search(query):
                    continue
                if any(w.flag == "nr" and len(w.word) >= 2 for w in jieba.posseg.cut(query)):
                    continue
                yield query


def corpus(root, out):
    """对话记录一直在增加，第一次抽完就固定下来，删掉这个文件才会重新抽。"""
    path = os.path.join(out, "corpus.jsonl")
    if not os.path.exists(path):
        os.makedirs(out, exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            f.writelines(json.dumps(m, ensure_ascii=False) + "\n" for m in messages(root))
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f]


def clauses(message):
    """(分句, 它前面的原文)。"""
    at = 0
    for match in list(re.finditer(CLAUSE_BREAK, message)) + [None]:
        end = match.start() if match else len(message)
        part = message[at:end].strip()
        if part:
            yield part, flat(message[:message.index(part, at)])
        at = match.end() if match else end


def flat(text):
    return re.sub(r"\s+", " ", text)[-64:]


def is_han(text):
    return re.fullmatch("[%s]+" % HAN, text) is not None


def syllables(text):
    return lazy_pinyin(text)


def all_syllables():
    found = set()
    for value in PINYIN_DICT.values():
        for reading in value.split(","):
            found.add(convert(reading, Style.NORMAL, True))
    return {s.replace("ü", "v") for s in found} - {"m", "n", "ng", "hm", "hng", ""}


def parses(keys, table):
    ok = [True] + [False] * len(keys)
    for end in range(1, len(keys) + 1):
        ok[end] = any(ok[start] and keys[start:end] in table for start in range(max(0, end - 6), end))
    return ok[-1]


def mistype(readings, kind, rng):
    """在某个两字母以上的音节里按错一处，返回整串按键。"""
    spans, at = [], 0
    for s in readings:
        spans.append((at, at + len(s)))
        at += len(s)
    keys = "".join(readings)
    start, end = rng.choice([s for s in spans if s[1] - s[0] >= 2] or spans)
    i = rng.randrange(start, end)
    if kind == "neighbor":
        return keys[:i] + rng.choice(NEIGHBORS[ord(keys[i]) - 97]) + keys[i + 1:]
    if kind == "swap":
        i = min(i, len(keys) - 2)
        return keys[:i] + keys[i + 1] + keys[i] + keys[i + 2:]
    if kind == "missing":
        return keys[:i] + keys[i + 1:]
    return keys[:i] + rng.choice(NEIGHBORS[ord(keys[i]) - 97] + keys[i]) + keys[i:]


def main():
    root, out = sys.argv[1], sys.argv[2]
    rng = random.Random(20261231)
    table = all_syllables()
    short, long, replies, after_english, english = {}, {}, {}, {}, {}
    words = collections.Counter()
    total = 0
    for message in corpus(root, out):
        total += 1
        if is_han(message) and 2 <= len(message) <= 6:
            replies.setdefault(message, "")
        for part, before in clauses(message):
            if is_han(part):
                words.update(w for w in jieba.cut(part) if 2 <= len(w) <= 4)
                if 4 <= len(part) <= 11:
                    short.setdefault(part, before)
                elif 12 <= len(part) <= 24:
                    long.setdefault(part, before)
                elif len(part) <= 3 and not before:
                    replies.setdefault(part, "")
        for match in re.finditer("[%s]{2,16}" % HAN, message):
            before = flat(message[:match.start()])
            if re.search("[A-Za-z]{2,}", before):
                after_english.setdefault(match.group(), before)
        for match in re.finditer("(?<![A-Za-z0-9_.-])[A-Za-z]{4,16}(?![A-Za-z0-9_.-])", message):
            before = flat(message[:match.start()])
            if re.search("[%s]" % HAN, before):
                english.setdefault(match.group().lower(), before)

    def pick(pool, n):
        keys = sorted(pool)
        rng.shuffle(keys)
        return [(k, pool[k]) for k in keys[:n]]

    cases = []

    def add(group, gold, context, keys, **extra):
        split = "dev" if int(hashlib.md5(gold.encode()).hexdigest(), 16) % 3 == 0 else "test"
        cases.append(dict(id="%s-%04d" % (group, len(cases)), group=group, gold=gold, context=context, input=keys,
                          split=split, **extra))

    groups = [("short", pick(short, 200)), ("long", pick(long, 80))]
    weights = [w for w in words if is_han(w) and w not in replies]
    frequent = dict.fromkeys(sorted(weights, key=lambda w: (-words[w], w))[:400], "")
    groups.append(("reply", pick(replies, 40) + pick(frequent, 40)))
    groups.append(("after_en", pick(after_english, 50)))
    for group, rows in groups:
        for gold, context in rows:
            add(group, gold, context, "".join(syllables(gold)))
    for gold, context in pick(english, 50):
        add("english", gold, context, gold)

    used = {gold for _, rows in groups for gold, _ in rows}
    spare = {k: v for k, v in short.items() if k not in used}
    for i, (gold, context) in enumerate(pick(spare, 40)):
        parts = syllables(gold)
        keys = [p[0] if i % 2 == 0 or rng.random() < 0.5 else p for p in parts]
        add("initials" if i % 2 == 0 else "mixed", gold, context, "".join(keys))

    # 打错键：四类错误 × 拼得出/拼不出各 25 条，和原句配对。
    want = collections.Counter({(k, p): 25 for k in ("neighbor", "swap", "missing", "extra") for p in (True, False)})
    clean = [c for c in cases if c["group"] in ("short", "long", "reply") and 5 <= len(c["input"]) <= 23]
    rng.shuffle(clean)
    for case in clean * 2:
        options = [key for key, left in want.items() if left > 0]
        if not options:
            break
        rng.shuffle(options)
        options.sort(key=lambda key: -want[key])
        for kind, parsable in options:
            keys = None
            for _ in range(40):
                candidate = mistype(syllables(case["gold"]), kind, rng)
                if candidate != case["input"] and parses(candidate, table) == parsable:
                    keys = candidate
                    break
            if keys:
                want[(kind, parsable)] -= 1
                add("typo", case["gold"], case["context"], keys, kind=kind, parsable=parsable, twin=case["id"])
                break

    # 长句错两处：引擎对超过 10 个字母的串才允许两处，单独一组才看得出改它的代价。
    doubles = [c for c in cases if c["group"] in ("short", "long") and 13 <= len(c["input"]) <= 23]
    rng.shuffle(doubles)
    for case in doubles[:60]:
        readings = syllables(case["gold"])
        middle = len(readings) // 2
        parts = []
        for half in (readings[:middle], readings[middle:]):
            parts.append(mistype(half, rng.choice(["neighbor", "swap", "missing", "extra"]), rng))
        add("typo2", case["gold"], case["context"], "".join(parts), twin=case["id"])

    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "cases.jsonl"), "w", encoding="utf-8") as f:
        f.writelines(json.dumps(c, ensure_ascii=False) + "\n" for c in cases)
    with open(os.path.join(out, "full.tsv"), "w", encoding="utf-8") as f:
        f.writelines("%s\t%s\t%s\n" % (c["id"], c["input"], c["context"]) for c in cases)
    nine = [c for c in cases if c["group"] == "short"]
    with open(os.path.join(out, "t9.tsv"), "w", encoding="utf-8") as f:
        f.writelines("%s\t%s\t%s\n" % (c["id"], c["input"].translate(T9), c["context"]) for c in nine)
    # 手机耗时用：正确输入和打错键交错取一部分。
    sample = [c for c in cases if c["group"] in ("short", "long", "typo", "english")]
    rng.shuffle(sample)
    with open(os.path.join(out, "lat.tsv"), "w", encoding="utf-8") as f:
        f.writelines("%s\t%s\t%s\n" % (c["id"], c["input"], c["context"]) for c in sample[:200])
    print("messages", total, "pools", {k: len(v) for k, v in
          [("short", short), ("long", long), ("reply", replies), ("after_en", after_english), ("english", english)]})
    print("cases", len(cases), dict(collections.Counter(c["group"] for c in cases)), "t9", len(nine))
    print("typo left", {k: v for k, v in want.items() if v})


if __name__ == "__main__":
    main()
