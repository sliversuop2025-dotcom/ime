import sys, time, os
sys.argv = ["x", sys.argv[1]]
src = open("run_laya.py").read().split("cases = load_cases()")[0]
g = {"__file__": os.path.abspath("run_laya.py")}
exec(src, g)
composer, decode, units_full = g["composer"], g["decode"], g["units_full"]
sess = composer.s
# instrument session.run
orig = sess.run
stats = {"calls": 0, "ms": 0.0}
def run(*a, **k):
    t = time.perf_counter(); r = orig(*a, **k); stats["ms"] += (time.perf_counter() - t) * 1000; stats["calls"] += 1; return r
sess.run = run
composer.s = sess
sents = [("周末打算出去走走，", "今天天气很好我们去公园散步吧"), ("", "晚上一起吃饭吗"), ("刚开完会，", "这个方案我觉得还需要再讨论一下")]
for ctx, text in sents:
    syls = g["full_pinyin"](text)
    for rep in range(3):
        stats["calls"] = 0; stats["ms"] = 0.0
        t = time.perf_counter(); out = decode(ctx, units_full(syls), False); tot = (time.perf_counter() - t) * 1000
        print(sys.argv[1], len(syls), "syl", out[0], f"total {tot:.1f} ms, onnx {stats['ms']:.1f} ms in {stats['calls']} calls, python {tot - stats['ms']:.1f} ms")
