<img src="share/ultrareader.svg" width="96" alt="">

# UltraReader

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md)

一个为侧放笔记本设计的本地电子书和 PDF 阅读器，支持单页与双页阅读、搜索和空中手势翻页，可以打开 **PDF、EPUB、MOBI / AZW3、FB2、Word（DOCX）、ODT、HTML、Markdown、TXT 和 CBZ / CBT 漫画**。界面使用 **Native Shell（NSH）、TSX 和 Omarchy 原生组件**；Rust nshm 模块负责读取文档，并通过 C++ FFI 调用本地手势识别引擎。

![书架主页：正在读的书和进度、阅读目标、最近加入的书](docs/img/zh/home.webp)

<table>
  <tr>
    <td width="50%"><img src="docs/img/zh/read-sepia.webp" alt="纸色背景的双页"><br>看书时，整个窗口就是书页的颜色</td>
    <td width="50%"><img src="docs/img/zh/read-dark.webp" alt="夜间的双页"><br>同样两页，夜间配色</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/zh/player.webp" alt="朗读的播放页，有封面和逐句文稿"><br>朗读，带逐句文稿</td>
    <td width="50%"><img src="docs/img/zh/columns.webp" alt="双栏 PDF，侧栏显示目录"><br>双栏 PDF 和它的目录</td>
  </tr>
</table>

## 功能

- **PDFium 渲染** PDF，与 Chrome 的 PDF 引擎同源。
- **可以试用的第二个 PDF 引擎**：[pdfium-rs](https://github.com/caoshengdong/pdfium-rs)，用 Rust 重写的 PDFium。在设置的“PDF 引擎”里打开，文档开着时也能切换。它还是实验性的，默认关闭。PDFium 始终在后台：页面尺寸和目录由它读取，有表单字段的页面，以及另一个引擎出错的页面也由它显示。
- **电子书排成页面**：EPUB 2 和 3、MOBI 和 AZW3（KF8）、FB2（含压缩包）、DOCX、ODT、HTML、Markdown、常见编码的纯文本，以及 CBZ 和 CBT 漫画。书由阅读器自己排成一页一页，所以缩略图、双页、搜索、选字、高亮、书签、标签页和手势都和 PDF 一样可用。
- **电子书排版**：字号、字重、任意已安装的字体（中日韩和西文可以分别选）、行距、段落间距、字间距、首行缩进、页边距、两端对齐，长单词可以在行尾断开。调整之后，阅读位置、书签和高亮仍然跟着原来的文字。
- **单页、双页和封面单独一页的双页**，均可逐页翻阅或连续滚动。
- **全文搜索**，高亮并列出全部结果，可以区分大小写、全字匹配，也可以在书架上的所有书里搜索。
- **目录和链接**：目录可以折叠和筛选；PDF 没有目录时，根据标题自动生成。指向链接、引文或“图 3”这样的文字，就能看到它指向的内容。每次跳转后都可以返回。
- **命令面板**（Ctrl+K）：命令、章节、文档、页码和百分比，都在一个输入框里。
- **对照阅读**：同一份文档的两处并排显示；还有所有页面一览，以及只显示页面的演示模式。
- **PDF 文字版**：把 PDF 的文字像电子书一样重新排版，适合小窗口。
- **选择与复制文字**：拖动选择，可以跨页；双击选词；右键菜单按所选内容给出操作。
- **书签、高亮和批注**：可以高亮、加下划线或删除线，在页面上手写、贴便签。单份文档或所有文档的笔记都列在侧栏里，可以导出为 Markdown、HTML、CSV 或纯文本。原文件不会改动；需要时可以另存一份带批注的 PDF。
- **书架**：主页上是正在读的书、阅读目标和最近加入的书，侧栏里是书架、笔记、书库和书单。书架显示所选文件夹里的书，有封面、搜索、排序、收藏和书单；还可以从**网上书库**（OPDS）下载免费的书，或者连接自己的 calibre。
- **朗读**：标出正在读的句子并自动翻页，回到书架也不会停。播放页上有封面、逐句文稿、目录、倍速和定时停止；点一句，或在书页上点右键，就从那里读起。声音可以用系统的，也可以用自己电脑上的开源语音程序（例如 [Kokoro-FastAPI](https://github.com/remsky/Kokoro-FastAPI)），或者填自己的密钥使用 MiniMax、ElevenLabs、Azure、阿里云百炼 CosyVoice，以及其他提供 `/v1/audio/speech` 接口的服务。只有你选了云端服务，正在读的句子才会发给它；密钥只存在系统的密码库里。页面也可以自动滚动，还有标出当前行的阅读尺。
- **书的知识图谱**（`k`）：接上你自己的大模型，它会一章一章地读，列出人物、群体、地点、事件、事物、作品和概念，以及它们的关系。见[下文](#知识图谱)。
- **查词**：使用离线词典（StarDict），也可以在你点击后到网上查。查过的词会以卡片形式再来问你。
- **阅读统计**：每天和每份文档的阅读时间、本章和全书的剩余时间，以及每日目标。
- **备份和同步**：所有记录可以存成一个文件，也可以通过你自己同步的文件夹（例如用 Syncthing）在几台电脑之间合并。
- **多文档标签页**：每份文档各自保留页码、缩放和排列。
- **裁掉白边**：裁去所有页面共有的白边，让文字更大。
- **按栏阅读**：双栏论文一次放大一栏，读到栏尾按空格键接着下一栏，扫描件也能用。
- **填写表单**：直接在页面上填写文字栏、勾选框和选项，并另存为新的 PDF。
- **打印 PDF**：可以选页码、份数、双面，以及是否带上批注。
- **从 PDF 回到 LaTeX 源文件**：旁边有 SyncTeX 文件时，点右键就能在编辑器里打开对应的那一行。
- **十四种主题**：默认是跟随系统的中性浅色和深色，另有一组暖色，以及 Tokyo Night、One Dark、Nord、Dracula、Catppuccin、Gruvbox、Rosé Pine、Solarized；也可以跟随 Omarchy 桌面的主题。
- **所有设置都在一个窗口里**（齿轮，或 Ctrl+,）：主题和语言、页面显示、知识图谱用的模型和密钥、朗读的声音和密钥、放书和词典的文件夹、同步和备份、手势和快捷键。密钥也可以在这里删除。
- **十九种界面语言**：跟随系统，或在设置里选择。
- **按自己的习惯排版**：字体、字号、字重、间距和页边距，可以对所有电子书生效，也可以只用于一本；中文书可以换成简体或繁体。
- **接着上次读**：每份文档各自记住页码、页内位置、缩放、旋转和页面排列，并列出最近打开的文件；窗口大小、侧栏和页面颜色也会保留；支持拖放文件和有密码的 PDF（不保存密码）。
- **看书时只有书**：窗口换成书页的颜色，工具栏在指针离开后淡出。“主题与版式”（Aa）里可以调字号，选六种外观，切换单双页和翻页方式。
- **页面颜色**：原色、纸色、夜间和另外几种，也可以自己选两种颜色；发灰的扫描件可以加深文字。
- **自动、适应整页、适应页宽和适应页高**，支持缩放；适应整页时水平、垂直居中。
- **PDF 内容旋转与窗口旋转相互独立**，工具栏、缩略图、设置和摄像头预览可随窗口一起旋转。
- **响应式阅读布局**：旋转或窄窗口中缩略图位于页面下方，也可隐藏以增加阅读面积。
- **本地手势翻页**：双击捏合，或捏住页面左右拉动。滚动、缩放和光点指示可另外开启。
- **键盘快捷键**：几乎所有操作都有，并且可以更改（F1）。
- **本地摄像头处理**：图像只在本机内存中处理，不会上传。除非你为了改进识别而打开录制，否则也不会保存。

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

有几项功能会用到系统里的程序：用系统声音朗读需要 Speech Dispatcher（`spd-say`）和一个语音，保存云端语音的密钥需要 libsecret（`secret-tool`），打印需要 CUPS（`lp`），断词需要这本书语言的断词规则（例如软件包 `hyphen-en`）。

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

## iPhone（试验版）

`nsh-app/Phone.tsx` 是手机版阅读器：书架可以查找、排序和删除书，阅读页占满屏幕，点按或滑动翻页。长按文字可以划线、写批注或复制，所有笔记集中在单独的一页。双指可以放大 PDF 或调大书的字号，双击放大到一栏的宽度。还有书内搜索、目录、书签和笔记列表，跳转后也能回到原来的页面。

可以听书：用系统自带的声音，或填自己的密钥用在线服务的声音。正在读的句子会标出来，页面跟着翻；锁屏后继续读，锁屏上显示书名和封面，可以播放、暂停、跳到上一句或下一句。还有语速、切换章节和定时关闭。进度和笔记可以和电脑互通：两边选同一个都能访问的文件夹即可，比如 iCloud 云盘里的。

[知识图谱](#知识图谱)在手机上也有：用在线的模型读书，读的时候让应用留在屏幕上；也可以直接获取别人贡献的，不需要模型。

所有设置都在第三个标签页：主题和语言、书的版式、模型和密钥、朗读的声音和密钥，以及同步。看书时从“主题与版式”也能打开同一份设置。密钥存在手机的钥匙串里。

电子书解析和排版与桌面版共用；PDF 只用 [pdfium-rs](https://github.com/caoshengdong/pdfium-rs) 绘制，所以只需要编译 Rust。装好 Xcode 和 Rust 目标 `aarch64-apple-ios-sim` 后运行：

```bash
cd nsh-app
nsh run Phone.tsx --target ios
```

这样运行的是开发版：它通过 WebSocket 从电脑上取界面，命令一结束就只剩白屏。要能独立运行的应用，请打包：

```bash
nsh package Phone.tsx --target ios-simulator --run
```

用加号按钮，或在“文件”里放进应用的文件夹来添加书。表单还没有搬到手机上，选字只能在一页之内；目前只在模拟器里运行过，锁屏和耳机的按键、iCloud 云盘里的文件夹还要到真机上试。

## 快捷键

| 按键 | 操作 |
| --- | --- |
| Ctrl+O | 打开电子书或 PDF |
| Space、Shift+Space | 向下、向上阅读，到页尾或页首时翻页 |
| ↓、↑ | 小幅滚动，到页尾或页首时翻页 |
| →、PageDown；←、PageUp | 下一页；上一页 |
| Ctrl+[、Alt+←；Ctrl+]、Alt+→ | 回到跳转前的页面；再前进 |
| Ctrl+PageDown、Ctrl+PageUp | 下一章、上一章 |
| Ctrl+K | 命令面板 |
| Ctrl+B | 书架 |
| Ctrl+P | 打印 |
| Ctrl+D | 为本页添加或移除书签 |
| Ctrl+F | 搜索文档 |
| Ctrl+G、Ctrl+Shift+G | 下一个、上一个结果 |
| Ctrl+C | 复制选中的文字 |
| Ctrl+A | 选中本页全部文字 |
| H | 高亮选中的文字 |
| W、E | 在页面上手写；贴便签 |
| D | 查选中的词 |
| L | 用键盘打开链接 |
| M、' | 用一个字母记下位置；回到记下的位置 |
| O、B | 所有页面一览；在旁边对照本页 |
| T | 重排 PDF 的文字，或回到原版页面 |
| X | 把页面的一部分复制成图片 |
| S | 朗读、暂停和继续 |
| A、U | 自动滚动；阅读尺 |
| I | 文档信息 |
| F5 | 演示 |
| Ctrl+W | 关闭标签页 |
| Ctrl+Shift+T | 重新打开关闭的标签页 |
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
| Ctrl+, | 设置 |
| Ctrl+. | 在页面旁显示 / 隐藏阅读设置 |
| F | 循环切换自动、页宽、页高和整页适配 |
| C | 裁掉或恢复白边 |
| V | 按栏阅读或看整页 |
| +、−、Ctrl+滚轮 | 放大、缩小 |
| G | 开启 / 关闭手势（首次使用时打开引导） |
| Esc | 退出当前方式，或关闭最上层打开的东西 |
| F1 | 查看和更改快捷键 |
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
docs/                             落地页（GitHub Pages）和截图
nsh-app/
  App.tsx                         应用入口、窗口与快捷键
  App.test.tsx                    无界面与 GTK 集成测试
  Reading.test.tsx                双页、搜索、目录、选字等测试
  Notes.test.tsx                  书签、高亮、跨页选字和裁白边测试
  Tabs.test.tsx                   多文档标签页测试
  Interface.test.tsx              语言和主题测试
  Books.test.tsx                  电子书及其排版的测试
  Navigate、Documents、Shelf、    链接和命令面板、文档、书架、网上书库、词典、
  Catalogs、Dictionary、Speech、  朗读、阅读方式、表单和同步的测试
  Modes、Forms、Sync .test.tsx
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
  ultra-book/                     读取电子书、文档和漫画，以及词典和网上书库
  ultra-typeset/                  把书排成页面：字形、断行、绘制、搜索、选字
  ultra-pdf/                      通过 PDFium 的 C 接口或 pdfium-rs 读取 PDF
  ultra-ontology/                 模型从书里找到的内容：提问、核对、归并、图谱
server/                           供大家贡献和获取这些内容的服务器（可选）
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

不支持：带 DRM 的书（Kindle、Apple Books 等商店出售的）、DjVu、CBR 及其他 RAR 或 7z 压缩包、KFX。固定版式的 EPUB 会按流式文字显示。不支持竖排、注音和 MathML；表格逐行显示；CSS 只用于强调、对齐和缩进。MOBI 和 AZW3 只用本项目自己生成的文件测试过，没有用商店里的书测试过。

`tests/data/books/` 里的样本书由 `crates/ultra-book` 下的 `cargo run --example fixtures -- ../../tests/data/books` 生成。

## 知识图谱

打开一本书或一份 PDF，按 `k`，或点工具栏上三个圆圈的按钮。

- **连接模型**：Claude、OpenAI、DeepSeek、通义千问、Kimi，或者其他兼容 OpenAI 接口的服务，用你自己的密钥。用 [Ollama](https://ollama.com) 时模型就在你的电脑上，什么都不会发出去。
- **开始读**：可以读全书，也可以只读当前章。开始之前会告诉你要发出多少文字、发给谁、大约多少钱。随时可以暂停，读完的部分都会留下。
- **每一条都要附原文**。引文会在书里核对，找不到的那条直接丢掉。引文是真的，不等于结论一定对，所以每一条都标明了出处。
- **跳到原文**：选一个人或一件事，点章节就跳到那一处，并把文字标出来。读书时，侧栏里也有同一份列表。
- **图谱**：看全书最重要的，看某一个周围的，或者看两个之间最短的联系。
- **修正**：把其实是同一个的两项合并，或者去掉一项。以后重新读也会保留。
- **导出**为 Markdown 或 JSON。
- **愿意的话可以分享**：你自己或别人架设的[小服务器](server/README.md)收集大家读出来的内容，同一本书就不必让模型再读一遍。应用里没有内置任何服务器地址。书的原文、引文和你的笔记都不会发给它。

读出来的内容每本书存一个文件，所有书之间的联系存在嵌入式图数据库 [Grafeo](https://github.com/GrafeoDB/grafeo) 里。把一部书的知识都落到原文出处上，这个想法来自《史记》知识库 [shiji-kb](https://github.com/baojie/shiji-kb)；这里没有使用它的文字和数据。

## 语言与主题

界面用简体中文书写，这些文字同时是其他语言表（`nsh-app/src/locales/`）的键。英文是手写的；其余语言由机器翻译，尚未经母语者校对，欢迎指正。暂不包含从右向左书写的语言，因为界面布局还不能镜像。改动界面文字后请运行 `python3 tools/locales.py check`，它会报告缺少的译文和不一致的占位符。

一个主题就是 `nsh-app/src/themes.ts` 里的一行十三种颜色。无论用哪个主题，组件库的控件都是直角的。

## 图标

只有一个图形：一张 1 : √2 的页面，高度为图标的 1/φ，页角沿半径为页宽 1/φ 的圆翻起，作图见 [logo-construction.svg](share/logo-construction.svg)。

## 许可证与隐私

UltraReader 使用 [MIT 许可证](LICENSE)。第三方组件和模型保留各自许可证，来源见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

电子书、PDF 文件与摄像头图像均在本机处理，摄像头画面绝不上传。只有在你连接了云端的模型或声音时，书里的文字才会离开这台电脑：你让模型读的章节，或者正在朗读的句子，会发给你选的那个服务。模型读出来的内容，只有在你主动贡献时才会发给服务器。只有你主动开启录制时，画面才会保存在本机。阅读位置、笔记、统计和最近文件的路径也只保存在本机，可在设置中清除。只有在你要求时应用才会联网：使用上面这些服务、打开你添加的网上书库，或者到网上查词，后者由浏览器打开。同步文件夹里的笔记和记录是普通文件，能读取那个文件夹的人都能看到。
