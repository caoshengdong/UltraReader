#include "gesture_controller.h"
#include "screen_turn.h"

#include <algorithm>
#include <chrono>
#include <cstring>
#include <memory>
#include <mutex>
#include <string>
#include <vector>

#include <SDL3/SDL_init.h>

namespace {

using ultrareader::GestureController;
using ultrareader::GestureEvent;
using ultrareader::GestureUpdate;
using ultrareader::VideoFrame;

// Mirrored by RawImage in the Rust module: keep both in the same order.
struct UltraImage {
    std::uint8_t *data = nullptr;
    int width = 0;
    int height = 0;
    std::size_t size = 0;
};

// Mirrored by RawGesture in the Rust module: keep both in the same order.
struct UltraGesture {
    int event = 0;
    int source = 0;
    int mode = 0;
    int holdDirection = 0;
    float handX = 0.5f;
    float handY = 0.5f;
    float holdProgress = 0.0f;
    float turnProgress = 0.0f;
    float scrollDelta = 0.0f;
    float zoomDelta = 0.0f;
    float pointerX = 0.5f;
    float pointerY = 0.5f;
    float aspect = 4.0f / 3.0f;
    float landmarks[42] = {};
    bool handVisible = false;
    bool awaitingSecondPinch = false;
    bool hasPreview = false;
};

std::mutex gestureMutex;
// The process-wide controller is closed explicitly and never joins a worker during static destruction.
GestureController *gestures = nullptr;
unsigned allowedGestures = ultrareader::AllGestures;
std::shared_ptr<VideoFrame> preview;
std::string gestureStatus;
std::string gestureCamera;
std::string gestureCameras;
std::string gestureRecording;
std::string recordingDirectory;

} // namespace

extern "C" {

// The sizes of the structs the Rust module mirrors, so that a test there notices a change here.
std::size_t ultra_image_size() {
    return sizeof(UltraImage);
}

std::size_t ultra_gesture_size() {
    return sizeof(UltraGesture);
}

void ultra_image_free(UltraImage *image) {
    if (!image)
        return;
    delete[] image->data;
    image->data = nullptr;
    image->size = 0;
}

bool ultra_gesture_start(const char *palmModel, const char *landmarkModel,
                         float sensitivity, bool showPreview, const char *camera) {
    std::lock_guard lock(gestureMutex);
    if (!palmModel || !landmarkModel)
        return false;
    if (!gestures)
        gestures = new GestureController();
    gestures->setSensitivity(sensitivity);
    gestures->setAllowed(allowedGestures);
    gestures->setPreviewEnabled(showPreview);
    gestures->setCamera(camera ? camera : "");
    gestures->setRecording(recordingDirectory);
    gestures->start(palmModel, landmarkModel);
    preview.reset();
    gestureStatus = "正在启动摄像头和手部模型…";
    return true;
}

void ultra_gesture_stop() {
    std::lock_guard lock(gestureMutex);
    if (gestures)
        gestures->stop();
    preview.reset();
    gestureStatus = "手势翻页已关闭";
}

bool ultra_gesture_poll(UltraGesture *output) {
    std::lock_guard lock(gestureMutex);
    if (!gestures || !output)
        return false;
    GestureUpdate update = gestures->takeUpdate();
    gestureStatus = update.status;
    gestureCamera = update.camera;
    gestureRecording = update.recording ? "on" : update.recordingError;
    gestureCameras.clear();
    for (const auto &name : update.cameras)
        gestureCameras += name + "\n";
    output->event = update.event == GestureEvent::NextPage ? 1
                    : update.event == GestureEvent::PreviousPage ? -1 : 0;
    output->source = static_cast<int>(update.source);
    output->mode = static_cast<int>(update.output.mode);
    output->holdDirection = update.output.holdDirection;
    output->handX = update.handX;
    output->handY = update.handY;
    output->holdProgress = update.output.holdProgress;
    output->turnProgress = update.output.turnProgress;
    output->scrollDelta = update.output.scrollDelta;
    output->zoomDelta = update.output.zoomDelta;
    output->pointerX = update.output.pointerX;
    output->pointerY = update.output.pointerY;
    output->aspect = update.aspect;
    for (std::size_t i = 0; i < update.landmarks.size(); ++i) {
        output->landmarks[i * 2] = update.landmarks[i].x;
        output->landmarks[i * 2 + 1] = update.landmarks[i].y;
    }
    output->handVisible = update.handVisible;
    output->awaitingSecondPinch = update.output.awaitingSecondPinch;
    preview = std::move(update.preview);
    output->hasPreview = preview != nullptr;
    return true;
}

const char *ultra_gesture_status() {
    std::lock_guard lock(gestureMutex);
    thread_local std::string status;
    status = gestureStatus;
    return status.c_str();
}

// The camera in use, or an empty text.
const char *ultra_gesture_camera() {
    std::lock_guard lock(gestureMutex);
    thread_local std::string camera;
    camera = gestureCamera;
    return camera.c_str();
}

// The connected cameras, one per line.
const char *ultra_gesture_cameras() {
    std::lock_guard lock(gestureMutex);
    thread_local std::string cameras;
    cameras = gestureCameras;
    return cameras.c_str();
}

// A combination of GestureKind. It may be set before the first start.
// "on", empty, or why nothing is recorded.
const char *ultra_gesture_recording() {
    std::lock_guard lock(gestureMutex);
    thread_local std::string recording;
    recording = gestureRecording;
    return recording.c_str();
}

void ultra_gesture_record(const char *directory) {
    std::lock_guard lock(gestureMutex);
    recordingDirectory = directory ? directory : "";
    if (gestures)
        gestures->setRecording(recordingDirectory);
}

void ultra_gesture_label(const char *label) {
    std::lock_guard lock(gestureMutex);
    if (gestures)
        gestures->setLabel(label ? label : "");
}

void ultra_gesture_allow(unsigned kinds) {
    std::lock_guard lock(gestureMutex);
    allowedGestures = kinds;
    if (gestures)
        gestures->setAllowed(kinds);
}

void ultra_gesture_select_camera(const char *name) {
    std::lock_guard lock(gestureMutex);
    if (gestures)
        gestures->setCamera(name ? name : "");
}

bool ultra_gesture_preview(UltraImage *output) {
    std::lock_guard lock(gestureMutex);
    if (!preview || preview->rgb.empty())
        return false;
    output->width = preview->width;
    output->height = preview->height;
    output->size = preview->rgb.size();
    output->data = new std::uint8_t[output->size];
    std::copy(preview->rgb.begin(), preview->rgb.end(), output->data);
    return true;
}

void ultra_gesture_sensitivity(float sensitivity) {
    std::lock_guard lock(gestureMutex);
    if (gestures)
        gestures->setSensitivity(sensitivity);
}

int ultra_screen_turn(double x, double y) {
    return ultrareader::systemScreenTurn(x, y);
}

void ultra_gesture_rotation(int degrees) {
    std::lock_guard lock(gestureMutex);
    if (gestures)
        gestures->setFrameRotation(degrees);
}

void ultra_gesture_reset() {
    std::lock_guard lock(gestureMutex);
    if (gestures)
        gestures->resetTracking();
}

}
