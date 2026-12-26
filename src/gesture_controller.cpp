#include "gesture_controller.h"

#include "gesture_camera.h"
#include "gesture_engine.h"
#include "gesture_recorder.h"
#include "frame_rotation.h"

#include <algorithm>
#include <chrono>
#include <utility>

#include <SDL3/SDL_camera.h>
#include <SDL3/SDL_error.h>
#include <SDL3/SDL_hints.h>
#include <SDL3/SDL_init.h>
#include <SDL3/SDL_surface.h>
#include <SDL3/SDL_timer.h>

namespace ultrareader {
namespace {

constexpr int previewWidth = 360;
constexpr auto retryDelay = std::chrono::seconds(2);
// An unplugged camera sends no images, and SDL does not report it on every system.
constexpr auto cameraTimeout = std::chrono::seconds(4);

// SDL lists the cameras when its camera part starts, and on macOS never again.
class CameraSystem {
public:
    CameraSystem() {
        // SDL would otherwise swallow SIGTERM and SIGINT, and the reader could not be ended.
        SDL_SetHint(SDL_HINT_NO_SIGNAL_HANDLERS, "1");
        started_ = SDL_InitSubSystem(SDL_INIT_CAMERA);
    }
    ~CameraSystem() {
        if (started_)
            SDL_QuitSubSystem(SDL_INIT_CAMERA);
    }
    CameraSystem(const CameraSystem &) = delete;
    CameraSystem &operator=(const CameraSystem &) = delete;

private:
    bool started_ = false;
};

std::vector<SDL_CameraID> connectedCameras() {
    int count = 0;
    SDL_CameraID *cameras = SDL_GetCameras(&count);
    std::vector<SDL_CameraID> result;
    if (cameras)
        result.assign(cameras, cameras + count);
    SDL_free(cameras);
    return result;
}

SDL_Camera *openCamera(SDL_CameraID cameraId) {
    int count = 0;
    SDL_CameraSpec **specs = SDL_GetCameraSupportedFormats(cameraId, &count);
    std::vector<CameraFormat> formats;
    for (int i = 0; specs && i < count; ++i) {
        const double denominator = std::max(1, specs[i]->framerate_denominator);
        formats.push_back({specs[i]->width, specs[i]->height, specs[i]->framerate_numerator / denominator});
    }
    SDL_CameraSpec spec{};
    spec.width = 640;
    spec.height = 480;
    spec.framerate_numerator = 30;
    spec.framerate_denominator = 1;
    if (const auto chosen = chooseCameraFormat(formats))
        spec = *specs[*chosen];
    SDL_free(specs);
    spec.format = SDL_PIXELFORMAT_RGB24;
    spec.colorspace = SDL_COLORSPACE_SRGB;
    SDL_Camera *camera = SDL_OpenCamera(cameraId, &spec);
    return camera ? camera : SDL_OpenCamera(cameraId, nullptr);
}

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

void GestureController::setAllowed(unsigned gestures) {
    allowed_ = gestures;
}

void GestureController::setCamera(const std::string &name) {
    std::lock_guard lock(mutex_);
    if (preferredCamera_ == name)
        return;
    preferredCamera_ = name;
    cameraChanged_ = true;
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

void GestureController::setRecording(const std::filesystem::path &directory) {
    std::lock_guard lock(mutex_);
    recordings_ = directory;
}

void GestureController::setLabel(const std::string &label) {
    std::lock_guard lock(mutex_);
    label_ = label;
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

    while (!stopToken.stop_requested()) {
        const CameraSystem system;
        cameraChanged_ = false;
        const std::vector<SDL_CameraID> cameras = connectedCameras();
        std::vector<std::string> names;
        for (const SDL_CameraID camera : cameras) {
            const char *name = SDL_GetCameraName(camera);
            names.emplace_back(name && *name ? name : "未命名摄像头");
        }
        names = uniqueCameraNames(std::move(names));
        std::optional<std::size_t> chosen;
        {
            std::lock_guard lock(mutex_);
            chosen = chooseCamera(names, preferredCamera_);
            state_.camera = chosen ? names[*chosen] : "";
            state_.cameras = std::move(names);
            state_.handVisible = false;
            state_.output = {};
            state_.preview.reset();
        }
        if (!chosen) {
            setStatus("没有检测到摄像头，连接后会自动开始");
            waitBeforeRetry(stopToken);
        } else if (!capture(stopToken, cameras[*chosen], engine)) {
            break;
        }
    }
    running_ = false;
}

void GestureController::waitBeforeRetry(std::stop_token stopToken) {
    const auto end = std::chrono::steady_clock::now() + retryDelay;
    while (!stopToken.stop_requested() && !cameraChanged_ && std::chrono::steady_clock::now() < end)
        SDL_Delay(20);
}

bool GestureController::capture(std::stop_token stopToken, std::uint32_t cameraId, GestureEngine &engine) {
    SDL_Camera *camera = openCamera(cameraId);
    if (!camera) {
        setStatus(std::string("摄像头启动失败，正在重试：") + SDL_GetError());
        waitBeforeRetry(stopToken);
        return true;
    }

    engine.resetTracking();
    bool chooseAgain = true;
    bool approved = false;
    setStatus("正在等待摄像头画面…");
    GestureTracker tracker;
    std::unique_ptr<GestureRecorder> recorder;
    auto lastInference = std::chrono::steady_clock::now() - std::chrono::seconds(1);
    auto lastPreview = lastInference;
    std::chrono::steady_clock::time_point lastHand{};
    auto lastFrame = std::chrono::steady_clock::now();
    while (!stopToken.stop_requested() && !cameraChanged_) {
        const auto permission = SDL_GetCameraPermissionState(camera);
        if (permission == SDL_CAMERA_PERMISSION_STATE_DENIED) {
            setStatus("摄像头权限被拒绝，请在系统设置中允许访问");
            chooseAgain = false;
            break;
        }
        if (permission == SDL_CAMERA_PERMISSION_STATE_PENDING) {
            // SDL learns the answer from the first image after it.
            if (std::chrono::steady_clock::now() - lastFrame > cameraTimeout)
                setStatus("请在系统弹窗中允许使用摄像头");
        } else if (!approved) {
            approved = true;
            lastFrame = std::chrono::steady_clock::now();
        } else if (std::chrono::steady_clock::now() - lastFrame > cameraTimeout) {
            setStatus("摄像头没有画面，正在重新连接…");
            break;
        }

        Uint64 timestampNs = 0;
        SDL_Surface *surface = SDL_AcquireCameraFrame(camera, &timestampNs);
        if (!surface) {
            SDL_Delay(12);
            continue;
        }
        lastFrame = std::chrono::steady_clock::now();
        SDL_Surface *rgbSurface = SDL_ConvertSurface(surface, SDL_PIXELFORMAT_RGB24);
        SDL_ReleaseCameraFrame(camera, surface);
        if (!rgbSurface) {
            SDL_Delay(12);
            continue;
        }

        const auto now = std::chrono::steady_clock::now();
        // A camera frame every 33 ms: taps are short. The tolerance keeps a 30 fps camera at 30 fps.
        // Without a hand for a while, a look now and then is enough to notice one.
        if (tracker.handVisible() || lastHand == std::chrono::steady_clock::time_point{})
            lastHand = now;
        const bool waiting = !recorder && !previewEnabled_ && now - lastHand > std::chrono::seconds(2);
        if (now - lastInference >= std::chrono::milliseconds(waiting ? 95 : 28)) {
            lastInference = now;
            const double seconds = std::chrono::duration<double>(now.time_since_epoch()).count();
            if (resetRequested_.exchange(false)) {
                tracker.reset();
                engine.resetTracking();
            }
            tracker.setSensitivity(sensitivity_.load());
            tracker.setAllowed(allowed_.load());

            // Everything below uses the frame as the reader sees the interface. The interface is
            // turned clockwise on a laptop turned counterclockwise. In the mirrored camera image the
            // world is then turned clockwise by the same angle.
            VideoFrame frame = mirroredFrame(*rgbSurface);
            if (const int rotation = frameRotation_; rotation != 0)
                frame = rotateFrame(frame, 360 - rotation);
            const bool cameraDark = isDark(frame);
            const auto observation = engine.process(frame, seconds);
            const GestureOutput output = tracker.update(observation, seconds);
            std::filesystem::path recordings;
            RecordedFrame record{seconds, {}, tracker.sensitivity(), allowed_, observation, output};
            {
                std::lock_guard lock(mutex_);
                recordings = recordings_;
                record.label = label_;
            }
            if (recordings.empty() || (recorder && !recorder->fits(frame)))
                recorder.reset();
            if (!recordings.empty()) {
                if (!recorder)
                    recorder = std::make_unique<GestureRecorder>(recordings, frame.width, frame.height);
                recorder->write(frame, record);
            }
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
                state_.recordingError = recorder ? recorder->error() : "";
                state_.recording = recorder && recorder->error().empty();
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
                chooseAgain = false;
                break;
            }
        }
        SDL_DestroySurface(rgbSurface);
    }

    SDL_CloseCamera(camera);
    return chooseAgain;
}

} // namespace ultrareader
