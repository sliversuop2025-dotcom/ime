# 超小模型拼音输入法

本地简体拼音输入法。用 37.5 MB 的知意 Feather 模型把拼音直接写成汉字。另带一份词频表（结巴分词词典裁剪，MIT，见 `core/data/LICENSE.jieba`），只用来给模型生成的候选排序。个人用过的词记在本机，用来调整以后的候选顺序。

## 模型

仓库不包含模型权重。下载方法见 [models/README.md](models/README.md)。

现在还支持第二套后端：雾凇词库 + Songyan 打分模型（GPL-3.0），生成 `models/songyan/` 后打包脚本默认用它。说明和测试数据见 [docs/songyan-decoder.md](docs/songyan-decoder.md)。下面是 Feather 后端的情况。

在这台 Mac（M4 Pro）上用同一批 45 句对比了四个小模型，最后选用 `zhiyi-zhen-feather-E25M`：

| 模型 | 许可 | 全拼首选 | 说明 |
| --- | --- | --- | --- |
| Feather E25M | Apache-2.0 | 88.9% | 有 ONNX，支持全拼和首字母 |
| Mini E15M | Apache-2.0 | 64.4% | 更小，准确率明显低 |
| songyan 30M | GPL-3.0 | 91.1% | 很快，但只接受完整音节 |
| VimeML 20M | GPL-3.0 | 95.6% | 最准，但更慢，而且是 GPL |

纯首字母仍然偏弱，这是模型本身的限制。全拼日常句子可以用。

## 现在能做什么

- 全拼、首字母、`'` 分隔、中文标点
- 4 个音节以内常用字词优先
- 个别字母打错也给候选：按到邻键、漏字母、多字母、相邻字母打反。4 到 10 个字母容一处错，11 到 24 个容两处；只打首字母时不纠，末尾音节还没打完时只纠打反（九宫格不做）
- 空格和数字选词，左右键移动高亮，下键展开候选网格、上键收起，翻页，退格，回车上屏字母，Esc 取消
- Shift 切换中英文
- 电脑上中文模式出中文标点（数字后面的 `.`、`,`、`:` 保持英文）；打到一半敲 `-`、`_`、`@` 等或大写字母，这一段按英文处理，空格或回车原样上屏
- 上下文优先。没有上文时（空白处、句号或回车之后）按常用度和你的选择排单字；有上文时，一两个字的个人选择只在差距不大时改变顺序
- 逐字选也方便：全拼先列整句和几个常用词，接着是常用单字，生僻同音词和拆开硬凑的词在后面。选了前一个字以后，后面的单字按常用度排，不跟着前一个字走；以前接在同一个字后面选过的排第一
- 选过的词会记住：没有上文时，三字以上选一次、单字和两字选两次后排到前面；重启后还在；可以删掉一条或全部清空
- 学过的词能用在整句里：分字选出“芸熙”一次，之后打 `yunxijintianlaile` 就能直接出“芸熙今天来了”
- 中文状态下打词表里有的英文单词（`docker`、`commit`），原文排在前两位；词表里没有的选过一次后排第一
- 模糊音：z/zh、c/ch、s/sh、n/l、f/h、r/l、an/ang、en/eng、in/ing、ian/iang、uan/uang 分别开关，默认全关，只对全拼有效。Android 和 iOS 在“键盘”设置里，macOS 在输入法菜单里，Windows 设环境变量 `PIME_FUZZY`（各位的意思见 `core/include/pime.h`）
- 记住打错的拼音：退格改、Esc 重打、上屏后删掉重打，下次输入同样的串直接给出当时改成的字词（九宫格不做；Windows 上暂时认不出“上屏后删掉重打”）
- 按习惯调整顺序：特意选的（非首选、分几次拼出来、删掉后改选），两字及以上选一次，下次同一串按键直接排第一；单字只在没有上文或前两个字相同时提前。同一串按键只认最近一次。先打声母简拼没找到、删掉改打全拼的，下次简拼也给出来。上屏后删掉、用同一串按键改选别的字词，删掉那次记的次数会撤销。标点带出和切换应用时的自动上屏不算
- 记录只放在本机

## 输入日志

默认开启。记录文件旁边的 `events.jsonl`（macOS 和 Windows 在 `PinyinIME` 目录，Android 在应用私有目录）按行记下每次上屏敲的按键、各步选了第几个、当时排在前面的候选、前面最多 16 个字（连续 4 位以上的数字打码），以及打一半放弃、上屏后删掉、删除候选记录、选联想词。超过 20 MB 换新文件，只留一个旧的。不上传。Android 和 macOS 的密码框不经过引擎，不会记到；Android 上声明不要个性化学习的输入框不记日志也不学习。Windows 的密码框没有验证过。

- Android 在“输入与记录”里开关、导出；macOS 始终记录（菜单里的字数和速度统计靠它），文件在 `~/Library/Application Support/PinyinIME/`；Windows 设环境变量 `PIME_JOURNAL=0` 关闭；命令行工具不记
- Android 清空个人记录会同时删掉日志；macOS 菜单里没有清空按钮

```bash
python3 tools/journal_report.py 导出的日志.jsonl --cases cases_mine.tsv
```

给出首选命中率、常排不到第一和常放弃的输入；`--cases` 导出成和 `bench/cases_pinyin.tsv` 相同的格式。

## 怎么用

先按 [models/README.md](models/README.md) 下载权重，再编译核心：

```bash
cd core
cargo build --release
```

命令行：

```bash
./core/target/release/pime --model models/feather/onnx --keys nihao
./core/target/release/pime --model models/feather/onnx --bench
./core/target/release/pime --model models/feather/onnx
```

交互时输入拼音后回车看候选，数字选词，空行上屏首选，`d` 删除首选记录，`c` 清空记录，`q` 退出。

macOS：

```bash
./macos/build.sh
./macos/install.sh
```

输入法名字是“小智”。`install.sh` 会把它直接写进当前用户的启用列表，并让系统重建菜单栏的输入法列表，不用注销或重启，装完从菜单栏切换即可；已经打开的应用如果打不出字，退出后重新打开。本地使用用了临时签名。

Windows：代码在 `windows/` 和 `server/`。输入法 DLL 通过命名管道把按键交给单独的 `pime-server.exe`，模型不进每个应用程序。需要在 Windows 上编译 32 位和 64 位 DLL 后再运行 `windows/register.ps1`。

Android：

```bash
./android/build.sh
cd android
./gradlew assembleRelease
adb install -r app/build/outputs/apk/release/app-release.apk
adb shell cmd package compile -m speed -f local.xiaozhi.ime
```

日常使用装 release 包：debug 包的界面代码跑得慢一倍左右。最后一条命令让系统立刻预编译，每次重装后都要再跑一次。只打包 arm64。安装后打开“小智”，按页面上的两步启用并切换到这个输入法。

- 键盘默认九宫格，可换 26 键和英文；有数字、符号、表情页，候选可以展开成网格
- 九宫格由语言模型在读音约束下解码数字串，左栏可以点选第一个音节的读法
- 设置里可以改默认布局、键盘高度、按键震动和声音、按键气泡、深浅色，开关“记住选过的词”和输入日志、导出日志、清空个人记录
- 还没有语音、手写、剪贴板和常用语
- 个人记录和输入日志只留在本机

九宫格的准确率比全拼低。用 `bench/cases_pinyin.tsv` 的 45 句测（`cargo run --release --example t9_eval`，Mac M4 Pro）：全拼首选正确 38 句；九宫格首选 31 句、前五 38 句，逐键 p50 13 ms、p95 27 ms。

## 这台 Mac 上的速度

默认 4 线程、beam 6。候选在按键时一次算完，显示后不再调整顺序。

| 输入 | 首选 | 逐键 p95 |
| --- | --- | --- |
| nihao | 你好 | 18 ms |
| jintiantianqihenhao | 今天天气很好 | 34 ms |
| womenmingtianyiqiquchifan | 我们明天一起去吃饭 | 37 ms |
| womenjintianxiawusandiankaihui | 我们今天下午三点开会 | 49 ms |
| wmsj | 我们睡觉 | 12 ms |

10 个音节的逐键 p95 在 50 ms 以内。更长的句子会超过这个数，例如 14 个音节的“这个方案我觉得还要再讨论一下”p95 约 52 ms。模型一次最多处理 24 个音节，再长就先出前一段。

输入法进程起来后大约占用 250 MB 内存。模型加载大约 0.5 秒，启动时会先跑一句“你好”做预热。

## 测试

```bash
cd core
cargo test --release
```

覆盖切分、和参考实现一致的两句整句、选词后置顶并在重启后保持、个人记录读写、按习惯调序和输入日志。查询在内存里完成，单次低于 1 ms。
