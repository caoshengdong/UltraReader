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
    update.event = std::move(event_);
    event_.reset();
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

    setStatus("摄像头已启动，正在等待手掌");
    GestureTracker tracker;
    auto lastInference = std::chrono::steady_clock::now() - std::chrono::seconds(1);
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
        if (now - lastInference >= std::chrono::milliseconds(66)) {
            lastInference = now;
            VideoFrame frame;
            frame.width = rgbSurface->w;
            frame.height = rgbSurface->h;
            frame.rgb.resize(static_cast<std::size_t>(frame.width) * frame.height * 3);
            const auto *source = static_cast<const std::uint8_t *>(rgbSurface->pixels);
            for (int y = 0; y < frame.height; ++y) {
                for (int x = 0; x < frame.width; ++x) {
                    const auto *pixel = source + static_cast<std::size_t>(y) * rgbSurface->pitch + x * 3;
                    auto target = frame.rgb.begin() + (static_cast<std::size_t>(y) * frame.width + (frame.width - x - 1)) * 3;
                    std::copy_n(pixel, 3, target);
                }
            }

            const double seconds = std::chrono::duration<double>(now.time_since_epoch()).count();
            double brightness = 0.0;
            std::size_t samples = 0;
            for (std::size_t pixel = 0; pixel + 2 < frame.rgb.size(); pixel += 3 * 32) {
                brightness += 0.2126 * frame.rgb[pixel] + 0.7152 * frame.rgb[pixel + 1] + 0.0722 * frame.rgb[pixel + 2];
                ++samples;
            }
            const bool cameraDark = samples > 0 && brightness / samples < 8.0;
            if (resetRequested_.exchange(false))
                tracker.reset();
            tracker.setSensitivity(sensitivity_.load());
            auto observation = engine.process(frame, seconds);
            if (frameRotation_ != 0) {
                VideoFrame inferenceFrame = rotateFrame(frame, 360 - frameRotation_);
                auto rotatedObservation = engine.process(inferenceFrame, seconds);
                if (rotatedObservation) {
                    const auto [rawX, rawY] = rotatePoint(rotatedObservation->x, rotatedObservation->y, frameRotation_.load());
                    rotatedObservation->x = rawX;
                    rotatedObservation->y = rawY;
                    const bool originalHasPose = observation && (observation->openPalm || observation->closedFist);
                    const bool rotatedHasPose = rotatedObservation->openPalm || rotatedObservation->closedFist;
                    if (rotatedHasPose && (!originalHasPose || rotatedObservation->confidence > observation->confidence))
                        observation = rotatedObservation;
                }
            }
            const GestureEvent gesture = tracker.update(observation);
            {
                std::lock_guard lock(mutex_);
                state_.handVisible = tracker.handVisible();
                if (observation) {
                    state_.handX = observation->x;
                    state_.handY = observation->y;
                }
                if (previewEnabled_)
                    state_.preview = std::make_shared<VideoFrame>(rotateFrame(frame, frameRotation_));
                state_.cooldownRemaining = tracker.cooldownRemaining(seconds);
                if (!engine.error().empty()) {
                    state_.status = "手势识别失败：" + engine.error();
                } else if (cameraDark) {
                    state_.status = "摄像头画面过暗：请检查物理遮罩并增加环境光";
                } else if (state_.cooldownRemaining > 0) {
                    state_.status = "翻页成功，稍候再挥动";
                } else if (tracker.handVisible()) {
                    state_.status = "张手翻下一页，握拳翻上一页；改变手势后重新待命";
                } else if (observation) {
                    state_.status = "检测到手部，请张开手掌";
                } else {
                    state_.status = "请张开手掌，在摄像头前挥动";
                }
                if (gesture != GestureEvent::None)
                    event_ = gesture;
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
