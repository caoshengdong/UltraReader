#include "gesture_controller.h"

#include "gesture_engine.h"
#include "frame_rotation.h"

#include <algorithm>
#include <chrono>
#include <utility>

#include <SDL3/SDL_camera.h>
#include <SDL3/SDL_error.h>
#include <SDL3/SDL_surface.h>
#include <SDL3/SDL_timer.h>

namespace ultrapdf {
namespace {

constexpr int previewWidth = 360;

// The camera image as a mirror shows it.
VideoFrame mirroredFrame(const SDL_Surface &surface) {
    VideoFrame frame;
    frame.width = surface.w;
    frame.height = surface.h;
    frame.rgb.resize(static_cast<std::size_t>(frame.width) * frame.height * 3);
    const auto *source = static_cast<const std::uint8_t *>(surface.pixels);
    for (int y = 0; y < frame.height; ++y) {
        const auto *row = source + static_cast<std::size_t>(y) * surface.pitch;
        auto *target = frame.rgb.data() + static_cast<std::size_t>(y + 1) * frame.width * 3;
        for (int x = 0; x < frame.width; ++x) {
            target -= 3;
            std::copy_n(row + x * 3, 3, target);
        }
    }
    return frame;
}

VideoFrame previewFrame(const VideoFrame &frame) {
    const int step = std::max(1, std::max(frame.width, frame.height) / previewWidth);
    if (step == 1)
        return frame;
    VideoFrame preview;
    preview.width = frame.width / step;
    preview.height = frame.height / step;
    preview.rgb.resize(static_cast<std::size_t>(preview.width) * preview.height * 3);
    for (int y = 0; y < preview.height; ++y) {
        for (int x = 0; x < preview.width; ++x) {
            std::copy_n(frame.rgb.data() + (static_cast<std::size_t>(y) * step * frame.width + x * step) * 3, 3,
                        preview.rgb.data() + (static_cast<std::size_t>(y) * preview.width + x) * 3);
        }
    }
    return preview;
}

bool isDark(const VideoFrame &frame) {
    double brightness = 0.0;
    std::size_t samples = 0;
    for (std::size_t pixel = 0; pixel + 2 < frame.rgb.size(); pixel += 3 * 32) {
        brightness += 0.2126 * frame.rgb[pixel] + 0.7152 * frame.rgb[pixel + 1] + 0.0722 * frame.rgb[pixel + 2];
        ++samples;
    }
    return samples > 0 && brightness / samples < 8.0;
}

} // namespace

GestureController::GestureController() {
    state_.status = "手势翻页已关闭";
}

GestureController::~GestureController() {
    stop();
}

void GestureController::start(const std::filesystem::path &palmModel,
                              const std::filesystem::path &landmarkModel) {
    std::lock_guard lifecycleLock(lifecycleMutex_);
    stopLocked();
    {
        std::lock_guard lock(mutex_);
        state_ = {};
        state_.status = "正在启动摄像头和手部模型…";
        event_.reset();
    }
    running_ = true;
    thread_ = std::jthread([this, palmModel, landmarkModel](std::stop_token token) {
        run(token, palmModel, landmarkModel);
    });
}

void GestureController::stop() {
    std::lock_guard lifecycleLock(lifecycleMutex_);
    stopLocked();
}

void GestureController::stopLocked() {
    if (thread_.joinable()) {
        thread_.request_stop();
        thread_.join();
    }
    running_ = false;
    std::lock_guard lock(mutex_);
    state_ = {};
    state_.status = "手势翻页已关闭";
    event_.reset();
}

bool GestureController::running() const {
    return running_;
}

void GestureController::setSensitivity(float sensitivity) {
    sensitivity_ = sensitivity;
}

void GestureController::setPreviewEnabled(bool enabled) {
    previewEnabled_ = enabled;
    if (!enabled) {
        std::lock_guard lock(mutex_);
        state_.preview.reset();
    }
}

void GestureController::setFrameRotation(int degrees) {
    frameRotation_ = ((degrees % 360) + 360) % 360;
    resetRequested_ = true;
}

void GestureController::resetTracking() {
    resetRequested_ = true;
}

GestureUpdate GestureController::takeUpdate() {
    std::lock_guard lock(mutex_);
    GestureUpdate update = state_;
    update.event = std::exchange(event_, std::nullopt);
    update.source = source_;
    state_.output.scrollDelta = 0.0f;
    state_.output.zoomDelta = 0.0f;
    // A preview is large. Hand each one out once.
    state_.preview.reset();
    return update;
}

void GestureController::setStatus(const std::string &status) {
    std::lock_guard lock(mutex_);
    state_.status = status;
}

void GestureController::run(std::stop_token stopToken, std::filesystem::path palmModel,
                            std::filesystem::path landmarkModel) {
    GestureEngine engine(palmModel, landmarkModel, palmModel.parent_path() / "keypoint_classifier.onnx");
    if (!engine.available()) {
        setStatus("手部模型加载失败：" + engine.error());
        running_ = false;
        return;
    }

    int count = 0;
    SDL_CameraID *cameras = SDL_GetCameras(&count);
    if (!cameras || count == 0) {
        setStatus("没有检测到摄像头");
        SDL_free(cameras);
        running_ = false;
        return;
    }
    const SDL_CameraID cameraId = cameras[0];
    SDL_free(cameras);

    SDL_CameraSpec spec{};
    spec.format = SDL_PIXELFORMAT_RGB24;
    spec.width = 640;
    spec.height = 480;
    spec.framerate_numerator = 30;
    spec.framerate_denominator = 1;
    SDL_Camera *camera = SDL_OpenCamera(cameraId, &spec);
    if (!camera)
        camera = SDL_OpenCamera(cameraId, nullptr);
    if (!camera) {
        setStatus(std::string("摄像头启动失败：") + SDL_GetError());
        running_ = false;
        return;
    }

    setStatus("摄像头已启动，请把手放到摄像头前");
    GestureTracker tracker;
    auto lastInference = std::chrono::steady_clock::now() - std::chrono::seconds(1);
    auto lastPreview = lastInference;
    while (!stopToken.stop_requested()) {
        if (SDL_GetCameraPermissionState(camera) == SDL_CAMERA_PERMISSION_STATE_DENIED) {
            setStatus("摄像头权限被拒绝，请在系统设置中允许访问");
            break;
        }

        Uint64 timestampNs = 0;
        SDL_Surface *surface = SDL_AcquireCameraFrame(camera, &timestampNs);
        if (!surface) {
            SDL_Delay(12);
            continue;
        }
        SDL_Surface *rgbSurface = SDL_ConvertSurface(surface, SDL_PIXELFORMAT_RGB24);
        SDL_ReleaseCameraFrame(camera, surface);
        if (!rgbSurface) {
            SDL_Delay(12);
            continue;
        }

        const auto now = std::chrono::steady_clock::now();
        // A camera frame every 33 ms: taps are short. The tolerance keeps a 30 fps camera at 30 fps.
        if (now - lastInference >= std::chrono::milliseconds(28)) {
            lastInference = now;
            const double seconds = std::chrono::duration<double>(now.time_since_epoch()).count();
            if (resetRequested_.exchange(false)) {
                tracker.reset();
                engine.resetTracking();
            }
            tracker.setSensitivity(sensitivity_.load());

            // Everything below uses the frame as the reader sees the interface. The interface is
            // turned clockwise on a laptop turned counterclockwise. In the mirrored camera image the
            // world is then turned clockwise by the same angle.
            VideoFrame frame = mirroredFrame(*rgbSurface);
            if (const int rotation = frameRotation_; rotation != 0)
                frame = rotateFrame(frame, 360 - rotation);
            const bool cameraDark = isDark(frame);
            const auto observation = engine.process(frame, seconds);
            const GestureOutput output = tracker.update(observation, seconds);
            std::shared_ptr<VideoFrame> preview;
            if (previewEnabled_ && now - lastPreview >= std::chrono::milliseconds(80)) {
                lastPreview = now;
                preview = std::make_shared<VideoFrame>(previewFrame(frame));
            }
            {
                std::lock_guard lock(mutex_);
                const float scrollDelta = state_.output.scrollDelta + output.scrollDelta;
                const float zoomDelta = state_.output.zoomDelta + output.zoomDelta;
                state_.output = output;
                state_.output.scrollDelta = scrollDelta;
                state_.output.zoomDelta = zoomDelta;
                state_.handVisible = tracker.handVisible();
                state_.aspect = static_cast<float>(frame.width) / frame.height;
                if (observation) {
                    state_.handX = observation->x;
                    state_.handY = observation->y;
                    state_.landmarks = observation->landmarks;
                }
                if (preview)
                    state_.preview = std::move(preview);
                state_.cooldownRemaining = tracker.cooldownRemaining(seconds);
                if (!engine.error().empty())
                    state_.status = "手势识别失败：" + engine.error();
                else if (cameraDark)
                    state_.status = "画面过暗：请检查摄像头遮罩，或增加环境光";
                else if (tracker.handVisible())
                    state_.status = "已识别到手";
                else
                    state_.status = "正在寻找手，请把手放到摄像头前";
                if (output.event != GestureEvent::None) {
                    event_ = output.event;
                    source_ = output.source;
                }
            }
            if (!engine.error().empty()) {
                SDL_DestroySurface(rgbSurface);
                break;
            }
        }
        SDL_DestroySurface(rgbSurface);
    }

    SDL_CloseCamera(camera);
    running_ = false;
}

} // namespace ultrapdf
