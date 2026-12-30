# 超小模型拼音输入法

本地简体拼音输入法。用 37.5 MB 的知意 Feather 模型把拼音直接写成汉字，不带现成词库。个人用过的词记在本机，用来调整以后的候选顺序。

## 模型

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
- 空格和数字选词，方向键移动高亮，翻页，退格，回车上屏字母，Esc 取消
- Shift 切换中英文
- 选过的词会记住：三字以上选一次、两字选两次后排到前面；重启后还在；可以删掉一条或全部清空
- 记录只放在本机

## 怎么用

先编译核心：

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

交互时输入拼音后回车看候选，数字选词，空行上屏首选，`r` 重排，`d` 删除首选记录，`c` 清空记录，`q` 退出。

macOS：

```bash
./macos/build.sh
./macos/install.sh
```

输入法名字是“小智”。系统要在退出登录并重新登录后，才会把新输入法列进系统设置和菜单栏。登录后如果列表里还没有，到系统设置 → 键盘 → 输入法 → 编辑 → 添加，在简体中文里选“小智”。本地使用用了临时签名。

Windows：代码在 `windows/` 和 `server/`。输入法 DLL 通过命名管道把按键交给单独的 `pime-server.exe`，模型不进每个应用程序。需要在 Windows 上编译 32 位和 64 位 DLL 后再运行 `windows/register.ps1`。

## 这台 Mac 上的速度

默认 4 线程、beam 6、按键路径不做整句重排。停顿约 0.18 秒后再重排。

| 输入 | 首选 | 逐键 p95 |
| --- | --- | --- |
| nihao | 你好 | 18 ms |
| jintiantianqihenhao | 今天天气很好 | 34 ms |
| womenmingtianyiqiquchifan | 我们明天一起去吃饭 | 37 ms |
| womenjintianxiawusandiankaihui | 我们今天下午三点开会 | 49 ms |
| wmsj | 我没睡觉 | 12 ms |

10 个音节的逐键 p95 在 50 ms 以内。更长的句子会超过这个数，例如 14 个音节的“这个方案我觉得还要再讨论一下”p95 约 52 ms。模型一次最多处理 24 个音节，再长就先出前一段。

输入法进程起来后大约占用 250 MB 内存。模型加载大约 0.5 秒，启动时会先跑一句“你好”做预热。

## 测试

```bash
cd core
cargo test --release
```

覆盖切分、和参考实现一致的两句整句、选词后置顶并在重启后保持、个人记录读写。查询在内存里完成，单次低于 1 ms。
