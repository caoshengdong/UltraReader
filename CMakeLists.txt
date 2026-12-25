cmake_minimum_required(VERSION 3.25)
# The native core of UltraReader, built here for its tests and tools. The application
# itself is built by NSH from nsh-app, which compiles the same sources (see its build.rs).
project(ultrareader VERSION 1.0.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release)
endif()

find_package(SDL3 REQUIRED CONFIG)
find_package(Threads REQUIRED)

add_library(onnxruntime SHARED IMPORTED GLOBAL)
set_target_properties(onnxruntime PROPERTIES
  IMPORTED_LOCATION "${CMAKE_SOURCE_DIR}/third_party/onnxruntime/lib/libonnxruntime.so"
  INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_SOURCE_DIR}/third_party/onnxruntime/include")

add_library(ultrareader_core STATIC
  src/hand_pose.cpp
  src/gesture_tracker.cpp
  src/gesture_engine.cpp
  src/gesture_camera.cpp
  src/gesture_controller.cpp
  src/gesture_recorder.cpp
  src/frame_rotation.cpp
  src/screen_turn.cpp)
target_include_directories(ultrareader_core PUBLIC src)
target_link_libraries(ultrareader_core PUBLIC SDL3::SDL3 Threads::Threads onnxruntime)
if(APPLE)
  target_link_libraries(ultrareader_core PUBLIC "-framework CoreGraphics")
endif()
target_compile_options(ultrareader_core PUBLIC -Wall -Wextra -Wpedantic)

# Plays recorded gestures to the current recognizer: gesture_replay MODELS VIDEO...
add_executable(gesture_replay EXCLUDE_FROM_ALL tools/gesture_replay.cpp)
target_link_libraries(gesture_replay PRIVATE ultrareader_core)

include(CTest)
if(BUILD_TESTING)
  add_executable(ultrareader_tests tests/ultrareader_tests.cpp)
  target_link_libraries(ultrareader_tests PRIVATE ultrareader_core)
  add_test(NAME ultrareader_tests COMMAND ultrareader_tests "${CMAKE_SOURCE_DIR}" "${CMAKE_BINARY_DIR}")
endif()
