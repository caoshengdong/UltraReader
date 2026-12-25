#pragma once

#include "hand_pose.h"

#include <optional>

namespace ultrareader {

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
    // The hand is held up. One that types, rests on the desk or hangs down is not.
    bool raised = true;
    // All landmarks, 0..1 of the frame.
    HandLandmarks landmarks{};
};

// What the reader may switch off. A gesture that is off does not get in the way of the others.
enum GestureKind : unsigned {
    DoublePinchGesture = 1u << 0,
    DragGesture = 1u << 1,
    ScrollGesture = 1u << 2,
    HoldGesture = 1u << 3,
    PointGesture = 1u << 4,
    ZoomGesture = 1u << 5,
    AllGestures = (1u << 6) - 1,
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
    // A combination of GestureKind.
    void setAllowed(unsigned gestures);
    GestureOutput update(const std::optional<HandObservation> &observation, double now);
    bool handVisible() const;
    double cooldownRemaining(double now) const;

private:
    enum class Finger { None, Index, Middle };
    // A pinch turns out to be a tap, a pull to the side or a pull up or down. A spent one is none.
    // One that began while the hand moved waits for the hand to rest or to turn around.
    enum class PinchUse { Undecided, Turning, Scrolling, Moving, Spent };

    // How far one finger is from the thumb, and how far it was lately.
    struct Gap {
        float value = 10.0f;
        float opened = 0.0f;
        float closest = 10.0f;
        void follow(float gap, double elapsed);
        bool closed(float ease) const;
    };

    // Fingers that open a little and close again within one pinch: a quick double tap often looks so.
    struct Bump {
        float low = 10.0f;
        float high = 0.0f;
        double at = 0.0;
        int count = 0;
        void follow(float gap, double now);
    };

    // One quick pinch. A positive lean means the middle finger, a negative one the index finger.
    struct Tap {
        double released = -100.0;
        float lean = 0.0f;
        float x = 0.0f;
        float y = 0.0f;
        bool awaitsAnother = false;
    };

    bool allows(GestureKind kind) const;
    void startPinch(const HandObservation &hand, float ease);
    void updatePinch(const HandObservation &hand, GestureOutput &output);
    void updatePose(const HandObservation &hand, GestureOutput &output);
    void updateHold(double now, GestureOutput &output);
    void releasePinch(double now, GestureOutput &output);
    void finishPull(double now, GestureOutput &output);
    // A fluid pull counts, or is even shown, only as a part of a series.
    bool counts(double now) const;
    void fire(GestureEvent event, GestureSource source, double now, GestureOutput &output);
    void loseHand();
    void showTap(double now, GestureOutput &output);

    float sensitivity_ = 1.0f;
    unsigned allowed_ = AllGestures;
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
    float previousX_ = 0.0f;
    float previousY_ = 0.0f;
    // Palm sizes per second.
    float handSpeed_ = 0.0f;
    double lastSteady_ = -100.0;
    float palmSize_ = 0.0f;

    double lastUpdate_ = -100.0;
    double armedAt_ = -100.0;
    // The hand was seen with open fingers, so that a pinch can begin.
    bool armed_ = false;
    Gap index_;
    Gap middle_;
    // How far the fingers opened since the last pinch.
    float reopened_ = 10.0f;
    // When there was last no gap to measure, as in a fist.
    double folded_ = -100.0;
    Finger pinch_ = Finger::None;
    PinchUse pinchUse_ = PinchUse::Undecided;
    double pinchStart_ = -100.0;
    float pinchX_ = 0.0f;
    float pinchY_ = 0.0f;
    float pinchTravel_ = 0.0f;
    // Where the closed fingers rest, and since when.
    float restX_ = 0.0f;
    float restY_ = 0.0f;
    double restingSince_ = -100.0;
    bool rested_ = false;
    // Where a hand that moved while the fingers closed turned around, and the way it came (-1 or 1).
    float turnaroundX_ = 0.0f;
    float turnaroundY_ = 0.0f;
    float cameFrom_ = 0.0f;
    double turnaroundAt_ = -100.0;
    // This pull began at a turnaround.
    bool fluid_ = false;
    // The last pull that was far enough, whether or not it turned a page.
    double lastPull_ = -100.0;
    float lastPullDirection_ = 0.0f;
    Bump bump_;
    int openFrames_ = 0;
    float turnProgress_ = 0.0f;
    float turnSpeed_ = 0.0f;
    Tap tap_;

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

} // namespace ultrareader
