#pragma once

#include "gesture_tracker.h"
#include "video_frame.h"

#include <atomic>
#include <filesystem>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <thread>

namespace ultrapdf {

struct GestureUpdate {
    std::optional<GestureEvent> event;
    GestureSource source = GestureSource::None;
    // The latest continuous state. Its scroll and zoom deltas add up between two updates.
    GestureOutput output;
    HandLandmarks landmarks{};
    float aspect = 4.0f / 3.0f;
    bool handVisible = false;
    float handX = 0.5f;
    float handY = 0.5f;
    double cooldownRemaining = 0.0;
    std::string status;
    std::shared_ptr<VideoFrame> preview;
};

class GestureController {
public:
    GestureController();
    ~GestureController();

    void start(const std::filesystem::path &palmModel,
               const std::filesystem::path &landmarkModel);
    void stop();
    bool running() const;
    void setSensitivity(float sensitivity);
    void setPreviewEnabled(bool enabled);
    void setFrameRotation(int degrees);
    void resetTracking();
    GestureUpdate takeUpdate();

private:
    void run(std::stop_token stopToken, std::filesystem::path palmModel,
             std::filesystem::path landmarkModel);
    void setStatus(const std::string &status);
    void stopLocked();

    std::atomic<float> sensitivity_{1.0f};
    std::atomic<bool> running_{false};
    std::atomic<bool> previewEnabled_{false};
    std::atomic<bool> resetRequested_{false};
    std::atomic<int> frameRotation_{0};
    std::mutex mutex_;
    std::mutex lifecycleMutex_;
    std::optional<GestureEvent> event_;
    GestureSource source_ = GestureSource::None;
    GestureUpdate state_;
    std::jthread thread_;
};

} // namespace ultrapdf
