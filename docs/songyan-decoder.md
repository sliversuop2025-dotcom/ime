# 雾凇 + Songyan + 语法模型解码器

更新于 2026-12-31。准确率和速度是对 2026-12-30 21:07 版本引擎的实测，之后 `core` 里的改动没有重测。

## 现状

- 引擎支持两套后端：新的雾凇 + Songyan，和原来的知意 Feather。模型目录里有 `ice.bin` 就用前者。
- 打包脚本默认带新后端的资源，没有生成资源时仍打包 Feather。
- macOS 应用包和安卓 APK 已构建成功，没有安装或启动过。Windows 没有编译。
- 四条验收线都已通过。Feather、`ort`、`tokenizers` 暂时保留，手机试用后再删。
- 权重不进仓库，下载方法见 [models/README.md](../models/README.md)。

## 结构

| 位置 | 内容 |
|---|---|
| `core/src/backend.rs` | 引擎使用模型的接口 `Backend`，Feather 和新后端各实现一份 |
| `core/src/songyan/decoder.rs` | 按按键位置分桶的束搜索，全拼、九宫格、按错键共用 |
| `core/src/songyan/dict.rs` | 雾凇词表（内存映射的音节字典树） |
| `core/src/songyan/ffi.rs` | 打分模型和语法模型的 C 接口 |
| `core/src/songyan/mod.rs` | 联想、英文补全、接入 `Backend` |
| `core/src/engine/keys_input.rs` | 新后端的全拼候选组装，每个候选带自己的读音 |
| `core/vendor/songyan/` | Songyan 运行时源码和许可证，`core/build.rs` 编译 |
| `tools/build_dict.py`、`tools/fetch_songyan.sh` | 生成 `models/songyan/` |
| `bench/songyan_eval/` | 用引擎跑测试集的跑分器、测试集、已收回的结果 |
| `bench/songyan_proto/` | 改造前的离线原型，下面的手机数据来自它 |

每按一个键：词表给出在这个位置结束的词，用词频和语法分剪枝，剩下的整段文字交给 Songyan 打分。

打分公式：模型分 + 0.2 × 词频对数 + 0.3 × 语法分 − 2.0 × 词数 − 简拼 2.5 / 末音节未打完 3.0。
每个位置保留 8 条路径，每键最多给模型 128 段文字。前缀缓存 `SYLM_CAND_NODES` 为 1024（上游 256）。

## 构建

```sh
# 需要 python3 和 pypinyin；下载模型，用雾凇词库生成词表
# 详细步骤见 models/README.md
tools/fetch_songyan.sh

zsh macos/build.sh
cd android && ./gradlew :app:assembleDebug
```

回到 Feather：macOS 用 `PIME_BACKEND=feather zsh macos/build.sh`，安卓加 `-PpimeBackend=feather`，
命令行用 `PIME_MODEL=models/feather/onnx`。

安卓 Gradle 报 `jlink does not exist` 时，把 `JAVA_HOME` 指到 Android Studio 自带的 JDK。

## 资源大小

| 文件 | 大小 |
|---|---|
| `ice.bin` | 90 MB |
| `songyan_gram_2m.sygr` | 30 MB |
| `songyan_lm_18m_q4.sylm` | 11 MB |
| `en.txt` | 180 KB |

安卓 debug APK 从 80 MB 增到 108 MB。原生库里还链接着 onnxruntime，删掉 Feather 后会变小。

## 编译与单元测试

| 后端 | `cargo test` |
|---|---|
| Feather | 33 项全部通过 |
| 雾凇 + Songyan（`PIME_MODEL=$PWD/../models/songyan`） | 32 项通过，1 项不通过 |

不通过的一项是 `wonen`：Feather 把纠错“我们”排第一；新后端按“我能（neng 没打完）”排第一，“我们”作为纠错排第二。

## 准确率

改造后的引擎在 Mac 上实测，学习功能关闭。数字是首选 / 前五（%）。

全拼，1800 条：

| 分组 | 条数 | Feather | 雾凇 + Songyan |
|---|---|---|---|
| 全部 | 1800 | 58.7 / 74.1 | 71.4 / 83.2 |
| 整句全拼，有上文 | 400 | 77.0 / 89.5 | 90.5 / 98.8 |
| 整句全拼，无上文 | 200 | 52.0 / 75.5 | 72.0 / 89.0 |
| 整句混打 | 200 | 37.5 / 56.5 | 60.5 / 75.5 |
| 整句首字母 | 200 | 12.5 / 23.0 | 27.5 / 38.5 |
| 词语全拼 | 300 | 88.0 / 96.0 | 92.3 / 98.3 |
| 词语混打 | 200 | 66.5 / 88.0 | 82.0 / 94.5 |
| 词语首字母 | 300 | 49.0 / 67.3 | 54.3 / 71.0 |

九宫格，900 条：

| 分组 | 条数 | Feather | 雾凇 + Songyan |
|---|---|---|---|
| 全部 | 900 | 59.7 / 72.7 | 80.9 / 91.2 |
| 整句，有上文 | 400 | 59.5 / 74.8 | 82.0 / 92.5 |
| 整句，无上文 | 200 | 34.0 / 47.5 | 66.5 / 79.5 |
| 词语 | 300 | 77.0 / 86.7 | 89.0 / 97.3 |

移植核对：引擎与离线原型在同样 1137 条上首选都是 72.6，只有 3 条首选不同。

可选配置（离线原型，1137 条全拼 / 300 条九宫格首选）：

| 配置 | 全拼 | 九宫格 | 备注 |
|---|---|---|---|
| 18M + 2M（现用） | 72.6 | 80.7 | |
| 18M 无语法 | 72.9 | 82.0 | 省 31 MB |
| 30M + 2M | 74.6 | 81.7 | 约多 9 MB 内存 |
| 18M + 2M，不含 `tencent` 词库 | 71.7 | 80.3 | 词表 90 减到 44 MB |

## 速度和内存

引擎逐键耗时（毫秒），205 条全拼、100 条九宫格，两套后端按 25 条一批交错测量：

| 设备与输入 | Feather p50 / p95 / p99 | 雾凇 + Songyan p50 / p95 / p99 |
|---|---|---|
| OPPO 全拼 | 51.2 / 122.0 / 164.5 | 28.9 / 73.1 / 95.6 |
| OPPO 九宫格 | 32.9 / 63.8 / 73.5 | 21.0 / 43.8 / 55.6 |
| Mac 全拼 | 18.9 / 44.3 / 57.7 | 9.2 / 23.4 / 32.0 |
| Mac 九宫格 | 12.6 / 26.4 / 30.7 | 7.2 / 14.2 / 18.0 |

Mac 测量时负载 8–10，数字偏高。

| 项目（OPPO） | Feather | 雾凇 + Songyan |
|---|---|---|
| 峰值内存，全拼 / 九宫格 | 219 / 262 MB | 97 / 118 MB |
| 进程启动并解第一键 | 1.3 s | 0.09 s |

引擎比离线原型慢一倍左右（原型全拼 p95 33 ms）。在手机上分段计时（前 60 条全拼，毫秒）：

| 步骤 | 平均 | p50 | p95 |
|---|---|---|---|
| 解码整句和开头字词 | 24.1 | 23.1 | 44.0 |
| 打错键纠错 | 13.9 | 5.4 | 49.9 |
| 英文补全 | 0.1 | 0.0 | 0.0 |

分段计时每键都跑纠错，引擎会跳过一部分，所以三项之和高于引擎实测。

## 验收对照

| 标准 | 结果 |
|---|---|
| 有上文的整句全拼首选 ≥ 90% | 90.5%，通过（余量 0.5） |
| 首字母、混打不低于 Feather | 通过 |
| 九宫格不低于 Feather | 80.9 对 59.7，通过 |
| 手机逐键 p95 不高于 Feather | 全拼 73 对 122 ms，九宫格 44 对 64 ms，通过 |

测试集没有打错键和英文输入，纠错、英文补全和联想的质量没有量化。

## 日常用语测试集

上面的测试集来自公文和任务型对话，一半是首字母或混打，和实际使用差得远。
另做了一套：语料取本机过去和 AI 对话里手打的中文，上文只用同一条消息里前面的部分，
全拼 760 条、九宫格 200 条。打错键由程序按相邻键、打反、漏键、多键生成。
语料含个人内容，`data/daily/` 和 `results/daily/` 已加进 `.gitignore`。

首选准确率（验收分区，约三分之二的用例）：

| 分组 | 条数 | 带语法 | 去语法 |
|---|---|---|---|
| 日常短句 | 130 | 83.1 | 80.0 |
| 分段长句 | 51 | 78.4 | 76.5 |
| 短回复和词语 | 57 | 91.2 | 89.5 |
| 英文术语后的中文 | 37 | 89.2 | 94.6 |
| 打错键，错一处 | 139 | 58.3 | 58.3 |
| 打错键，错两处 | 39 | 64.1 | 64.1 |
| 正确输入合计 | 333 | 73.6 | 72.7 |

**语法模型保留。** 事先定的标准是总体下降不超过 0.5 点、任一组不超过 2 点，去掉后分别是 0.9 和 3.1。
丢掉的例子：菜单→彩蛋、现在还是不对→现在还是部队、这个去掉→这个曲调。
差异只有个位数条，样本不大；如果安装包体积更重要，可以再议（去掉省约 31 MB，峰值内存少约 30 MB）。

### 纠错耗时

试过两种做法：

- **整句读法弱才纠错：不采用。** “错了仍能读通”的输入分数不低，会被跳过。调参分区上打错键组前两位命中从 78.7 降到 73.8，耗时收益很小。
- **长串只允许错一处：不采用。** 错两处的长句前两位命中从 66.7 掉到 4.8。
- **逐键复用纠错搜索结果：已采用。** 末尾之前各位置的结果不随新按键变化，缓存下来即可。960 条用例新旧候选逐条一致，退格、改中间字母和换上文由单元测试 `fuzzy_reuse_matches_fresh_search` 覆盖。

OPPO 手机逐键耗时（毫秒，全拼 200 条、九宫格 100 条，四种配置按 25 条一批交错）：

| 全拼配置 | p50 | p95 | p99 |
|---|---|---|---|
| 改前，带语法 | 27.6 | 73.7 | 98.7 |
| 改后，带语法 | 19.0 | 43.8 | 61.4 |
| 改前，去语法 | 23.5 | 66.2 | 95.8 |
| 改后，去语法 | 17.1 | 40.0 | 56.3 |

九宫格不走纠错，这次改动不影响它。

### 这套用例暴露的问题

- 中文状态下敲英文术语，50 条里有 42 条原样字母排在第 6 位，前面全是拼凑的中文。
- 错一处的 200 条里，有 34 条首选是纠错插入的错误结果。

```sh
cd bench/songyan_eval
python daily_make.py ~/.cursor/projects data/daily   # 需要 pypinyin、jieba
./target/release/songyan_eval --sources < data/daily/full.tsv > results/daily/full.tsv
python daily_score.py data/daily/cases.jsonl --split test now=results/daily/full.tsv
```

## 和 Feather 的行为差异

- 中文联想来自 Songyan，词和排序与 Feather 不同。
- 英文联想：Songyan 不会在英文单词后面接英文，改为给一张固定的常用词表打分，效果比 Feather 弱。
- 英文补全从雾凇英文词表里按前缀查，再由模型排序。
- 纠错的阈值是按 Feather 的分数调的，没有按新后端重调。
- 九宫格左栏的读法来自雾凇的音节表。

## 复现

```sh
cd bench/songyan_eval && cargo build --release
./target/release/songyan_eval < data/test.tsv > results/engine/songyan_full.tsv
./target/release/songyan_eval --t9 < data/test_t9.tsv > results/engine/songyan_t9.tsv
# 加 PIME_MODEL=../../models/feather/onnx 得到 Feather 对照
python3 report.py acc data/test.jsonl feather=results/engine/feather_full.tsv songyan=results/engine/songyan_full.tsv
python3 report.py lat songyan=results/phone/eng_new_full.tsv
```

## 待办

1. 中文读法很弱时，把原样字母提前（见日常用语测试集）。
2. 装上带输入日志的版本用几天，用真实错键替换程序生成的。
3. 手机上装 APK 实际打字，确认纠错和联想的体感。
4. 试用没问题后删掉 Feather、`ort`、`tokenizers`。
5. 决定 GPL-3.0 能否接受。
6. 在 Windows 上编译验证。

## 许可

Songyan 运行时和权重、雾凇词库都是 **GPL-3.0**。运行时静态链接进了输入法，
对外分发带新后端的安装包时，需要按 GPL-3.0 提供整个应用的源码。原来的 Feather 是 Apache-2.0。
发布前需要先决定能不能接受。
