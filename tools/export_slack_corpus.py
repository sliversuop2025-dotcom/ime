#!/usr/bin/env python3
"""把 Chowbus Slack 本地库里自己发的消息导出成语料。

    python3 tools/export_slack_corpus.py [--db messages.db] [--out corpus/slack.jsonl]

只读打开数据库，只取 `self_user_id` 发的、没删除的普通消息；不读令牌，不取别人的消息。
每行一条 `{"ts": 秒, "text": 清理后的正文}`，按时间排序。`corpus/` 不进 git。

清理：去掉代码块、行内代码、链接、@人、#频道、表情代码和 Slack 的转义，其余原样保留。
"""
import argparse
import html
import json
import os
import re
import sqlite3
import sys

DEFAULT_DB = os.path.expanduser("~/Library/Application Support/slack-local-reader/messages.db")
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_OUT = os.path.join(ROOT, "corpus", "slack.jsonl")

CODE_BLOCK = re.compile(r"```.*?```", re.S)
INLINE_CODE = re.compile(r"`[^`\n]*`")
# <@U123>、<#C123|名字>、<https://…|文字>、<!here>、<!date^…>：整个去掉，链接文字多半不是自己打的。
ANGLE = re.compile(r"<[^<>\n]*>")
EMOJI = re.compile(r":[a-z0-9_+\-']+(?:::skin-tone-\d)?:")
QUOTE = re.compile(r"^\s*(?:&gt;|>).*$", re.M)
MARKS = re.compile(r"[*_~]")
SPACES = re.compile(r"[ \t]+")
HAN = re.compile(r"[\u3400-\u9fff]")


def clean(text):
    text = CODE_BLOCK.sub(" ", text)
    text = INLINE_CODE.sub(" ", text)
    text = QUOTE.sub("", text)
    text = ANGLE.sub(" ", text)
    text = html.unescape(text)
    text = EMOJI.sub(" ", text)
    text = MARKS.sub("", text)
    lines = [SPACES.sub(" ", line).strip() for line in text.splitlines()]
    return "\n".join(line for line in lines if line)


def main():
    parser = argparse.ArgumentParser(description="导出自己发的 Slack 消息。")
    parser.add_argument("--db", default=DEFAULT_DB)
    parser.add_argument("--out", default=DEFAULT_OUT)
    args = parser.parse_args()
    if not os.path.exists(args.db):
        sys.exit(f"找不到数据库：{args.db}")
    db = sqlite3.connect(f"file:{args.db}?mode=ro", uri=True)
    row = db.execute("SELECT value FROM meta WHERE key = 'self_user_id'").fetchone()
    if not row or not row[0]:
        sys.exit("库里没有 self_user_id，先打开 Chowbus Slack 登录一次")
    rows = db.execute(
        "SELECT ts, text FROM messages WHERE user_id = ? AND deleted = 0 AND subtype IS NULL ORDER BY CAST(ts AS REAL)",
        (row[0],),
    )
    os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
    kept = han = 0
    with open(args.out, "w", encoding="utf-8") as out:
        for ts, text in rows:
            text = clean(text or "")
            count = len(HAN.findall(text))
            if not count:
                continue
            kept += 1
            han += count
            out.write(json.dumps({"ts": int(float(ts)), "text": text}, ensure_ascii=False) + "\n")
    print(f"导出 {kept} 条含中文的消息，共 {han} 个汉字 -> {args.out}")


if __name__ == "__main__":
    main()
