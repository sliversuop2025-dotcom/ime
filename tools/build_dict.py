"""Packs rime-ice into the files the Songyan backend reads: the syllable trie and en.txt.

    python build_dict.py <rime-ice dir> <out.bin> [table ...]

Layout (little endian): "ICED", u32 syllables, u32 nodes, u32 entries, u32 blob bytes,
syllables (8 bytes each, sorted), nodes (20 bytes), entries (8 bytes) plus one sentinel, UTF-8 blob.
Node: u16 syllable, u16 entry count, u32 first child, u16 child count, u16 pad, u32 first entry,
f32 best log frequency in the subtree. Children are contiguous and sorted by syllable.
Entry: u32 blob offset, f32 log frequency; the text ends where the next entry starts.
"""
import math
import os
import re
import struct
import sys

from pypinyin import lazy_pinyin

TABLES = ("8105", "base", "ext", "tencent", "others")
HAN = re.compile("[\u3400-\u9fff〇\U00020000-\U0003ffff]+")
MAX_PER_NODE = 256


def load(root, tables):
    seen = set()
    rows = []
    for name in tables:
        body = False
        with open(os.path.join(root, "cn_dicts", name + ".dict.yaml"), encoding="utf-8") as f:
            for line in f:
                line = line.rstrip("\n")
                if not body:
                    body = line == "..."
                    continue
                cols = line.split("\t")
                if line.startswith("#") or len(cols) < 2 or not HAN.fullmatch(cols[0]):
                    continue
                word = cols[0]
                weight = float(cols[-1]) if cols[-1].isdigit() else 1.0
                syllables = lazy_pinyin(word) if cols[1].isdigit() else cols[1].split()
                if len(syllables) != len(word) or not all(re.fullmatch("[a-z]{1,7}", s) for s in syllables):
                    continue
                key = (word, tuple(syllables))
                if key in seen:
                    continue
                seen.add(key)
                rows.append((tuple(syllables), word, max(weight, 1.0)))
    return rows


def english(root, out):
    """One word per line, for completing English input."""
    words = set()
    for name in ("en", "en_ext"):
        body = False
        with open(os.path.join(root, "en_dicts", name + ".dict.yaml"), encoding="utf-8") as f:
            for line in f:
                line = line.rstrip("\n")
                if not body:
                    body = line == "..."
                    continue
                word = line.split("\t")[0]
                if not line.startswith("#") and re.fullmatch("[A-Za-z][A-Za-z']{1,23}", word):
                    words.add(word)
    with open(out, "w", encoding="utf-8") as f:
        f.write("\n".join(sorted(words)) + "\n")
    return len(words)


def main():
    root, out = sys.argv[1], sys.argv[2]
    tables = sys.argv[3:] or TABLES
    rows = load(root, tables)
    total = sum(w for _, _, w in rows)
    syllables = sorted({s for spelled, _, _ in rows for s in spelled})
    ids = {s: i for i, s in enumerate(syllables)}

    # [children, entries]
    top = [{}, []]
    for spelled, word, weight in rows:
        node = top
        for s in spelled:
            node = node[0].setdefault(ids[s], [{}, []])
        node[1].append((math.log(weight / total), word))

    order = [(0, top)]
    first_child = []
    for i in range(len(order) + 10 ** 9):
        if i >= len(order):
            break
        children = order[i][1][0]
        first_child.append(len(order))
        order.extend(sorted(children.items()))

    best = [-1e30] * len(order)
    for i in range(len(order) - 1, -1, -1):
        children, entries = order[i][1]
        value = max((lf for lf, _ in entries), default=-1e30)
        for c in range(first_child[i], first_child[i] + len(children)):
            value = max(value, best[c])
        best[i] = value

    nodes = bytearray()
    entries = bytearray()
    blob = bytearray()
    count = 0
    for i, (syllable, (children, words)) in enumerate(order):
        words = sorted(words, key=lambda x: (-x[0], x[1]))[:MAX_PER_NODE]
        nodes += struct.pack("<HHIHHIf", syllable, len(words), first_child[i], len(children), 0, count, best[i])
        for lf, word in words:
            entries += struct.pack("<If", len(blob), lf)
            blob += word.encode("utf-8")
            count += 1
    entries += struct.pack("<If", len(blob), 0.0)

    with open(out, "wb") as f:
        f.write(b"ICED" + struct.pack("<IIII", len(syllables), len(order), count, len(blob)))
        for s in syllables:
            f.write(s.encode("ascii").ljust(8, b"\0"))
        f.write(nodes)
        f.write(entries)
        f.write(blob)
    print("words %d syllables %d nodes %d entries %d size %.1f MB" % (
        len(rows), len(syllables), len(order), count, os.path.getsize(out) / 1e6))
    print("english words %d" % english(root, os.path.join(os.path.dirname(os.path.abspath(out)), "en.txt")))


if __name__ == "__main__":
    main()
