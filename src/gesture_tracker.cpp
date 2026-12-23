#include "gesture_tracker.h"

#include <algorithm>
#include <cmath>

namespace ultrapdf {
namespace {

constexpr double pi = 3.14159265358979323846;

// Times are in seconds, distances in palm sizes.
constexpr double lostAfter = 0.25;
constexpr double poseGlitch = 0.1;
constexpr double rearmTime = 0.35;
constexpr double holdTime = 0.55;
constexpr double continuousPoseTime = 0.25;
constexpr double tapTime = 0.4;
constexpr double doubleTapGap = 0.5;
constexpr double cooldown = 0.75;
constexpr float dragStart = 0.3f;
constexpr float turnDistance = 1.0f;
constexpr float holdMovement = 0.6f;
constexpr float pinchClosed = 0.25f;
constexpr float pinchOpened = 0.4f;

} // namespace

void OneEuroFilter::reset() {
    started_ = false;
    speed_ = 0.0f;
}

float OneEuroFilter::update(float value, double time) {
    if (!started_) {
        started_ = true;
        value_ = value;
        time_ = time;
        return value_;
    }
    const double elapsed = std::max(time - time_, 1e-3);
    time_ = time;
    const auto weight = [elapsed](double cutoff) {
        const double r = 2.0 * pi * cutoff * elapsed;
        return static_cast<float>(r / (r + 1.0));
    };
    const float speed = (value - value_) / static_cast<float>(elapsed);
    speed_ += weight(1.0) * (speed - speed_);
    value_ += weight(1.5 + 2.0 * std::abs(speed_)) * (value - value_);
    return value_;
}

void GestureTracker::reset() {
    lastGesture_ = -100.0;
    lastSeen_ = -100.0;
    loseHand();
}

void GestureTracker::loseHand() {
    handVisible_ = false;
    xFilter_.reset();
    yFilter_.reset();
    pointerXFilter_.reset();
    pointerYFilter_.reset();
    palmSize_ = 0.0f;
    pinch_ = Finger::None;
    turnProgress_ = 0.0f;
    tapFinger_ = Finger::None;
    pose_ = HandPose::Neutral;
    candidate_ = HandPose::Neutral;
    spentPose_ = HandPose::Neutral;
    rearmSince_ = -1.0;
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
    return std::max(0.0, cooldown - (now - lastGesture_));
}

void GestureTracker::fire(GestureEvent event, GestureSource source, double now, GestureOutput &output) {
    output.event = event;
    output.source = source;
    lastGesture_ = now;
}

GestureOutput GestureTracker::update(const std::optional<HandObservation> &observation, double now) {
    GestureOutput output;
    if (!observation || observation->confidence < 0.4f) {
        // A few missed frames keep the interaction where it is.
        if (now - lastSeen_ > lostAfter)
            loseHand();
        else if (pinch_ != Finger::None)
            output.mode = pinchMode_;
        output.turnProgress = turnProgress_;
        return output;
    }

    const HandObservation &hand = *observation;
    const bool appeared = !handVisible_;
    handVisible_ = true;
    lastSeen_ = now;
    // The palm size sets the scale of every movement, so it must not flicker with the landmarks.
    const float size = std::max(hand.palmSize, 0.02f);
    if (appeared) {
        palmSize_ = size;
        poseSince_ = candidateSince_ = now;
    }
    palmSize_ += 0.15f * (size - palmSize_);
    x_ = xFilter_.update(hand.x * hand.aspect, now);
    y_ = yFilter_.update(hand.y, now);
    if (appeared) {
        previousY_ = y_;
        poseX_ = x_;
        poseY_ = y_;
    }
    output.pointerX = pointerXFilter_.update(hand.landmarks[8].x, now);
    output.pointerY = pointerYFilter_.update(hand.landmarks[8].y, now);

    updatePinch(hand, output);
    if (pinch_ == Finger::None && output.event == GestureEvent::None)
        updatePose(hand, output);
    previousY_ = y_;
    return output;
}

void GestureTracker::updatePinch(const HandObservation &hand, GestureOutput &output) {
    const double now = hand.timestamp;
    const float ease = std::clamp(std::sqrt(sensitivity_), 0.8f, 1.25f);

    if (pinch_ == Finger::None) {
        const float closest = std::min(hand.indexPinch, hand.middlePinch);
        if (closest < pinchClosed * ease) {
            pinch_ = hand.indexPinch <= hand.middlePinch ? Finger::Index : Finger::Middle;
            pinchMode_ = GestureMode::Pinching;
            pinchStart_ = now;
            pinchX_ = x_;
            pinchY_ = y_;
            turnProgress_ = 0.0f;
        }
    } else {
        const float gap = pinch_ == Finger::Index ? hand.indexPinch : hand.middlePinch;
        if (gap > pinchOpened * ease) {
            releasePinch(now, output);
            return;
        }
    }
    if (pinch_ == Finger::None) {
        if (tapFinger_ != Finger::None && now - tapReleased_ > doubleTapGap)
            tapFinger_ = Finger::None;
        output.awaitingSecondPinch = tapFinger_ != Finger::None;
        return;
    }

    const float dx = (x_ - pinchX_) / palmSize_;
    const float dy = (y_ - pinchY_) / palmSize_;
    if (pinch_ == Finger::Index && pinchMode_ == GestureMode::Pinching &&
        std::hypot(dx, dy) > dragStart) {
        // The first direction decides between turning and scrolling until the fingers open.
        pinchMode_ = std::abs(dx) > std::abs(dy) ? GestureMode::Turning : GestureMode::Scrolling;
        tapFinger_ = Finger::None;
    }
    if (pinchMode_ == GestureMode::Turning)
        // The page follows the hand: pulling it to the left brings the next page.
        turnProgress_ = std::clamp(-dx * ease / turnDistance, -1.5f, 1.5f);
    else if (pinchMode_ == GestureMode::Scrolling)
        // The page follows the hand here too: pulling it up scrolls down.
        output.scrollDelta = (previousY_ - y_) / palmSize_;
    output.mode = pinchMode_;
    output.turnProgress = turnProgress_;
    output.awaitingSecondPinch = tapFinger_ != Finger::None;
}

void GestureTracker::releasePinch(double now, GestureOutput &output) {
    const Finger finger = pinch_;
    pinch_ = Finger::None;
    if (pinchMode_ == GestureMode::Turning) {
        if (std::abs(turnProgress_) >= 1.0f)
            fire(turnProgress_ > 0 ? GestureEvent::NextPage : GestureEvent::PreviousPage,
                 GestureSource::Drag, now, output);
        tapFinger_ = Finger::None;
    } else if (pinchMode_ == GestureMode::Pinching && now - pinchStart_ <= tapTime) {
        if (tapFinger_ == finger && pinchStart_ - tapReleased_ <= doubleTapGap) {
            fire(finger == Finger::Index ? GestureEvent::NextPage : GestureEvent::PreviousPage,
                 GestureSource::DoublePinch, now, output);
            tapFinger_ = Finger::None;
        } else {
            tapFinger_ = finger;
            tapReleased_ = now;
            output.awaitingSecondPinch = true;
        }
    } else {
        tapFinger_ = Finger::None;
    }
    turnProgress_ = 0.0f;

    // Opening the fingers looks like an open palm. It must not turn another page.
    pose_ = candidate_ = HandPose::Neutral;
    poseSince_ = candidateSince_ = now;
    spentPose_ = HandPose::OpenPalm;
    rearmSince_ = -1.0;
}

void GestureTracker::updatePose(const HandObservation &hand, GestureOutput &output) {
    const double now = hand.timestamp;
    if (hand.pose != candidate_) {
        candidate_ = hand.pose;
        candidateSince_ = now;
    }
    // One misread frame must not restart a hold.
    if (candidate_ != pose_ && (now - candidateSince_ >= poseGlitch || pose_ == HandPose::Neutral)) {
        pose_ = candidate_;
        poseSince_ = candidateSince_;
        poseX_ = x_;
        poseY_ = y_;
    }

    if (spentPose_ != HandPose::Neutral) {
        if (pose_ == spentPose_ || candidate_ == spentPose_) {
            rearmSince_ = -1.0;
        } else {
            if (rearmSince_ < 0)
                rearmSince_ = candidateSince_;
            if (now - rearmSince_ >= rearmTime) {
                spentPose_ = HandPose::Neutral;
                rearmSince_ = -1.0;
            }
        }
    }

    if (pose_ == HandPose::Point && now - poseSince_ >= continuousPoseTime) {
        output.mode = GestureMode::Pointing;
    } else if (pose_ == HandPose::Victory && now - poseSince_ >= continuousPoseTime) {
        output.mode = GestureMode::Zooming;
        output.zoomDelta = (previousY_ - y_) / palmSize_;
    } else if (pose_ == HandPose::OpenPalm || pose_ == HandPose::Fist) {
        updateHold(now, output);
    }
}

void GestureTracker::updateHold(double now, GestureOutput &output) {
    if (spentPose_ != HandPose::Neutral)
        return;
    // Waving or walking past the camera is not a hold.
    if (std::hypot(x_ - poseX_, y_ - poseY_) > holdMovement * palmSize_) {
        poseSince_ = now;
        poseX_ = x_;
        poseY_ = y_;
    }
    const int direction = pose_ == HandPose::OpenPalm ? 1 : -1;
    const double progress = (now - poseSince_) * sensitivity_ / holdTime;
    if (progress < 1.0) {
        output.holdProgress = static_cast<float>(std::max(progress, 0.0));
        output.holdDirection = direction;
        return;
    }
    spentPose_ = pose_;
    rearmSince_ = -1.0;
    fire(direction > 0 ? GestureEvent::NextPage : GestureEvent::PreviousPage,
         GestureSource::Hold, now, output);
}

} // namespace ultrapdf
