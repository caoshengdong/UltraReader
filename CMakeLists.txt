cmake_minimum_required(VERSION 3.25)
project(ultrapdf VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release)
endif()

find_package(SDL3 REQUIRED CONFIG)
find_package(Threads REQUIRED)

add_library(pdfium SHARED IMPORTED GLOBAL)
set_target_properties(pdfium PROPERTIES
  IMPORTED_LOCATION "${CMAKE_SOURCE_DIR}/third_party/pdfium/lib/libpdfium.so"
  INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_SOURCE_DIR}/third_party/pdfium/include")

add_library(onnxruntime SHARED IMPORTED GLOBAL)
set_target_properties(onnxruntime PROPERTIES
  IMPORTED_LOCATION "${CMAKE_SOURCE_DIR}/third_party/onnxruntime/lib/libonnxruntime.so"
  INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_SOURCE_DIR}/third_party/onnxruntime/include")

add_library(ultrapdf_core STATIC
  src/pdf_document.cpp
  src/unicode.cpp
  src/render_worker.cpp
  src/page_layout.cpp
  src/hand_pose.cpp
  src/gesture_tracker.cpp
  src/gesture_setup.cpp
  src/gesture_engine.cpp
  src/gesture_camera.cpp
  src/gesture_controller.cpp
  src/frame_rotation.cpp)
target_include_directories(ultrapdf_core PUBLIC src)
target_link_libraries(ultrapdf_core PUBLIC SDL3::SDL3 Threads::Threads pdfium onnxruntime)
target_compile_options(ultrapdf_core PUBLIC -Wall -Wextra -Wpedantic)

set(IMGUI_DIR "${CMAKE_SOURCE_DIR}/third_party/imgui")
add_library(imgui STATIC
  ${IMGUI_DIR}/imgui.cpp
  ${IMGUI_DIR}/imgui_demo.cpp
  ${IMGUI_DIR}/imgui_draw.cpp
  ${IMGUI_DIR}/imgui_tables.cpp
  ${IMGUI_DIR}/imgui_widgets.cpp
  ${IMGUI_DIR}/backends/imgui_impl_sdl3.cpp
  ${IMGUI_DIR}/backends/imgui_impl_sdlrenderer3.cpp)
target_include_directories(imgui PUBLIC ${IMGUI_DIR} ${IMGUI_DIR}/backends)
target_link_libraries(imgui PUBLIC SDL3::SDL3)

add_executable(ultrapdf src/main.cpp src/app.cpp)
target_link_libraries(ultrapdf PRIVATE ultrapdf_core imgui)
set_target_properties(ultrapdf PROPERTIES
  BUILD_RPATH "$ORIGIN/lib"
  INSTALL_RPATH "$ORIGIN/../lib/ultrapdf")

file(MAKE_DIRECTORY "${CMAKE_BINARY_DIR}/lib" "${CMAKE_BINARY_DIR}/models")
file(COPY "${CMAKE_SOURCE_DIR}/third_party/pdfium/lib/libpdfium.so"
     "${CMAKE_SOURCE_DIR}/third_party/onnxruntime/lib/libonnxruntime.so.1.23.2"
     "${CMAKE_SOURCE_DIR}/third_party/onnxruntime/lib/libonnxruntime_providers_shared.so"
     DESTINATION "${CMAKE_BINARY_DIR}/lib")
file(CREATE_LINK "libonnxruntime.so.1.23.2" "${CMAKE_BINARY_DIR}/lib/libonnxruntime.so.1" SYMBOLIC)
file(COPY "${CMAKE_SOURCE_DIR}/third_party/models/" DESTINATION "${CMAKE_BINARY_DIR}/models")

include(CTest)
if(BUILD_TESTING)
  add_executable(ultrapdf_tests tests/ultrapdf_tests.cpp)
  target_link_libraries(ultrapdf_tests PRIVATE ultrapdf_core)
  add_test(NAME ultrapdf_tests COMMAND ultrapdf_tests "${CMAKE_SOURCE_DIR}" "${CMAKE_BINARY_DIR}")
endif()

include(GNUInstallDirs)
install(TARGETS ultrapdf RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
install(FILES third_party/pdfium/lib/libpdfium.so
        third_party/onnxruntime/lib/libonnxruntime_providers_shared.so
        DESTINATION ${CMAKE_INSTALL_LIBDIR}/ultrapdf)
install(FILES third_party/onnxruntime/lib/libonnxruntime.so.1.23.2
        DESTINATION ${CMAKE_INSTALL_LIBDIR}/ultrapdf RENAME libonnxruntime.so.1)
install(FILES third_party/models/palm_detection.onnx third_party/models/hand_landmark.onnx
        third_party/models/keypoint_classifier.onnx
        DESTINATION ${CMAKE_INSTALL_DATADIR}/ultrapdf/models)
install(FILES share/ultrapdf.desktop DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
install(FILES share/ultrapdf.svg DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps)
install(FILES LICENSE THIRD_PARTY_NOTICES.md DESTINATION ${CMAKE_INSTALL_DATADIR}/licenses/ultrapdf)
install(DIRECTORY third_party/pdfium/licenses/ DESTINATION ${CMAKE_INSTALL_DATADIR}/licenses/ultrapdf/pdfium)
install(FILES third_party/onnxruntime/LICENSE third_party/onnxruntime/ThirdPartyNotices.txt
        DESTINATION ${CMAKE_INSTALL_DATADIR}/licenses/ultrapdf/onnxruntime)
install(FILES third_party/imgui/LICENSE.txt DESTINATION ${CMAKE_INSTALL_DATADIR}/licenses/ultrapdf/imgui)
