#pragma once

#include <optional>

namespace ultrapdf {

struct HandObservation {
    float x = 0.0f;
    float y = 0.0f;
    float confidence = 0.0f;
    bool openPalm = false;
    double timestamp = 0.0;
    bool closedFist = false;
};

enum class GestureEvent {
    None,
    NextPage,
    PreviousPage,
};

class GestureTracker {
public:
    void reset();
    void setSensitivity(float sensitivity);
    float sensitivity() const;
    GestureEvent update(const std::optional<HandObservation> &observation);
    bool handVisible() const;
    double cooldownRemaining(double now) const;

private:
    float sensitivity_ = 1.0f;
    double lastGesture_ = -100.0;
    double poseSince_ = -100.0;
    int currentPose_ = 0;
    int triggeredPose_ = 0;
    double rearmSince_ = -1.0;
    int missingFrames_ = 0;
    bool handVisible_ = false;
};

} // namespace ultrapdf
