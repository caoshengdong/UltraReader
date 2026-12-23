#pragma once

#include "hand_pose.h"

#include <optional>

namespace ultrapdf {

struct HandObservation {
    // Palm center, 0..1 of the frame.
    float x = 0.0f;
    float y = 0.0f;
    float confidence = 0.0f;
    double timestamp = 0.0;
    HandPose pose = HandPose::Neutral;
    float indexPinch = 10.0f;
    float middlePinch = 10.0f;
    // Palm size as a fraction of the frame height, and the frame's width / height.
    float palmSize = 0.25f;
    float aspect = 4.0f / 3.0f;
    // All landmarks, 0..1 of the frame.
    HandLandmarks landmarks{};
};

enum class GestureEvent {
    None,
    NextPage,
    PreviousPage,
};

enum class GestureSource {
    None,
    Hold,
    DoublePinch,
    Drag,
};

enum class GestureMode {
    Idle,
    Pinching,
    Turning,
    Scrolling,
    Pointing,
    Zooming,
};

struct GestureOutput {
    GestureEvent event = GestureEvent::None;
    GestureSource source = GestureSource::None;
    GestureMode mode = GestureMode::Idle;
    // Progress of a held palm or fist, 0..1, and the page turn it leads to (1 next, -1 previous).
    float holdProgress = 0.0f;
    int holdDirection = 0;
    // One tap of a double pinch is done and the second one is awaited.
    bool awaitingSecondPinch = false;
    // Progress of a dragged page turn: 1 or more turns to the next page, -1 or less to the previous.
    float turnProgress = 0.0f;
    // Movement since the previous frame, in palm sizes. Positive scrolls down or zooms in.
    float scrollDelta = 0.0f;
    float zoomDelta = 0.0f;
    // Smoothed index fingertip, 0..1 of the frame.
    float pointerX = 0.5f;
    float pointerY = 0.5f;
};

// Smooths a jittery signal at rest and follows it without lag when it moves (the 1€ filter).
class OneEuroFilter {
public:
    void reset();
    float update(float value, double time);

private:
    bool started_ = false;
    float value_ = 0.0f;
    float speed_ = 0.0f;
    double time_ = 0.0;
};

// Turns hand observations into page turns and continuous interactions. It holds no clock and no
// camera, so every behavior can be tested with synthetic observations.
class GestureTracker {
public:
    void reset();
    void setSensitivity(float sensitivity);
    float sensitivity() const;
    GestureOutput update(const std::optional<HandObservation> &observation, double now);
    bool handVisible() const;
    double cooldownRemaining(double now) const;

private:
    enum class Finger { None, Index, Middle };

    void updatePinch(const HandObservation &hand, GestureOutput &output);
    void updatePose(const HandObservation &hand, GestureOutput &output);
    void updateHold(double now, GestureOutput &output);
    void releasePinch(double now, GestureOutput &output);
    void fire(GestureEvent event, GestureSource source, double now, GestureOutput &output);
    void loseHand();

    float sensitivity_ = 1.0f;
    double lastGesture_ = -100.0;
    double lastSeen_ = -100.0;
    bool handVisible_ = false;

    // Palm position in palm sizes, smoothed.
    OneEuroFilter xFilter_;
    OneEuroFilter yFilter_;
    OneEuroFilter pointerXFilter_;
    OneEuroFilter pointerYFilter_;
    float x_ = 0.0f;
    float y_ = 0.0f;
    float previousY_ = 0.0f;
    float palmSize_ = 0.0f;

    Finger pinch_ = Finger::None;
    GestureMode pinchMode_ = GestureMode::Pinching;
    double pinchStart_ = -100.0;
    float pinchX_ = 0.0f;
    float pinchY_ = 0.0f;
    float turnProgress_ = 0.0f;
    Finger tapFinger_ = Finger::None;
    double tapReleased_ = -100.0;

    HandPose pose_ = HandPose::Neutral;
    double poseSince_ = -100.0;
    HandPose candidate_ = HandPose::Neutral;
    double candidateSince_ = -100.0;
    float poseX_ = 0.0f;
    float poseY_ = 0.0f;
    // A pose that already turned a page, or was only the way in or out of a pinch.
    HandPose spentPose_ = HandPose::Neutral;
    double rearmSince_ = -1.0;
};

} // namespace ultrapdf
