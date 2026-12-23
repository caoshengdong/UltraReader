# Third-party notices

Ultra PDF Reader uses these projects and models:

- Starter files from the Omarchy app templates (Omacut, Monologue, and other Omarchy apps), Copyright (c) David Heinemeier Hansson, MIT license.
- [Native Shell (NSH)](https://github.com/longbridge/nsh), Apache-2.0 license, native TSX/Rust UI framework.
- [nsh-omarchy](https://github.com/huacnlee/nsh-omarchy), Omarchy native components and live system theme.
- [SDL3](https://github.com/libsdl-org/SDL), zlib license, supplied by the host system.
- [Dear ImGui](https://github.com/ocornut/imgui), v1.92.5, MIT license. See `third_party/imgui/LICENSE.txt`.
- [PDFium](https://pdfium.googlesource.com/pdfium/), distributed through [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries). See `third_party/pdfium/LICENSE` and `third_party/pdfium/licenses/`.
- [ONNX Runtime](https://github.com/microsoft/onnxruntime), v1.23.2, MIT license. See `third_party/onnxruntime/LICENSE` and `ThirdPartyNotices.txt`.
- MediaPipe palm detection and 21-point hand landmark ONNX models, obtained from [RealtimeONNXHandtracking](https://github.com/betodamian/RealtimeONNXHandtracking), which credits [PINTO_model_zoo](https://github.com/PINTO0309/PINTO_model_zoo/tree/main/098_palm_detection/onnx) and [hand-gesture-recognition-using-onnx](https://github.com/PINTO0309/hand-gesture-recognition-using-onnx).
- `keypoint_classifier.onnx` and its labels from [PINTO0309/hand-gesture-recognition-using-onnx](https://github.com/PINTO0309/hand-gesture-recognition-using-onnx), Apache-2.0 license, used to classify open palm, closed fist and pointing gestures. See `third_party/models/LICENSE`.
- `tests/data/hand.rgb` is a resized RGB conversion of the demonstration image in RealtimeONNXHandtracking, used only as a model test fixture.
