#pragma once

#include "gesture_tracker.h"
#include "video_frame.h"

#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>
#include <vector>

#include <onnxruntime_cxx_api.h>

namespace ultrareader {

class GestureEngine {
public:
    GestureEngine(const std::filesystem::path &palmModel,
                  const std::filesystem::path &landmarkModel,
                  const std::filesystem::path &classifierModel = {});

    bool available() const;
    const std::string &error() const;
    std::optional<HandObservation> process(const VideoFrame &frame, double timestamp);
    // Forgets the followed hand, so that the next frame searches the whole image again.
    void resetTracking();

private:
    // A square of the frame, in pixels, turned clockwise by angle (radians).
    struct Region {
        float centerX = 0;
        float centerY = 0;
        float size = 0;
        float angle = 0;
    };

    std::vector<Ort::Value> infer(Ort::Session &session, const char *inputName,
                                  const VideoFrame &frame, int size, const Region &region);
    std::optional<Region> findPalm(const VideoFrame &frame);
    std::optional<HandObservation> readHand(const VideoFrame &frame, const Region &region,
                                            double timestamp);
    int classifyGesture(const float *landmarks);

    Ort::Env environment_;
    Ort::SessionOptions options_;
    std::optional<Ort::Session> palm_;
    std::optional<Ort::Session> landmark_;
    std::optional<Ort::Session> classifier_;
    std::string palmInput_;
    std::string landmarkInput_;
    std::string classifierInput_;
    std::string error_;
    std::optional<Region> tracked_;
};

} // namespace ultrareader
