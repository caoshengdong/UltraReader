<img src="share/ultrareader.svg" width="96" alt="">

# UltraReader

[English](README.md) | [简体中文](README.zh-CN.md)

一个为侧放笔记本设计的本地电子书和 PDF 阅读器，支持单页与双页阅读、搜索和空中手势翻页，可以打开 **PDF、EPUB、MOBI / AZW3、FB2、TXT 和 CBZ 漫画**。界面使用 **Native Shell（NSH）、TSX 和 Omarchy 原生组件**；Rust nshm 模块负责读取文档，并通过 C++ FFI 调用本地手势识别引擎。

## 功能

- **PDFium 渲染** PDF，与 Chrome 的 PDF 引擎同源。
- **可以试用的第二个 PDF 引擎**：[pdfium-rs](https://github.com/caoshengdong/pdfium-rs)，用 Rust 重写的 PDFium。在设置的“PDF 引擎”里打开，文档开着时也能切换。它还是实验性的，默认关闭。PDFium 始终在后台：页面尺寸和目录由它读取，表单、没有自带外观的批注，以及另一个引擎出错的页面也由它显示。
- **电子书排成页面**：EPUB 2 和 3、MOBI 和 AZW3（KF8）、FB2（含压缩包）、常见编码的纯文本，以及 CBZ 漫画。书由阅读器自己排成一页一页，所以缩略图、双页、搜索、选字、高亮、书签、标签页和手势都和 PDF 一样可用。
- **电子书排版**：字号、行距、页边距、衬线或无衬线字体、两端对齐。调整之后，阅读位置、书签和高亮仍然跟着原来的文字。
- **单页、双页和封面单独一页的双页**，均可逐页翻阅或连续滚动。
- **全文搜索**，高亮并列出全部结果；**目录、文档内链接**，跳转后可返回。
- **选择与复制文字**：拖动选择，可以跨页；双击选词；右键菜单按所选内容给出操作。
- **书签、高亮和批注**：四种高亮颜色，每处高亮可以写批注，全部列在侧栏里，并能以 Markdown 复制。它们和阅读位置保存在一起，不写入 PDF 文件。
- **多文档标签页**：每份文档各自保留页码、缩放和排列。
- **裁掉白边**：裁去所有页面共有的白边，让文字更大。
- **显示表单域**（暂不支持填写）。
- **十四种主题**：默认是跟随系统的中性浅色和深色，另有一组暖色，以及 Tokyo Night、One Dark、Nord、Dracula、Catppuccin、Gruvbox、Rosé Pine、Solarized；也可以跟随 Omarchy 桌面的主题。
- **十九种界面语言**：跟随系统，或在设置里选择。
- **接着上次读**：每份文档各自记住页码、页内位置、缩放、旋转和页面排列，并列出最近打开的文件；窗口大小、侧栏和页面颜色也会保留；支持拖放文件和有密码的 PDF（不保存密码）。
- **原色、纸色、夜间**三种页面颜色。
- **自动、适应整页、适应页宽和适应页高**，支持缩放；适应整页时水平、垂直居中。
- **PDF 内容旋转与窗口旋转相互独立**，工具栏、缩略图、设置和摄像头预览可随窗口一起旋转。
- **响应式阅读布局**：旋转或窄窗口中缩略图位于页面下方，也可隐藏以增加阅读面积。
- **本地手势翻页**：双击捏合，或捏住页面左右拉动。滚动、缩放和光点指示可另外开启。
- **完整键盘快捷键**，支持翻页、缩放、适配、旋转、全屏和设置。
- **本地摄像头处理**：图像只在本机内存中处理，应用不会保存或上传摄像头画面。

应用不使用 Qt、Electron 或 WebView。

## 平台与依赖

当前打包应用面向 **Linux**。仓库包含 x86-64 Linux 版本的 PDFium、ONNX Runtime、手部模型及相应许可证说明。电子书由 `crates/` 里的 Rust 代码读取和排版，使用电脑上已安装的字体。

构建需要：

- [Native Shell（NSH）](https://github.com/longbridge/nsh)
- Rust 和 Cargo
- C++20 编译器
- CMake 3.25 或更高版本（用于原生核心测试）
- GTK4 和 SDL3
- 摄像头（仅手势翻页需要）

## 构建与测试

在项目根目录运行：

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

nsh check nsh-app
nsh test nsh-app
ULTRAREADER_TEST_FILE="$PWD/tests/data/two-pages.pdf" nsh test nsh-app --target linux
nsh package nsh-app --target linux --icon share/ultrareader.svg
```

测试覆盖真实 PDF 渲染、每种格式样本书的打开与排版、翻页、双页、搜索、目录、选字、密码、阅读位置、方向键、适配与居中、旋转、视口限制、缩略图滚动、手势练习和手势操作。GTK 测试使用真实测试 PDF，因为无界面测试无法操作原生文件选择窗口。

Rust 包有各自的测试：

```bash
for crate in ultra-book-model ultra-book ultra-typeset ultra-pdf; do (cd crates/$crate && cargo test); done
(cd nsh-app/ext/ultra-reader-native && cargo test)
```

原生手势核心的测试：

```bash
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build -j
ctest --test-dir build --output-on-failure
```

## 运行打包应用

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
'.nsh/out/UltraReader/UltraReader' path/to/book.epub
```

## 为当前用户安装

完成打包后运行：

```bash
bin/install
```

它会把应用、依赖库和手部模型复制到 `~/.local`（或 `$ULTRAREADER_HOME`）下，并安装启动器和图标。之后可运行 `ultrareader path/to/book.epub`，或从应用启动器打开 **UltraReader**。

## 快捷键

| 按键 | 操作 |
| --- | --- |
| Ctrl+O | 打开电子书或 PDF |
| Space、Shift+Space | 向下、向上阅读，到页尾或页首时翻页 |
| ↓、↑ | 小幅滚动，到页尾或页首时翻页 |
| →、PageDown；←、PageUp | 下一页；上一页 |
| Ctrl+[、Alt+←；Ctrl+]、Alt+→ | 回到跳转前的页面；再前进 |
| Ctrl+D | 为本页添加或移除书签 |
| Ctrl+F | 搜索文档 |
| Ctrl+G、Ctrl+Shift+G | 下一个、上一个结果 |
| Ctrl+C | 复制选中的文字 |
| Ctrl+A | 选中本页全部文字 |
| H | 高亮选中的文字 |
| Ctrl+W | 关闭标签页 |
| Ctrl+Tab、Ctrl+Shift+Tab | 下一个、上一个标签页 |
| Ctrl+1、Ctrl+2、Ctrl+3 | 单页、双页、封面单独一页的双页 |
| N | 切换原色、纸色、夜间 |
| Home、End | 第一页、最后一页 |
| R、Shift+R | 顺时针、逆时针旋转页面 |
| Ctrl+R | 窗口与界面逆时针旋转 90° |
| Ctrl+Shift+R | 窗口与界面顺时针旋转 90° |
| Ctrl+0 | 窗口方向复位 |
| Ctrl+Shift+M | 逐页翻阅 / 连续滚动 |
| Ctrl+T | 显示 / 隐藏侧栏 |
| Ctrl+Shift+F | 切换全屏 |
| Ctrl+. | 显示 / 隐藏阅读设置 |
| F | 循环切换自动、页宽、页高和整页适配 |
| C | 裁掉或恢复白边 |
| +、−、Ctrl+滚轮 | 放大、缩小 |
| G | 开启 / 关闭手势（首次使用时打开引导） |
| Esc | 依次关闭手势引导、搜索、选区和阅读设置 |
| F1 | 快捷键帮助 |
| Ctrl+Q | 退出 |

“最近打开”可以逐个移除，也可以全部清除（可撤销）。文件移动或改名后，重新选择它就会回到原来的位置，因为文档是按内容识别的。需要的话，可以在设置中打开“启动时继续上次的文档”。

## 手势控制

按 **G**。首次使用会打开引导：摄像头画面上会叠加手部骨架，识别到手之后可以逐个练习（不会翻动文档），然后启用。之后按 **G** 可直接开关。

摄像头可以在引导页选择。“自动选择”会优先使用外接摄像头（例如显示器自带的），其次才是电脑内置的；所选摄像头未连接时会暂用其他摄像头。引导页打开期间接入新摄像头，点“重新检测”即可识别。

默认只开启翻页手势：

| 手势 | 操作 |
| --- | --- |
| 拇指和食指快速捏两下 | 下一页 |
| 拇指和中指快速捏两下 | 上一页 |
| 捏住向左拉，再松手 | 下一页；没拉远时，松手前拉回原位即可取消 |
| 捏住向右拉，再松手 | 上一页 |

可以先捏稳、停一会儿再拉（5 秒以内）；这样拉得足够远时，不等松手就会翻页。想连着翻几页，可以在手收回时就捏住，2 秒内接着拉。手要举起来，稳住再捏。打字、放在桌上、挥动中，一出现就捏着东西，或从拳头状态合拢的手，都不会翻页。

其余手势默认关闭，可以在引导页的“更多手势”中逐个开启；关闭的手势完全不参与识别：

| 手势 | 操作 |
| --- | --- |
| 张手 / 握拳，保持约 0.6 秒 | 下一页 / 上一页 |
| 捏住后上下拉动 | 滚动 |
| 竖起食指 | 在页面上移动光点 |
| 竖起食指和中指，上下移动 | 放大、缩小 |

角落里的小窗显示手部骨架和即将触发的操作，不会显示摄像头画面。

识别器找到手掌后会逐帧跟踪，并把每次裁剪转正，因此手的角度不影响识别。姿势由 MediaPipe 手部关键点判断，PINTO 的预训练关键点分类器可以否决张手和握拳。摄像头输入和预览都会按窗口方向校正。

### 录制样本

引导页的“开始录制测试”会逐条提示动作并录下摄像头画面，用来衡量和改进识别；也可以选择阅读时录制。录制默认关闭，每次启动都要重新打开，进行中会一直显示“录制中”。需要安装 `ffmpeg`；不录声音；磁盘剩余不足 5 GB 时自动停止。

每段录像（`.mp4`）配一张逐帧数据表（`.csv`），存放在 macOS 的 `~/Library/Application Support/ultrareader/recordings`，或 Linux 的 `~/.local/share/ultrareader/recordings`，可在引导页全部删除。修改识别算法后，用同一批录像对比前后结果：

```bash
cmake --build build --target gesture_replay
./build/gesture_replay third_party/models ~/.local/share/ultrareader/recordings/*.mp4
```

“页面旋转”只旋转文档内容；“窗口旋转”会同时旋转工具栏、文档、缩略图、设置和摄像头预览。

摄像头装在屏幕上，屏幕转了它也跟着转，所以摄像头画面会按屏幕转过的角度转回来，手势方向保持不变：既包括窗口旋转，在 macOS 上也包括系统显示器设置里的旋转。Studio Display 会自己把摄像头画面转正，不再另行处理。Linux 上暂不跟随合成器里设置的旋转，请使用窗口旋转。

## 项目结构

```text
nsh-app/
  App.tsx                         应用入口、窗口与快捷键
  App.test.tsx                    无界面与 GTK 集成测试
  Reading.test.tsx                双页、搜索、目录、选字等测试
  Notes.test.tsx                  书签、高亮、跨页选字和裁白边测试
  Tabs.test.tsx                   多文档标签页测试
  Interface.test.tsx              语言和主题测试
  Books.test.tsx                  电子书及其排版的测试
  Gestures.test.tsx               手势测试（模拟摄像头）
  src/                            阅读器、工具栏、设置和手势组件
    themes.ts                     各主题的配色
    i18n.ts、locales/             界面语言：每种语言一张表
  ext/ultra-reader-native/
    src/lib.rs                    异步 Rust nshm 接口
    src/books.rs                  让电子书使用和 PDF 相同的接口
    build.rs                      C++ FFI 构建配置
crates/
  ultra-book-model/               书的模型：章节、段落、文字片段、图片、目录
  ultra-book/                     读取 EPUB、MOBI / AZW3、FB2、TXT 和 CBZ
  ultra-typeset/                  把书排成页面：字形、断行、绘制、搜索、选字
  ultra-pdf/                      通过 PDFium 的 C 接口或 pdfium-rs 读取 PDF
src/
  hand_pose.cpp                   根据关键点判断手部姿势
  gesture_*.cpp                   摄像头、手部跟踪与手势识别
  frame_rotation.cpp              摄像头图像旋转
  screen_turn.cpp                 系统给显示器设置的旋转
  ffi.cpp                         Rust 调用的 C ABI
tools/
  gesture_replay.cpp              用录下的手势回放检验识别
  locales.py                      列出界面文字，并检查每种语言的表
tests/                            原生测试与 PDF、电子书、图像测试数据
third_party/                      PDFium、ONNX Runtime、模型与许可证
share/                            桌面启动器、应用图标及其几何作图
```

## 电子书

一本书先被读成由段落、标题和图片组成的章节，再用电脑上的字体排成 420 × 595 点的页面，之后阅读器像对待 PDF 一样对待它。书里的位置按“章节、段落、字符”保存，所以改了字号也不会丢。

不支持：带 DRM 的书（Kindle、Apple Books 等商店出售的）、DjVu、CBR 及其他 RAR 或 7z 压缩包、KFX。固定版式的 EPUB 会按流式文字显示。没有断字，也不支持竖排、注音和 MathML；表格逐行显示；CSS 只用于强调、对齐和缩进。MOBI 和 AZW3 只用本项目自己生成的文件测试过，没有用商店里的书测试过。

`tests/data/books/` 里的样本书由 `crates/ultra-book` 下的 `cargo run --example fixtures -- ../../tests/data/books` 生成。

## 语言与主题

界面用简体中文书写，这些文字同时是其他语言表（`nsh-app/src/locales/`）的键。英文是手写的；其余语言由机器翻译，尚未经母语者校对，欢迎指正。暂不包含从右向左书写的语言，因为界面布局还不能镜像。改动界面文字后请运行 `python3 tools/locales.py check`，它会报告缺少的译文和不一致的占位符。

一个主题就是 `nsh-app/src/themes.ts` 里的一行十三种颜色。无论用哪个主题，组件库的控件都是直角的。

## 图标

只有一个图形：一张 1 : √2 的页面，高度为图标的 1/φ，页角沿半径为页宽 1/φ 的圆翻起，作图见 [logo-construction.svg](share/logo-construction.svg)。

## 许可证与隐私

UltraReader 使用 [MIT 许可证](LICENSE)。第三方组件和模型保留各自许可证，来源见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

电子书、PDF 文件与摄像头图像均在本机处理，应用不会上传文档或摄像头画面。只有你主动开启录制时，画面才会保存在本机。阅读位置和最近文件的路径也只保存在本机，可在设置中清除。
