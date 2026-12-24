#pragma once

#include "gesture_tracker.h"
#include "video_frame.h"

#include <atomic>
#include <cstdint>
#include <filesystem>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <thread>
#include <vector>

namespace ultrapdf {

class GestureEngine;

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
    // Every connected camera, and the one in use.
    std::vector<std::string> cameras;
    std::string camera;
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
    // A combination of GestureKind.
    void setAllowed(unsigned gestures);
    // Empty for the automatic choice. A running camera is changed right away.
    void setCamera(const std::string &name);
    void setPreviewEnabled(bool enabled);
    void setFrameRotation(int degrees);
    void resetTracking();
    GestureUpdate takeUpdate();

private:
    void run(std::stop_token stopToken, std::filesystem::path palmModel,
             std::filesystem::path landmarkModel);
    // Follows the hand until the camera has to be chosen again. False when that would not help.
    bool capture(std::stop_token stopToken, std::uint32_t cameraId, GestureEngine &engine);
    // Lets the reader read a status, and connect a camera, before the next try.
    void waitBeforeRetry(std::stop_token stopToken);
    void setStatus(const std::string &status);
    void stopLocked();

    std::atomic<float> sensitivity_{1.0f};
    std::atomic<unsigned> allowed_{AllGestures};
    std::atomic<bool> running_{false};
    std::atomic<bool> previewEnabled_{false};
    std::atomic<bool> resetRequested_{false};
    std::atomic<bool> cameraChanged_{false};
    std::atomic<int> frameRotation_{0};
    std::mutex mutex_;
    std::mutex lifecycleMutex_;
    std::optional<GestureEvent> event_;
    GestureSource source_ = GestureSource::None;
    GestureUpdate state_;
    std::string preferredCamera_;
    std::jthread thread_;
};

} // namespace ultrapdf
