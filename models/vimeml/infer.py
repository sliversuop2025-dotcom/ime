"""FP32 pinyin-to-sentence generation, incremental consensus sliding, reranking and prediction.

  python infer.py --keys woxiangchifan --context 今天中午
  python infer.py --keys woxiangchifan --context 今天中午 --incremental --policy v3_s7_b12_g4
  python infer.py --context 我们明天一起去 --candidate 吃饭 --candidate 迟饭
  python infer.py --context 我们明天一起去
"""

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MODEL_DIR = ROOT / "20m/inference"
BEAM, TOPK, LAMBDA = 16, 10, 1.6
DEFAULT_POLICY = "v3_s7_b12_g4"
POLICY_CHOICES = ["v3_s7_b12_g4", "v3_cons_s7", "v3_s6_b12_g4", "v3_cons_s6"]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--context", default="", help="Text left of the cursor (the client keeps the last 64 characters).")
    parser.add_argument("--keys", help="Raw pinyin keys: full pinyin, initials, or a mix, without separators.")
    parser.add_argument("--incremental", action="store_true",
                        help="Run streaming keystroke-by-keystroke consensus sliding decoding.")
    parser.add_argument("--policy", default=DEFAULT_POLICY, choices=POLICY_CHOICES,
                        help="Incremental decoding policy for --incremental.")
    parser.add_argument("--readings", type=Path, default=ROOT / "readings/vime_pinyin.dict.yaml",
                        help="Rime-format .dict.yaml with per-character readings (default: the included dictionary).")
    parser.add_argument("--candidate", action="append", help="Candidate string; repeat to rerank.")
    parser.add_argument("--previous", action="append", default=[],
                        help="Earlier turn of the conversation, oldest first (prediction only).")
    parser.add_argument("--threads", type=int, default=4)
    parser.add_argument("--device", default="cpu", help="cpu or cuda.")
    args = parser.parse_args()
    if args.threads < 1:
        parser.error("threads must be positive.")
    if args.incremental and not args.keys:
        parser.error("--incremental requires --keys.")
    sys.path.insert(0, str(ROOT / "source/src"))
    import torch
    from vimeml.benchmarks import pinyin_gen_zh, predict_zh
    from vimeml.benchmarks.zh13_lm_scores import score_item
    from vimeml.deployment import zh_inc_search, zh_search
    from vimeml.deployment.zh_torch_backend import ModelBatchBackend
    from vimeml.deployment.zh_v3_coreml import BundleLMZhV3
    from vimeml.posttraining.zh_readings import ReadingTable

    class SingleBosNLVimeLM(predict_zh.VimeLM):
        """Join previous turns with newline under a single BOS, matching v3 prediction usage."""

        def context(self, turns, prefix):
            bos = self.special["bos"]
            limit = self.context_length - predict_zh.RESERVE
            tail = self.processor.encode(prefix) if prefix else []
            prefix_tokens = tail[-(limit - 1):] if tail else []
            sep = self.processor.encode("\n")
            turn_tokens = []
            for turn in reversed(turns):
                if not turn:
                    continue
                piece = [*self.processor.encode(turn), *sep]
                if 1 + len(turn_tokens) + len(prefix_tokens) + len(piece) > limit:
                    break
                turn_tokens = piece + turn_tokens
            return [bos, *turn_tokens, *prefix_tokens]

    torch.set_num_threads(args.threads)
    device = args.device
    bundle = BundleLMZhV3(MODEL_DIR)
    model, sp, special = bundle.model.float().eval().to(device), bundle.processor, bundle.special
    if args.keys and args.incremental:
        table = ReadingTable(str(args.readings))
        index = zh_search.Index(sp, table)
        char_map, _, valid_syls, valid_inits = zh_inc_search.build_char_spellings_map(table)
        pol = zh_inc_search.named_policy(args.policy)
        cont_id = zh_inc_search.resolve_cont_id(sp) if pol.end_mode == "cont_or_eos" else None
        dec = zh_inc_search.TrajectoryDecoder(
            ModelBatchBackend(model, device), sp, index, pol, args.context,
            char_map, valid_syls, valid_inits, cont_id=cont_id,
        )
        steps = []
        for t in range(1, len(args.keys) + 1):
            pred, stats = dec.step(args.keys[:t])
            steps.append({
                "keys": args.keys[:t],
                "prediction": pred,
                "committed_chars": stats["committed_chars"],
                "rescore_called": stats.get("rescore_called", 1),
            })
        result = {"keys": args.keys, "context": args.context, "policy": args.policy, "cont_id": cont_id, "steps": steps}
    elif args.keys:
        index = zh_search.Index(sp, ReadingTable(str(args.readings)))
        ranked, _ = zh_search.search(ModelBatchBackend(model, device), sp, index, args.keys, args.context,
                                     "task", BEAM, TOPK)
        texts = [t for t, _, _ in ranked]
        lm = pinyin_gen_zh.prior_scores(model, sp, args.context, texts, device) if texts else []
        rows = [{"text": t, "gen_score": s, "lm_score": lm[i], "final_score": s + LAMBDA * lm[i]}
                for i, (t, s, _) in enumerate(ranked)]
        rows.sort(key=lambda r: -r["final_score"])
        result = {"keys": args.keys, "context": args.context, "candidates": rows}
    elif args.candidate:
        result = score_item(model, sp, args.context, args.candidate, device)
        result["ranked_candidates"] = [
            {"candidate": c, "log_probability_sum": s}
            for s, c in sorted(zip(result["scores"], args.candidate), key=lambda x: -x[0])
        ]
    else:
        lm = SingleBosNLVimeLM(model, sp, device, special)
        predictions = predict_zh.predict(lm, args.previous, args.context)
        result = {"context": args.context, "previous_turns": args.previous,
                  "predictions": [{"text": t, "log_probability_sum": s} for t, s in predictions]}
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
