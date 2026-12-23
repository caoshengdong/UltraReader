#pragma once

#include "gesture_tracker.h"
#include "video_frame.h"

#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>
#include <vector>

#include <onnxruntime_cxx_api.h>

namespace ultrapdf {

class GestureEngine {
public:
    GestureEngine(const std::filesystem::path &palmModel,
                  const std::filesystem::path &landmarkModel,
                  const std::filesystem::path &classifierModel = {});

    bool available() const;
    const std::string &error() const;
    std::optional<HandObservation> process(const VideoFrame &frame, double timestamp);

private:
    struct Crop {
        float left = 0;
        float top = 0;
        float right = 0;
        float bottom = 0;
    };

    std::vector<Ort::Value> infer(Ort::Session &session, const char *inputName,
                                  const VideoFrame &frame, int size,
                                  const std::optional<Crop> &crop);

    std::pair<int, float> classifyGesture(const float *landmarks);

    Ort::Env environment_;
    Ort::SessionOptions options_;
    std::optional<Ort::Session> palm_;
    std::optional<Ort::Session> landmark_;
    std::optional<Ort::Session> classifier_;
    std::string palmInput_;
    std::string landmarkInput_;
    std::string classifierInput_;
    std::string error_;
};

} // namespace ultrapdf
