#include "gesture_controller.h"
#include "pdf_document.h"

#include <algorithm>
#include <chrono>
#include <cstring>
#include <memory>
#include <mutex>
#include <string>
#include <vector>

#include <SDL3/SDL_init.h>

namespace {

using ultrapdf::GestureController;
using ultrapdf::GestureEvent;
using ultrapdf::GestureUpdate;
using ultrapdf::PdfDocument;
using ultrapdf::VideoFrame;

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

std::mutex pdfMutex;
// The process-wide document is closed explicitly and never destroyed during static teardown.
PdfDocument *document = new PdfDocument();
std::vector<ultrapdf::PageSize> pageSizes;
std::string documentTitle;
thread_local std::string lastError;

std::mutex gestureMutex;
// The process-wide controller is closed explicitly and never joins a worker during static destruction.
GestureController *gestures = nullptr;
unsigned allowedGestures = ultrapdf::AllGestures;
std::shared_ptr<VideoFrame> preview;
std::string gestureStatus;
std::string gestureCamera;
std::string gestureCameras;

// The answer of the last call on this thread that returns JSON.
thread_local std::string json;

void appendText(std::string &target, const std::string &text) {
    constexpr char digits[] = "0123456789abcdef";
    target += '"';
    for (const char c : text) {
        if (c == '"' || c == '\\') {
            target += '\\';
            target += c;
        } else if (static_cast<unsigned char>(c) < 0x20) {
            target += "\\u00";
            target += digits[c >> 4];
            target += digits[c & 15];
        } else {
            target += c;
        }
    }
    target += '"';
}

void appendRects(std::string &target, const std::vector<ultrapdf::PageRect> &rects) {
    target += '[';
    for (const auto &rect : rects) {
        if (target.back() != '[')
            target += ',';
        target += "{\"x\":" + std::to_string(rect.x) + ",\"y\":" + std::to_string(rect.y) +
                  ",\"width\":" + std::to_string(rect.width) + ",\"height\":" + std::to_string(rect.height) + '}';
    }
    target += ']';
}

void setError(const std::string &error) {
    lastError = error;
}

} // namespace

extern "C" {

const char *ultra_pdf_error() {
    return lastError.c_str();
}

void ultra_pdf_close() {
    std::lock_guard lock(pdfMutex);
    document->close();
    pageSizes.clear();
    documentTitle.clear();
}

bool ultra_pdf_open(const char *path, const char *password) {
    std::lock_guard lock(pdfMutex);
    std::string error;
    if (!path || !document->open(path, error, password ? password : "")) {
        setError(error.empty() ? "无法打开 PDF" : error);
        return false;
    }
    pageSizes = document->pageSizes();
    documentTitle = document->title();
    return true;
}

// [{"title","page","depth"}], pages from 0 and -1 for a heading without one.
const char *ultra_pdf_outline() {
    std::lock_guard lock(pdfMutex);
    json = "[";
    for (const auto &item : document->outline()) {
        if (json.size() > 1)
            json += ',';
        json += "{\"title\":";
        appendText(json, item.title);
        json += ",\"page\":" + std::to_string(item.page) + ",\"depth\":" + std::to_string(item.depth) + '}';
    }
    json += ']';
    return json.c_str();
}

// Searches from `page` on for a short time, so that pages can be drawn in between.
// {"next": the page to go on with, "matches": [{"page","before","text","after","rects"}]}
const char *ultra_pdf_search(const char *query, int page) {
    std::lock_guard lock(pdfMutex);
    const auto end = std::chrono::steady_clock::now() + std::chrono::milliseconds(30);
    json = "{\"matches\":[";
    bool first = true;
    page = std::max(0, page);
    do {
        for (const auto &match : document->search(page, query ? query : "")) {
            json += first ? "{\"page\":" : ",{\"page\":";
            first = false;
            json += std::to_string(page) + ",\"before\":";
            appendText(json, match.before);
            json += ",\"text\":";
            appendText(json, match.text);
            json += ",\"after\":";
            appendText(json, match.after);
            json += ",\"rects\":";
            appendRects(json, match.rects);
            json += '}';
        }
        ++page;
    } while (page < document->pageCount() && std::chrono::steady_clock::now() < end);
    json += "],\"next\":" + std::to_string(page) + '}';
    return json.c_str();
}

// {"text","rects"} between two points of a page, or for the word at the first one.
const char *ultra_pdf_select(int page, float fromX, float fromY, float toX, float toY, bool word) {
    std::lock_guard lock(pdfMutex);
    const auto selection = document->select(page, {fromX, fromY}, {toX, toY}, word);
    json = "{\"text\":";
    appendText(json, selection.text);
    json += ",\"rects\":";
    appendRects(json, selection.rects);
    json += '}';
    return json.c_str();
}

// {"page","address"}, or null where there is no link.
const char *ultra_pdf_link(int page, float x, float y) {
    std::lock_guard lock(pdfMutex);
    const auto link = document->linkAt(page, {x, y});
    if (!link)
        return "null";
    json = "{\"page\":" + std::to_string(link->page) + ",\"address\":";
    appendText(json, link->address);
    json += '}';
    return json.c_str();
}

int ultra_pdf_page_count() {
    std::lock_guard lock(pdfMutex);
    return document->pageCount();
}

const char *ultra_pdf_title() {
    std::lock_guard lock(pdfMutex);
    return documentTitle.c_str();
}

bool ultra_pdf_page_size(int page, float *width, float *height) {
    std::lock_guard lock(pdfMutex);
    if (page < 0 || static_cast<std::size_t>(page) >= pageSizes.size())
        return false;
    *width = pageSizes[page].width;
    *height = pageSizes[page].height;
    return true;
}

bool ultra_pdf_render(int page, int viewportWidth, int viewportHeight, int rotation,
                      float pixelRatio, int colors, UltraImage *output) {
    std::lock_guard lock(pdfMutex);
    std::string error;
    auto image = document->render(page, viewportWidth, viewportHeight, rotation, 1.0f,
                                 pixelRatio, error);
    if (image.bgra.empty()) {
        setError(error);
        return false;
    }
    ultrapdf::applyPageColors(image, static_cast<ultrapdf::PageColors>(std::clamp(colors, 0, 2)));
    output->width = image.width;
    output->height = image.height;
    output->size = image.bgra.size();
    output->data = new std::uint8_t[output->size];
    std::copy(image.bgra.begin(), image.bgra.end(), output->data);
    return true;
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
