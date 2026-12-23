#include "gesture_setup.h"

#include <algorithm>

namespace ultrapdf {

void GestureSetup::start(double) {
    step_ = GestureSetupStep::PositionHand;
    handSince_ = -1.0;
}

GestureSetupStep GestureSetup::update(bool handVisible, GestureEvent event, double now) {
    if (step_ == GestureSetupStep::PositionHand) {
        if (!handVisible) {
            handSince_ = -1.0;
        } else {
            if (handSince_ < 0)
                handSince_ = now;
            if (now - handSince_ >= 0.8)
                step_ = GestureSetupStep::SwipeUp;
        }
    } else if (step_ == GestureSetupStep::SwipeUp && event == GestureEvent::NextPage) {
        step_ = GestureSetupStep::SwipeDown;
    } else if (step_ == GestureSetupStep::SwipeDown && event == GestureEvent::PreviousPage) {
        step_ = GestureSetupStep::Complete;
    }
    return step_;
}

float GestureSetup::holdProgress(double now) const {
    if (step_ != GestureSetupStep::PositionHand || handSince_ < 0)
        return 0.0f;
    return std::clamp(static_cast<float>((now - handSince_) / 0.8), 0.0f, 1.0f);
}

GestureSetupStep GestureSetup::step() const {
    return step_;
}

} // namespace ultrapdf
