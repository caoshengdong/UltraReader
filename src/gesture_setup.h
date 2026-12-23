#pragma once

#include "gesture_tracker.h"

namespace ultrapdf {

enum class GestureSetupStep {
    PositionHand,
    SwipeUp,
    SwipeDown,
    Complete,
};

class GestureSetup {
public:
    void start(double now);
    GestureSetupStep update(bool handVisible, GestureEvent event, double now);
    float holdProgress(double now) const;
    GestureSetupStep step() const;

private:
    GestureSetupStep step_ = GestureSetupStep::PositionHand;
    double handSince_ = -1.0;
};

} // namespace ultrapdf
