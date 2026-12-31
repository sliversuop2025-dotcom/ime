# 模型权重

仓库不包含模型权重。克隆后先把文件放到本目录，再编译或打包。

默认后端是雾凇词库 + Songyan。没有 `models/songyan/ice.bin` 时，打包脚本会改用知意 Feather。

## 雾凇 + Songyan（默认）

需要 `git`、`curl`、`python3` 和 `pypinyin`。

```bash
pip install pypinyin
tools/fetch_songyan.sh
```

脚本会：

1. 从 [Suzukaa-a/songyan-lm](https://huggingface.co/Suzukaa-a/songyan-lm) 下载打分模型和语法模型，并核对 SHA-256
2. 克隆 [iDvel/rime-ice](https://github.com/iDvel/rime-ice)（固定提交 `ec9fcfc1da840902373c73ca82aa505d7bab2bdf`），生成词表 `ice.bin` 和英文词表 `en.txt`

完成后 `models/songyan/` 应有：

| 文件 | 来源 | 大小 |
| --- | --- | --- |
| `songyan_lm_18m_q4.sylm` | Hugging Face `models/` | 11 MB |
| `songyan_gram_2m.sygr` | Hugging Face `models/` | 30 MB |
| `ice.bin` | 由雾凇词库生成 | 90 MB |
| `en.txt` | 由雾凇词库生成 | 180 KB |
| `LICENSE` | 仓库内 `core/vendor/songyan/LICENSE` | — |

手动下载权重（词表仍需本地生成）：

```bash
mkdir -p models/songyan
curl -fL -o models/songyan/songyan_lm_18m_q4.sylm \
  https://huggingface.co/Suzukaa-a/songyan-lm/resolve/main/models/songyan_lm_18m_q4.sylm
curl -fL -o models/songyan/songyan_gram_2m.sygr \
  https://huggingface.co/Suzukaa-a/songyan-lm/resolve/main/models/songyan_gram_2m.sygr
```

校验：

```text
c251af8544ed41e0e6a4d309a4a4c76eb5fb68e97ef11f246fbaef49eb4eb6a6  songyan_lm_18m_q4.sylm
53d1ff5fba37347fa263fca1838786a282967f237483b042c782ac52b05c03e6  songyan_gram_2m.sygr
```

这三份资源都是 GPL-3.0。说明见 [docs/songyan-decoder.md](../docs/songyan-decoder.md)。

## 知意 Feather

需要 `curl`。权重和配套 JSON 来自 [zhiyi-ime/zhiyi-zhen-feather-E25M](https://huggingface.co/zhiyi-ime/zhiyi-zhen-feather-E25M) 的 `onnx/` 目录，许可 Apache-2.0。

```bash
tools/fetch_feather.sh
```

完成后 `models/feather/onnx/` 应有：

| 文件 | 大小 |
| --- | --- |
| `laya.feather.onnx` | 36 MB |
| `tokenizer.json` | 1.0 MB |
| `tokenizer.candidates.json` | 1.0 MB |
| `unified_vocab.json` | 749 KB |
| `next_rows.json` | 1.4 MB |

手动下载：

```bash
mkdir -p models/feather/onnx
BASE=https://huggingface.co/zhiyi-ime/zhiyi-zhen-feather-E25M/resolve/main/onnx
for f in laya.feather.onnx tokenizer.json tokenizer.candidates.json unified_vocab.json next_rows.json; do
  curl -fL -o "models/feather/onnx/$f" "$BASE/$f"
done
```

`laya.feather.onnx` 的 SHA-256：

```text
7537f02420c77e34d5232c3e1f8a1004062a1ba81d4f7419b30eda44bbc66524  laya.feather.onnx
```

也可以用 Hugging Face CLI：

```bash
pip install huggingface_hub
huggingface-cli download zhiyi-ime/zhiyi-zhen-feather-E25M --include "onnx/*" --local-dir /tmp/feather
cp /tmp/feather/onnx/* models/feather/onnx/
```

参考实现见 [feather/example.py](feather/example.py)。
