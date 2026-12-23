# Ultra PDF Reader · NSH

This directory contains the NSH/TSX application. `App.tsx` is the entry point, `src/` contains the native interface components, and `ext/ultra-pdf-reader-native` is the Rust nshm module that connects the interface to PDFium and the local gesture engine.

From the repository root:

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
nsh check nsh-app
nsh test nsh-app
ULTRAPDF_TEST_FILE="$PWD/tests/data/two-pages.pdf" nsh test nsh-app --target linux
nsh package nsh-app --target linux
```

See the root [English README](../README.md) or [中文说明](../README.zh-CN.md) for complete build, installation, usage, and license information.
