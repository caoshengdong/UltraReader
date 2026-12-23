#include "gesture_tracker.h"

#include <algorithm>

namespace ultrapdf {

void GestureTracker::reset() {
    lastGesture_ = -100.0;
    poseSince_ = -100.0;
    currentPose_ = 0;
    triggeredPose_ = 0;
    rearmSince_ = -1.0;
    missingFrames_ = 0;
    handVisible_ = false;
}

void GestureTracker::setSensitivity(float sensitivity) {
    sensitivity_ = std::clamp(sensitivity, 0.5f, 2.0f);
}

float GestureTracker::sensitivity() const {
    return sensitivity_;
}

bool GestureTracker::handVisible() const {
    return handVisible_;
}

double GestureTracker::cooldownRemaining(double now) const {
    return std::max(0.0, 0.75 - (now - lastGesture_));
}

GestureEvent GestureTracker::update(const std::optional<HandObservation> &observation) {
    if (!observation || observation->confidence < 0.4f) {
        handVisible_ = false;
        if (++missingFrames_ > 3) {
            currentPose_ = 0;
            triggeredPose_ = 0;
            rearmSince_ = -1.0;
        }
        return GestureEvent::None;
    }

    missingFrames_ = 0;
    handVisible_ = true;
    const int pose = observation->openPalm ? 1 : observation->closedFist ? 2 : 3;
    if (pose != currentPose_) {
        currentPose_ = pose;
        poseSince_ = observation->timestamp;
        rearmSince_ = -1.0;
    }

    if (triggeredPose_ != 0) {
        if (pose == triggeredPose_)
            return GestureEvent::None;
        if (rearmSince_ < 0)
            rearmSince_ = observation->timestamp;
        if (observation->timestamp - rearmSince_ < 0.35)
            return GestureEvent::None;
        triggeredPose_ = 0;
        rearmSince_ = -1.0;
    }

    if (pose == 0 || pose == 3)
        return GestureEvent::None;
    const double holdTime = 0.55 / sensitivity_;
    if (observation->timestamp - poseSince_ < holdTime)
        return GestureEvent::None;

    triggeredPose_ = pose;
    lastGesture_ = observation->timestamp;
    return pose == 1 ? GestureEvent::NextPage : GestureEvent::PreviousPage;
}

} // namespace ultrapdf
