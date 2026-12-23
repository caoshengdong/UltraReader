# Ultra PDF Reader

[English](README.md) | [简体中文](README.zh-CN.md)

一个为侧放笔记本设计的本地 PDF 阅读器，支持舒适的单页阅读和空中手势翻页。界面使用 **Native Shell（NSH）、TSX 和 Omarchy 原生组件**；Rust nshm 通过 C++ FFI 调用 PDFium 与本地手势引擎。

## 功能

- **PDFium 渲染**，与 Chrome 的 PDF 引擎同源。
- **单页与连续滚动**，支持虚拟化页面和可点击的缩略图。
- **自动、适应整页、适应页宽和适应页高**，支持缩放；适应整页时水平、垂直居中。
- **PDF 内容旋转与窗口旋转相互独立**，工具栏、缩略图、设置和摄像头预览可随窗口一起旋转。
- **响应式阅读布局**：旋转或窄窗口中缩略图位于页面下方，也可隐藏以增加阅读面积。
- **本地手势翻页**，提供分步引导、实时摄像头预览和随窗口方向校正的识别输入。
- **完整键盘快捷键**，支持翻页、缩放、适配、旋转、全屏和设置。
- **本地摄像头处理**：图像只在本机内存中处理，应用不会保存或上传摄像头画面。

应用不使用 Qt、Electron 或 WebView。

## 平台与依赖

当前打包应用面向 **Linux**。仓库包含 x86-64 Linux 版本的 PDFium、ONNX Runtime、手部模型及相应许可证说明。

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
ULTRAPDF_TEST_FILE="$PWD/tests/data/two-pages.pdf" nsh test nsh-app --target linux
nsh package nsh-app --target linux
```

测试覆盖真实 PDF 渲染、翻页、方向键、适配与居中、旋转、视口限制、缩略图滚动和手势设置。GTK 测试使用真实测试 PDF，因为原生文件选择器不会被无界面测试中的选择器 mock 替代。

原生核心测试：

```bash
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build -j
ctest --test-dir build --output-on-failure
```

## 运行打包应用

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
'.nsh/out/Ultra PDF Reader/UltraPDFReader' path/to/document.pdf
```

## 为当前用户安装

完成打包后运行：

```bash
mkdir -p "$HOME/.local/lib/ultrapdf" "$HOME/.local/share/ultrapdf/models"
cp '.nsh/out/Ultra PDF Reader/UltraPDFReader' "$HOME/.local/lib/ultrapdf/"
cp -R '.nsh/out/Ultra PDF Reader/nsh' "$HOME/.local/lib/ultrapdf/"
cp third_party/pdfium/lib/libpdfium.so "$HOME/.local/lib/ultrapdf/"
cp third_party/onnxruntime/lib/libonnxruntime.so.1.23.2 "$HOME/.local/lib/ultrapdf/"
cp third_party/onnxruntime/lib/libonnxruntime_providers_shared.so "$HOME/.local/lib/ultrapdf/"
ln -sf libonnxruntime.so.1.23.2 "$HOME/.local/lib/ultrapdf/libonnxruntime.so.1"
cp third_party/models/* "$HOME/.local/share/ultrapdf/models/"

install -Dm755 bin/ultrapdf "$HOME/.local/bin/ultrapdf"
install -Dm644 share/ultrapdf.desktop "$HOME/.local/share/applications/ultrapdf.desktop"
install -Dm644 share/ultrapdf.svg "$HOME/.local/share/icons/hicolor/scalable/apps/ultrapdf.svg"
```

之后可运行 `ultrapdf path/to/document.pdf`，或从应用启动器打开 **Ultra PDF Reader**。

## 快捷键

| 按键 | 操作 |
| --- | --- |
| Ctrl+O | 打开 PDF |
| Space、PageDown、↓、→ | 下一页 |
| Shift+Space、PageUp、↑、← | 上一页 |
| Home、End | 第一页、最后一页 |
| R、Shift+R | 顺时针、逆时针旋转 PDF 内容 |
| Ctrl+R | 窗口与界面逆时针旋转 90° |
| Ctrl+Shift+R | 窗口与界面顺时针旋转 90° |
| Ctrl+0 | 窗口方向复位 |
| Ctrl+Shift+M | 单页阅读 / 连续滚动 |
| Ctrl+T | 显示 / 隐藏页面预览 |
| Ctrl+F | 切换全屏 |
| Ctrl+. | 阅读设置菜单 |
| F | 循环切换自动、页宽、页高和整页适配 |
| +、− | 放大、缩小 |
| G | 设置或关闭手势翻页 |
| F1 | 快捷键帮助 |
| Ctrl+Q | 退出 |

## 手势翻页

按 **G** 打开手势设置引导。先让摄像头稳定看到手掌，再分别完成张手和握拳测试：

- 张开手掌保持约 **0.6 秒**，翻到下一页。
- 握拳保持约 **0.6 秒**，回到上一页。
- 改变姿态或移开手掌后，下一次手势重新待命。

识别器结合 MediaPipe 手部关键点和 PINTO 的预训练 ONNX 关键点分类器。模型输入会根据窗口方向校正，预览画面则跟随界面方向显示。

“PDF 旋转”只旋转文档内容；“窗口旋转”会同时旋转工具栏、文档、缩略图、设置和摄像头预览。

## 项目结构

```text
nsh-app/
  App.tsx                         应用入口、窗口与快捷键
  App.test.tsx                    无界面与 GTK 集成测试
  src/                            阅读器、工具栏、设置和手势组件
  ext/ultra-pdf-reader-native/
    src/lib.rs                    异步 Rust nshm 接口
    build.rs                      C++ FFI 构建配置
src/
  pdf_document.cpp                PDFium 文档封装
  gesture_*.cpp                   摄像头、手部跟踪与手势识别
  frame_rotation.cpp              摄像头图像旋转
  ffi.cpp                         Rust 调用的 C ABI
tests/                            原生测试与 PDF、图像测试数据
third_party/                      PDFium、ONNX Runtime、模型与许可证
share/                            桌面启动器与应用图标
```

## 许可证与隐私

Ultra PDF Reader 使用 [MIT 许可证](LICENSE)。第三方组件和模型保留各自许可证，来源见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

PDF 文件与摄像头图像均在本机处理，应用不会上传文档或摄像头画面。
