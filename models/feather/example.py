"""zhen-feather-1225 with ONNX Runtime: word choice, next words (punctuation marks too), mid-text and sentence
composition (one file, onnx/laya.feather.onnx).

    pip install onnxruntime tokenizers numpy huggingface_hub
    python example.py            (FEATHER_DIR=<a local onnx folder> to skip the download)
"""
import json
import os

import numpy as np
import onnxruntime as ort
from tokenizers import Tokenizer

D = os.environ.get("FEATHER_DIR")
if not D:
    from huggingface_hub import snapshot_download
    D = os.path.join(snapshot_download("zhiyi-ime/zhiyi-zhen-feather-E25M", allow_patterns=["onnx/*"]), "onnx")
tok = Tokenizer.from_file(os.path.join(D, "tokenizer.json"))                 # context, tags, typed text
ctok = Tokenizer.from_file(os.path.join(D, "tokenizer.candidates.json"))     # candidates (no leading ▁)
vocab = json.load(open(os.path.join(D, "unified_vocab.json"), encoding="utf-8"))
BOS, EOS, MASK = 2, 1, 4
CTX = 128  # context tokens (word choice and next words)
UNIT = {u: i for i, u in enumerate(vocab["units"])}  # "f:san" = the full syllable san, "p:s" = typed only partly
so = ort.SessionOptions()
so.log_severity_level = 3  # the inputs a mode leaves out have defaults (initializers): ONNX Runtime warns about each
GRAPH = "laya.feather.onnx"
feather = ort.InferenceSession(os.path.join(D, GRAPH), so, providers=["CPUExecutionProvider"])
OUT = [o.name for o in feather.get_outputs()]


def enc(text):
    return tok.encode(text, add_special_tokens=False).ids


def tail(head):
    """The context block's last two tokens before its <eos> (-1: none), for the n-gram table's candidate keys."""
    return np.array([[head[-3] if len(head) >= 3 else -1, head[-2]]], np.int64)


def context_mode(ids):
    """The leading block <bos> ... <eos> alone: the word-choice cache and the decoder's cross keys / values / mask."""
    empty = np.zeros((8, 1, 4, 0, 64), np.float32)  # 8 encoder layers
    out = dict(zip(OUT, feather.run(None, {
        "is_step": np.array(False), "input_ids": np.array([ids], np.int64), "unit_ids": np.zeros((1, len(ids)), np.int64),
        "past_enc_k": empty, "past_enc_v": empty, "past_choice_k": empty[:1], "past_choice_v": empty[:1],
        "past_mask": np.zeros((1, 0), bool), "marker_pos": np.zeros((1, 1), np.int64), "ctx_tail": tail(ids)})))
    return out


# 1. Word choice: <bos> [tag] context <eos> <mask> x syllables [typed code] <eos> cand1 cand2 ... <eos>; one score
#    per candidate. Context mode once per context, then key mode on the rest with the cache (marker_pos counts from the
#    rest's start, ctx_tail = the context's last two tokens).
#    tones (new in 1222): Simplified full pinyin may carry the typed tones, one per syllable (1-4, 5 = neutral, 0 = none):
#    the syllable's unit id + tone_stride x tone, as Zhuyin's tones.
#    typed (new in 1222 for Array 30 and Dayi): a shape code goes in as typed text behind its method's mark,
#    "array:" (Array 30) or "dayi:" (Dayi), with no syllables and the <zh-Hant> tag.
STRIDE = vocab["ml"]["tone_stride"]
TAG = {"zh-Hant": "<zh-Hant>"}


def choose(context, syllables, cands, tones=None, lang="zh-Hans", typed=""):
    head = [BOS] + (enc(TAG[lang]) if lang in TAG else []) + enc(context)[-CTX:] + [EOS]
    c = context_mode(head)
    ids, units = [], []
    for j, s in enumerate(syllables):
        ids.append(MASK)
        t = tones[j] if tones and j < len(tones) else 0
        units.append(UNIT[f"f:{s}"] + STRIDE * t)
    ids += enc(typed)[:24]  # the typed code (shape codes), at most 24 tokens
    ids.append(EOS)
    markers = []
    for cand in cands:
        markers.append(len(ids))  # the candidate's first token: where its score is read
        ids += ctok.encode(cand, add_special_tokens=False).ids[:16]
    ids.append(EOS)
    units += [0] * (len(ids) - len(units))
    scores = feather.run(["logits"], {
        "is_step": np.array(False), "input_ids": np.array([ids], np.int64), "unit_ids": np.array([units], np.int64),
        "past_enc_k": c["present_0"], "past_enc_v": c["present_1"], "past_choice_k": c["present_2"],
        "past_choice_v": c["present_3"], "past_mask": np.ones((1, len(head)), bool),
        "marker_pos": np.array([markers], np.int64), "ctx_tail": tail(head)})[0][0]
    return sorted(zip(cands, scores.tolist()), key=lambda x: -x[1])


print(choose("今天天气很好，我们去公园", ["san", "bu"], ["散步", "散布", "三部"]))
# new in 1222: typed tones (shi4 jian4 / shi2 jian1) and shape codes behind their mark (Array 30, Dayi)
print(choose("我想了解一下这个", ["shi", "jian"], ["时间", "事件", "实践"], tones=[4, 4]))
print(choose("我想了解一下这个", ["shi", "jian"], ["时间", "事件", "实践"], tones=[2, 1]))
print(choose("沒有人能幫你，你只能靠自己，但什麼都", [], ["失去", "扶去", "換去", "摸去"], lang="zh-Hant", typed="array:ozrx'"))
print(choose("東南亞經濟共同體正式組建後", [], ["翎", "仍", "伋", "僇"], lang="zh-Hant", typed="dayi:abb"))

# 2. Next words: context mode once (cross_k_out / cross_v_out / cross_mask_out: the context and the table's four
#    positions), then is_step in a beam search over the 32k tokens; dec_word picks the start vector (word mode)
R = json.load(open(os.path.join(D, "next_rows.json"), encoding="utf-8"))
END, MAXTOK, NTOK = R["end"], R["max_word_tokens"], len(R["tokens"])


def mask(rows):
    m = np.full(NTOK, -1e9, np.float32)
    m[rows] = 0
    return m


MASKS = {"zh": (mask(R["zh"]), mask(R["zh"])),                    # Simplified Han tokens; R["zh"] holds the end too
         "en": (mask(R["en_start"]), mask(R["en_cont"] + [END]))}  # a word start, then pieces or the end
# punctuation marks (new in 1212): Chinese mode the 41 full-width marks, English mode the half-width marks after a word
# and the " X" forms after a space; each mark is one token and only ever a whole next unit
MARKS = {"zh": mask(R["marks_zh"]), "en": mask(R["marks_en"])}
IS_MARK = np.zeros(NTOK, bool)
IS_MARK[R["marks_zh"] + R["marks_en"]] = True


def next_words(left, right=None, lang="zh", k=5, beam=8, min_chars=2, word=None, marks=False):
    """right = the text after the cursor (mid-text); None at the end of the text.
    marks = also offer punctuation marks (，。？！、《 ... in Chinese, . , ? ! ... in English) as next units, as trained:
    with min_chars=1 in any mode (the IME's list of characters, words and marks after a commit).
    word = the decoder's word mode (dec_word: its other start vector, trained on the Chinese rows whose answer is a
    word of 2+ characters, and on completions). None: on for Chinese lists of 2+ character words (min_chars >= 2),
    off when single characters may come too (min_chars=1: one list of characters and words). Pass word=True for a
    completion. English has no word mode."""
    if word is None:
        word = lang == "zh" and min_chars >= 2 and not marks
    if lang == "en":
        left = left.rstrip()
    if right is None:
        ids = [BOS] + enc(left)[-CTX:] + [EOS]
    else:
        r = enc(right)[:32]
        ids = [BOS] + enc(left)[-(CTX - 1 - len(r)):] + [MASK] + r + [EOS]  # as trained: the left side gives way
    c = context_mode(ids)
    ck, cv, cm = c["cross_k_out"], c["cross_v_out"], c["cross_mask_out"]  # 4 x 1 x 6 x (T + 4) x 64, 1 x (T + 4)
    first, later = MASKS[lang]
    if marks:  # Chinese: the marks share every step's normalization; English: the first step only
        first = np.maximum(first, MARKS[lang])
        later = np.maximum(later, MARKS[lang]) if lang == "zh" else np.where(MARKS[lang] == 0, np.float32(-1e9), later)
    text, chars = R[f"text_{lang}"], R[f"chars_{lang}"]
    beams, done, cache = [(0.0, [], 0)], {}, None
    for step in range(MAXTOK + 1):
        if not beams:
            break
        n = len(beams)
        if step == 0:  # a placeholder of length 1, masked out
            pk = np.zeros((4, n, 6, 1, 64), np.float32)  # 4 decoder layers, 6 heads
            past = (pk, pk, np.zeros((n, 1), bool))
        else:
            sel = [b[2] for b in beams]
            past = (cache[0][:, sel], cache[1][:, sel], cache[2][sel])
        lg, k_, v_ = feather.run(["logits", "present_0", "present_1"], {
            "is_step": np.array(True), "prev": np.array([b[1][-1] if b[1] else 0 for b in beams], np.int64),
            "pos": np.full(n, step, np.int64), "dec_past_k": past[0], "dec_past_v": past[1], "dec_past_mask": past[2],
            "cross_k": np.repeat(ck, n, 1), "cross_v": np.repeat(cv, n, 1), "cross_mask": np.repeat(cm, n, 0),
            "dec_word": np.array(bool(word) and lang == "zh")})  # read at position 0 only
        cache = (k_, v_, np.concatenate([past[2], np.ones((n, 1), bool)], 1))
        x = lg + (first if step == 0 else later)
        lp = x - x.max(-1, keepdims=True)
        lp -= np.log(np.exp(lp).sum(-1, keepdims=True))
        if step == 0:
            lp[:, END] = -1e9  # a word has at least one token
        elif marks:  # a mark only as the whole unit: never after the first token, and after a mark only the end
            lp[:, IS_MARK] = -1e9
            for j, b in enumerate(beams):
                if IS_MARK[b[1][0]]:
                    e = lp[j, END]
                    lp[j] = -1e9
                    lp[j, END] = e
        if step == MAXTOK:
            lp[:, np.arange(NTOK) != END] = -1e9
        nxt = []
        for j, (base, seq, _) in enumerate(beams):
            for i in np.argsort(-lp[j], kind="stable")[:beam]:
                v = float(lp[j, i])
                if v < -1e8:
                    continue
                if i == END:
                    if sum(chars[t] for t in seq) >= min_chars:
                        w = "".join(text[t] for t in seq).strip()
                        done[w] = float(np.logaddexp(done.get(w, -1e9), base + v))
                else:
                    nxt.append((base + v, seq + [int(i)], j))
        beams = sorted(nxt, key=lambda b: -b[0])[:beam]
        best = sorted(done.values(), reverse=True)[:k]
        if len(best) >= k and (not beams or beams[0][0] < best[-1]):
            break
    return sorted(done.items(), key=lambda x: -x[1])[:k]


print(next_words("今天天气很好，我们一起去"))
print(next_words("Thank you very much for your", lang="en"))
print(next_words("我们明天去公", min_chars=1, word=True))  # completion: the typed start of the word ends the context
print(next_words("今天天气很好，我们一起去", min_chars=1))  # single characters too (any mode): one list for both
print(next_words("你的作业", right="了吗"))     # mid-text: the cursor between 作业 and 了吗
print(next_words("好的，那我们明天见", min_chars=1, marks=True))  # punctuation marks too
print(next_words("我最近在看《三体", min_chars=1, marks=True))
print(next_words("Thank you so much", lang="en", min_chars=1, marks=True))


# 3. Composition: the decoder writes the whole sentence for the typed syllables. The composition encoder reads
#    <bos> [tag] 已输入的上文: context <eos> <mask> x syllables <eos> (is_compose; no cache) -> the decoder's cross keys /
#    values / mask and slot_states; then is_step + dec_comp, each step given slot_x = the slot_states row of the syllable
#    its token starts at (the final <eos>'s once all are written). A token is allowed when each of its characters is one
#    the coming syllables allow (unified_vocab.json); <eos> only once every syllable is written.
LANGS = ("zh-Hans", "zh-Hant", "ja")
TAGS = {"zh-Hant": "<zh-Hant>", "ja": "<ja>", "ko": "<ko>", "vi": "<vi>"}
COMP_CTX = 160  # composition context tokens, the prefix included
LM_CTX = 128    # the decoder as a language model (compose_lm's re-ranking): context tokens, as next words
# compose_lm: log p (composition) + LM_WEIGHT[lang] * log P (the language model). Picked on rows the card's numbers do
# not use: Simplified 0.3-1.0 all within 0.2 points, 0.5 used; Traditional (pinyin, Zhuyin, Jyutping) 0.2-0.5, 0.3 used
LM_WEIGHT = {"zh-Hans": 0.5, "zh-Hant": 0.3}
COMP_T = 21    # decoder positions a sentence may use (its tokens + <eos>)


class UnitMasks:
    """The characters a unit may write per language (unified_ml.StudentVocab.lang_masks), one (characters,) bool row at a
    time, on demand and cached (the whole table, 3 x units x characters, would take ~100 MB)."""

    def __init__(self, v):
        ml = v["ml"]
        self.units, self.n = v["units"], len(v["chars"])
        ci = {c: i for i, c in enumerate(v["chars"])}

        def by(table):
            out = {}
            for c, rs in table.items():
                if c in ci:
                    for s in rs:
                        out.setdefault(s, []).append(ci[c])
            return out
        self.py_old, self.py, self.jy, self.kana = by(v["readings"]), by(ml["pinyin"]), by(ml["jyutping"]), by(ml["kana_first"])
        self.hant_ok = np.ones(self.n, bool)
        self.hant_ok[[ci[c] for c in ml["simp_only"] if c in ci]] = False
        self.hant_ok[ci[ml["cont"]]] = False
        self.old_chars, self.cont, self.ci = ml["old_chars"], ci[ml["cont"]], ci
        self.cache = {}

    def row(self, lang, u):
        """lang: 0 zh-Hans, 1 zh-Hant, 2 ja; u: the unit id (no tone)."""
        key = (lang, u)
        if key in self.cache:
            return self.cache[key]
        m = np.zeros(self.n, bool)
        if u > 0:
            kind, s = self.units[u].split(":", 1)

            def fill(table, full):
                for syl, cs in table.items():
                    if (syl == s) if full else syl.startswith(s):
                        m[cs] = True
            if kind in ("f", "p") and lang < 2:
                fill(self.py_old if lang == 0 else self.py, kind == "f")
            elif kind in ("jf", "jp") and lang == 1:
                fill(self.jy, kind == "jf")
            elif kind == "k" and lang == 2:
                fill(self.kana, True)
                own = [s, chr(ord(s) + 0x60)] if "ぁ" <= s <= "ゖ" else [s]
                m[[self.ci[c] for c in own if c in self.ci]] = True
                m[self.cont] = True
            if lang == 0:
                m[self.old_chars:] = False
            elif lang == 1:
                m &= self.hant_ok
        self.cache[key] = m
        return m


def lang_masks(v):
    """The whole (3, units, characters) table (for checks)."""
    um = UnitMasks(v)
    return np.stack([np.stack([um.row(r, u) for u in range(len(v["units"]))]) for r in range(3)])


class Composer:
    def __init__(self, d, session=None, tok=None):
        import onnxruntime as ort
        from tokenizers import Tokenizer
        self.tok = tok or Tokenizer.from_file(os.path.join(d, "tokenizer.json"))
        v = json.load(open(os.path.join(d, "unified_vocab.json"), encoding="utf-8"))
        self.prefix, self.stride, self.max_slots = v["context_prefix"], v["ml"]["tone_stride"], v["max_slots"]
        self.unit = {u: i for i, u in enumerate(v["units"])}
        self.masks = UnitMasks(v)
        # every token's text by the candidate tokenizer (next_rows.json's text_zh covers the next-word rows only;
        # composition also writes Traditional characters)
        ctok = self.ctok = Tokenizer.from_file(os.path.join(d, "tokenizer.candidates.json"))
        ci = {c: i for i, c in enumerate(v["chars"])}
        texts = [ctok.decode([t]).replace(" ", "") for t in range(ctok.get_vocab_size())]
        L = max(len(t) for t in texts)
        self.tc = np.full((len(texts), L), -1, np.int64)
        self.tl = np.zeros(len(texts), np.int64)
        for i, t in enumerate(texts):
            if t and i != EOS and all(c in ci for c in t):
                self.tc[i, :len(t)] = [ci[c] for c in t]
                self.tl[i] = len(t)
        self.texts = texts
        if session is None:
            so = ort.SessionOptions()
            so.log_severity_level = 3
            session = ort.InferenceSession(os.path.join(d, GRAPH), so, providers=["CPUExecutionProvider"])
        self.s = session
        self.out = [o.name for o in session.get_outputs()]

    def encode(self, context, units, lang="zh-Hans", tones=None):
        """unified_ml.encode: <bos> [tag] 已输入的上文: context <eos> <mask> x syllables <eos>; unit ids (tone packed)."""
        e = lambda t: self.tok.encode(t, add_special_tokens=False).ids  # noqa: E731
        ctx, head = e(self.prefix + context), e(self.prefix)
        if len(ctx) > COMP_CTX:
            ctx = head + ctx[len(ctx) - (COMP_CTX - len(head)):]
        tag = e(TAGS[lang]) if lang in TAGS else []
        ids = [BOS] + tag + ctx + [EOS]
        uids, slots, plain = [0] * len(ids), [], []
        tones = tones or []
        for j, (kind, s) in enumerate(units[:self.max_slots]):
            slots.append(len(ids))
            ids.append(MASK)
            u = self.unit.get(f"{kind}:{s}", 0)
            plain.append(u)
            t = tones[j] if j < len(tones) else 0
            uids.append(u + self.stride * t if u and t else u)
        ids.append(EOS)
        uids.append(0)
        return ids, uids, slots, plain

    def compose(self, context, units, lang="zh-Hans", tones=None, k=5, beam=8):
        """-> [(text, log p)], best first ([] when no path ends within COMP_T positions)."""
        ids, uids, slots, plain = self.encode(context, units, lang, tones)
        o = dict(zip(self.out, self.s.run(None, {"is_step": np.array(False), "is_compose": np.array(True),
                                                 "input_ids": np.array([ids], np.int64),
                                                 "unit_ids": np.array([uids], np.int64)})))
        ck, cv, cm, sl = o["cross_k_out"], o["cross_v_out"], o["cross_mask_out"], o["slot_states"][0]
        n, last = len(slots), len(ids) - 1
        li = LANGS.index(lang) if lang in LANGS else 0
        A = np.stack([self.masks.row(li, u) for u in plain]) if plain else np.zeros((0, self.masks.n), bool)  # (n, chars)
        beams, done, cache = [(0.0, [], [0], 0)], {}, None  # (log p, tokens, characters before each position, cache row)
        for step in range(COMP_T):
            if not beams:
                break
            N = len(beams)
            if step == 0:
                pk = np.zeros((ck.shape[0], N, ck.shape[2], 1, ck.shape[4]), np.float32)
                past = (pk, pk, np.zeros((N, 1), bool))
            else:
                sel = [b[3] for b in beams]
                past = (cache[0][:, sel], cache[1][:, sel], cache[2][sel])
            off = np.array([b[2][-1] for b in beams])
            ptr = np.where(off < n, np.array(slots + [last])[np.minimum(off, n)], last)
            lg, k_, v_ = self.s.run(["logits", "present_0", "present_1"], {
                "is_step": np.array(True), "dec_comp": np.array(True), "slot_x": sl[ptr],
                "prev": np.array([b[1][-1] if b[1] else 0 for b in beams], np.int64), "pos": np.full(N, step, np.int64),
                "dec_past_k": past[0], "dec_past_v": past[1], "dec_past_mask": past[2],
                "cross_k": np.repeat(ck, N, 1), "cross_v": np.repeat(cv, N, 1), "cross_mask": np.repeat(cm, N, 0)})
            cache = (k_, v_, np.concatenate([past[2], np.ones((N, 1), bool)], 1))
            lp = lg - lg.max(-1, keepdims=True)
            lp -= np.log(np.exp(lp).sum(-1, keepdims=True))
            left = n - off
            ok = (self.tl[None, :] > 0) & (self.tl[None, :] <= left[:, None]) & (lg > -5e3)
            for i in range(self.tc.shape[1]):
                ai = A[np.minimum(off + i, max(n - 1, 0))] if n else np.zeros((N, A.shape[1] if A.ndim == 2 else 1), bool)
                ok &= np.take_along_axis(ai, np.maximum(self.tc[:, i], 0)[None, :].repeat(N, 0), 1) | (self.tl[None, :] <= i)
            end = lp[:, EOS].copy()
            lp = np.where(ok, lp, -1e9)
            lp[:, EOS] = np.where(left == 0, end, -1e9)
            nxt = []
            for j, (base, seq, of, _) in enumerate(beams):
                for i in np.argsort(-lp[j], kind="stable")[:beam]:
                    v = float(lp[j, i])
                    if v < -1e8:
                        continue
                    if i == EOS:
                        w = "".join(self.texts[t] for t in seq)
                        done[w] = float(np.logaddexp(done.get(w, -1e9), base + v))
                    elif step < COMP_T - 1:
                        nxt.append((base + v, seq + [int(i)], of + [of[-1] + int(self.tl[i])], j))
            beams = sorted(nxt, key=lambda b: -b[0])[:beam]
            best = sorted(done.values(), reverse=True)[:k]
            if len(best) >= k and (not beams or beams[0][0] < best[-1]):
                break
        return sorted(done.items(), key=lambda x: -x[1])[:k]

    def lm_score(self, context, sents):
        """The same decoder as a language model (next-word mode, as in next_words): log P(each sentence's tokens | the
        context's last 128 tokens), the context mode once and the sentences teacher-forced together."""
        ids = [BOS] + self.tok.encode(context, add_special_tokens=False).ids[-LM_CTX:] + [EOS]
        empty = np.zeros((8, 1, 4, 0, 64), np.float32)
        o = dict(zip(self.out, self.s.run(None, {
            "is_step": np.array(False), "input_ids": np.array([ids], np.int64), "unit_ids": np.zeros((1, len(ids)), np.int64),
            "past_enc_k": empty, "past_enc_v": empty, "past_choice_k": empty[:1], "past_choice_v": empty[:1],
            "past_mask": np.zeros((1, 0), bool), "marker_pos": np.zeros((1, 1), np.int64),
            "ctx_tail": np.array([[ids[-3] if len(ids) >= 3 else -1, ids[-2]]], np.int64)})))
        ck, cv, cm = o["cross_k_out"], o["cross_v_out"], o["cross_mask_out"]
        seqs = [self.ctok.encode(w, add_special_tokens=False).ids for w in sents]  # the next-word rows are the 32k tokens
        n, T = len(seqs), max(len(q) for q in seqs)
        tot = np.zeros(n)
        pk = np.zeros((ck.shape[0], n, ck.shape[2], 1, ck.shape[4]), np.float32)
        past = (pk, pk, np.zeros((n, 1), bool))
        prev = np.zeros(n, np.int64)
        for step in range(T):
            lg, k_, v_ = self.s.run(["logits", "present_0", "present_1"], {
                "is_step": np.array(True), "prev": prev, "pos": np.full(n, step, np.int64),
                "dec_past_k": past[0], "dec_past_v": past[1], "dec_past_mask": past[2],
                "cross_k": np.repeat(ck, n, 1), "cross_v": np.repeat(cv, n, 1), "cross_mask": np.repeat(cm, n, 0)})
            past = (k_, v_, np.concatenate([past[2], np.ones((n, 1), bool)], 1))
            # the graph lowers the tokens next words never write (Traditional-only characters among them) by 1e4 in
            # next-word mode; the language model scores every token: undo it
            lg = np.where(lg < -5e3, lg + 1e4, lg)
            lp = lg - lg.max(-1, keepdims=True)
            lp -= np.log(np.exp(lp).sum(-1, keepdims=True))
            cur = np.array([q[step] if step < len(q) else 0 for q in seqs], np.int64)
            live = np.array([step < len(q) for q in seqs])
            tot += np.where(live, lp[np.arange(n), cur], 0.0)
            prev = cur
        return tot

    def compose_lm(self, context, units, lang="zh-Hans", tones=None, k=8, beam=8, lm_weight=None):
        """compose's k sentences re-ranked by  log p (composition) + lm_weight * lm_score  (the way to compose: the
        decoder kept its language model in training); lm_weight None = LM_WEIGHT[lang], 0 = no re-ranking."""
        if lm_weight is None:
            lm_weight = LM_WEIGHT.get(lang, 1.0)
        g = self.compose(context, units, lang, tones, k=k, beam=beam)
        if len(g) < 2 or not lm_weight:
            return g
        lm = self.lm_score(context, [w for w, _ in g])
        return sorted(((w, p + lm_weight * float(l)) for (w, p), l in zip(g, lm)), key=lambda x: -x[1])

composer = Composer(D, session=feather, tok=tok)
print(composer.compose_lm("今天天气很好，我们", [("f", "qu"), ("f", "gong"), ("f", "yuan"), ("f", "san"), ("f", "bu")])[:5])
print(composer.compose_lm("", [("p", "w"), ("p", "m"), ("f", "ming"), ("f", "tian"), ("f", "jian")])[:5])   # initials for 我们
print(composer.compose_lm("今天天氣很好，我們", [("f", "qu"), ("f", "gong"), ("f", "yuan")], lang="zh-Hant")[:5])  # Traditional
print(composer.compose_lm("", [("jf", "nei"), ("jf", "hou"), ("jf", "maa")], lang="zh-Hant")[:5])        # Jyutping
print(composer.compose_lm("我想了解一下这个", [("f", "shi"), ("f", "jian")], tones=[4, 4])[:3])  # new in 1222: Simplified tones (shi4 jian4)
print(composer.compose("今天天气很好，我们", [("f", "qu"), ("f", "gong"), ("f", "yuan"), ("f", "san"), ("f", "bu")]))  # no re-ranking
