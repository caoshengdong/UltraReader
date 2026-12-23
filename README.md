# Ultra PDF Reader

[English](README.md) | [简体中文](README.zh-CN.md)

A native PDF reader designed for sideways laptops, comfortable one-page reading, and touch-free navigation. The interface uses **Native Shell (NSH), TSX, and Omarchy native components**. A Rust nshm module calls PDFium and the local gesture engine through C++ FFI.

## Features

- **PDFium rendering**, using the same PDF engine family as Chrome.
- **Single-page and continuous scrolling modes**, with virtualized pages and clickable thumbnails.
- **Automatic, full-page, page-width, and page-height fitting**, plus zoom and centered full-page layout.
- **Independent PDF and window rotation**, including a fully rotated toolbar, thumbnail panel, and camera preview.
- **Responsive reading layouts**: thumbnails move below the document in rotated or narrow windows and can be hidden for a larger reading area.
- **On-device hand gestures**: double-pinch to turn a page, pull a page between two fingers, scroll, zoom, and point at the page with a fingertip.
- **Keyboard shortcuts** for navigation, zoom, fitting, rotation, full-screen mode, and settings.
- **Local camera processing**: camera frames stay in memory on your device and are not saved or uploaded by the application.

The application does not use Qt, Electron, or a WebView.

## Platform and requirements

The packaged application currently targets **Linux**. The repository includes prebuilt x86-64 Linux PDFium and ONNX Runtime libraries, hand models, and their license notices.

Building requires:

- [Native Shell (NSH)](https://github.com/longbridge/nsh)
- Rust and Cargo
- A C++20 compiler
- CMake 3.25 or newer for the native core tests
- GTK4 and SDL3
- A camera, only if you want gesture navigation

## Build and test

From the repository root:

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

nsh check nsh-app
nsh test nsh-app
ULTRAPDF_TEST_FILE="$PWD/tests/data/two-pages.pdf" nsh test nsh-app --target linux
nsh package nsh-app --target linux
```

The test suite covers real PDF rendering, page navigation, arrow-key navigation, fitting and centering, rotation, viewport limits, thumbnail scrolling, and the gesture guide and controls (with a simulated camera). The GTK suite opens a real test PDF because native file pickers are not replaced by the headless picker mock.

You can also run the native core tests:

```bash
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build -j
ctest --test-dir build --output-on-failure
```

## Run the packaged application

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
'.nsh/out/Ultra PDF Reader/UltraPDFReader' path/to/document.pdf
```

## Install for the current user

After packaging:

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

Then run `ultrapdf path/to/document.pdf`, or open **Ultra PDF Reader** from the application launcher.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| Ctrl+O | Open a PDF |
| Space, PageDown, Down Arrow, Right Arrow | Next page |
| Shift+Space, PageUp, Up Arrow, Left Arrow | Previous page |
| Home, End | First or last page |
| R, Shift+R | Rotate PDF content clockwise or counterclockwise |
| Ctrl+R | Rotate the window and interface counterclockwise by 90° |
| Ctrl+Shift+R | Rotate the window and interface clockwise by 90° |
| Ctrl+0 | Reset window rotation |
| Ctrl+Shift+M | Toggle single-page and continuous scrolling |
| Ctrl+T | Show or hide page thumbnails |
| Ctrl+F | Toggle full-screen mode |
| Ctrl+. | Show or hide reading settings |
| F | Cycle automatic, page-width, page-height, and full-page fitting |
| +, − | Zoom in or out |
| G | Turn gestures on or off (the first time, open the guide) |
| Esc | Close reading settings or the gesture guide |
| F1 | Show keyboard help |
| Ctrl+Q | Quit |

## Gesture navigation

Press **G**. The first time, a guide shows the camera image with your hand drawn over it. Once the camera sees your hand you can practice each gesture without moving the document, switch off the ones you do not want, and turn gestures on. After that, **G** turns them on and off directly.

| Gesture | Action |
| --- | --- |
| Pinch thumb and index finger twice | Next page |
| Pinch thumb and middle finger twice | Previous page |
| Pinch and pull left or right, then let go | Turn the page; pull back before letting go to cancel |
| Pinch and pull up or down | Scroll |
| Hold an open palm for about 0.6 seconds | Next page |
| Hold a closed fist for about 0.6 seconds | Previous page |
| Raise the index finger | Move a laser pointer over the page |
| Raise index and middle finger, move up or down | Zoom in or out |

A held palm or fist turns one page. Change the pose or take the hand away before the next one. A small view in the corner shows the tracked hand and what it is about to do; it never shows the camera image.

The recognizer finds the palm once, then follows the hand from frame to frame and turns each crop upright, so it works at any hand angle. Poses come from MediaPipe hand landmarks. PINTO's pretrained keypoint classifier can veto an open palm or a fist. Camera input and preview are both corrected for window rotation.

**PDF rotation** rotates only document content. **Window rotation** rotates the toolbar, document, thumbnails, settings, and camera preview together.

## Project layout

```text
nsh-app/
  App.tsx                         Application entry, window, and keyboard shortcuts
  App.test.tsx                    Headless and GTK integration tests
  src/                            Reader, toolbar, settings, and gesture setup components
  ext/ultra-pdf-reader-native/
    src/lib.rs                    Async Rust nshm interface
    build.rs                      C++ FFI build configuration
src/
  pdf_document.cpp                PDFium document wrapper
  hand_pose.cpp                   Hand poses from landmarks
  gesture_*.cpp                   Camera, hand tracking, and gesture recognition
  frame_rotation.cpp              Camera-frame rotation
  ffi.cpp                         C ABI used by the Rust module
tests/                            Native tests and PDF/image fixtures
third_party/                      PDFium, ONNX Runtime, models, and license notices
share/                            Desktop launcher and application icon
```

## License and privacy

Ultra PDF Reader is available under the [MIT License](LICENSE). Third-party components and models retain their own licenses; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

PDF files and camera frames are processed locally. The application does not upload documents or camera images.
