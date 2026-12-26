#include "gesture_tracker.h"

#include <algorithm>
#include <cmath>
#include <utility>

namespace ultrareader {
namespace {

constexpr double pi = 3.14159265358979323846;

// Times are in seconds, distances in palm sizes.
constexpr double lostAfter = 0.25;
constexpr double poseGlitch = 0.1;
constexpr double rearmTime = 0.35;
constexpr double holdTime = 0.55;
constexpr double continuousPoseTime = 0.25;
constexpr double cooldown = 0.75;
constexpr float holdMovement = 0.6f;
// Hands farther away than this belong to somebody else.
constexpr float smallestPalm = 0.06f;

// A hand that just came into view, perhaps with something between its fingers, is not pinching yet.
constexpr double armTime = 0.2;
// After fingers that held something or moved about, the next pinch may belong to the same thing.
constexpr double armAgainTime = 0.45;
// Closed fingers touch. Fingers that came much closer than they were are closed as well: how near the
// tips seem to be depends on the hand, on its angle and on the camera.
constexpr float touching = 0.25f;
constexpr float nearlyTouching = 0.38f;
constexpr float closedShare = 0.45f;
constexpr float opened = 0.42f;
// Between two quick taps the fingers open only a little.
constexpr float reopening = 0.17f;
constexpr float reclosing = 0.12f;
// Fingers this far apart after the measuring noise belong to a clear choice of the finger.
constexpr float clearLean = 0.07f;
constexpr float oppositeLean = 0.3f;

// Who wants to pinch holds the hand still for it. Fingers also close while a hand moves about.
// It may start to pull while the fingers still close.
constexpr float steadyHand = 0.8f;
constexpr double steadyMemory = 0.12;

// One frame is a misread, a long pinch is something else.
constexpr double shortestTap = 0.045;
constexpr double longestTap = 0.6;
constexpr double tapGap = 0.5;
// Fingertips of a fist, or of a hand around something, flicker between folded and touching. A real
// pinch closes from an open hand.
constexpr double afterFist = 0.25;
constexpr float unmeasured = 5.0f;
constexpr float bumpHeight = 0.07f;
constexpr double longestDouble = 0.9;
constexpr float tapTravel = 0.35f;
constexpr float tapDistance = 0.7f;

constexpr float pullStart = 0.25f;
// Many readers pinch, wait a moment and only then pull. After the first moment the hand has to rest
// before a pull: who writes with a pen keeps moving. Nobody waits longer than this.
constexpr double pullDelay = 0.9;
constexpr double restBeforePull = 0.5;
constexpr float restRadius = 0.1f;
// Who turns several pages in a row closes the fingers on the way back, and pulls right after. Hands
// that talk do that as well, so such a pull only counts soon after another one the same way.
constexpr double turnaroundTime = 0.6;
constexpr double seriesTime = 2.0;
constexpr double longestWait = 5.0;
constexpr float turnDistance = 0.8f;
// A pull after a rest is meant. This far, it turns the page at once: the hand often goes back before
// the fingers open.
constexpr float certainProgress = 1.5f;
// A quick pull turns the page earlier, as a flick does on a touch screen.
constexpr float flickProgress = 0.5f;
constexpr float flickSpeed = 1.5f;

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
    armed_ = false;
    index_ = middle_ = {};
    reopened_ = 10.0f;
    pinch_ = Finger::None;
    turnProgress_ = 0.0f;
    tap_ = {};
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

void GestureTracker::setAllowed(unsigned gestures) {
    allowed_ = gestures;
}

bool GestureTracker::allows(GestureKind kind) const {
    return (allowed_ & kind) != 0;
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
    if (!observation || observation->confidence < 0.4f || observation->palmSize < smallestPalm) {
        // A few missed frames keep the interaction where it is.
        if (now - lastSeen_ > lostAfter)
            loseHand();
        else if (pinch_ != Finger::None && pinchUse_ == PinchUse::Turning)
            output.mode = GestureMode::Turning;
        output.turnProgress = turnProgress_;
        showTap(now, output);
        return output;
    }

    const HandObservation &hand = *observation;
    const bool appeared = !handVisible_;
    handVisible_ = true;
    lastSeen_ = now;
    // The palm size sets the scale of every movement, so it must not flicker with the landmarks.
    const float size = std::max(hand.palmSize, 0.02f);
    if (appeared) {
        armedAt_ = now + armTime;
        lastUpdate_ = now;
        palmSize_ = size;
        poseSince_ = candidateSince_ = now;
    }
    palmSize_ += 0.15f * (size - palmSize_);
    x_ = xFilter_.update(hand.x * hand.aspect, now);
    y_ = yFilter_.update(hand.y, now);
    if (appeared) {
        previousX_ = x_;
        previousY_ = y_;
        handSpeed_ = 0.0f;
        poseX_ = x_;
        poseY_ = y_;
    }
    const auto elapsed = static_cast<float>(std::max(now - lastUpdate_, 1e-3));
    handSpeed_ += 0.35f * (std::hypot(x_ - previousX_, y_ - previousY_) / palmSize_ / elapsed - handSpeed_);
    if (handSpeed_ < steadyHand)
        lastSteady_ = now;
    output.pointerX = pointerXFilter_.update(hand.landmarks[8].x, now);
    output.pointerY = pointerYFilter_.update(hand.landmarks[8].y, now);

    updatePinch(hand, output);
    if (pinch_ == Finger::None && output.event == GestureEvent::None)
        updatePose(hand, output);
    previousX_ = x_;
    previousY_ = y_;
    lastUpdate_ = now;
    return output;
}

void GestureTracker::Gap::follow(float gap, double elapsed) {
    value = gap;
    closest = std::min(closest, gap);
    // A folded finger has no gap to measure.
    if (gap < unmeasured)
        opened = std::max(gap, opened - static_cast<float>(0.25 * elapsed));
}

bool GestureTracker::Gap::closed(float ease) const {
    return value < touching * ease || (value < nearlyTouching * ease && value < closedShare * opened);
}

void GestureTracker::Bump::follow(float gap, double now) {
    if (high > low + bumpHeight && gap < high - bumpHeight) {
        ++count;
        at = now;
        low = gap;
        high = gap;
        return;
    }
    if (gap < low) {
        low = gap;
        high = gap;
    }
    high = std::max(high, gap);
}

void GestureTracker::showTap(double now, GestureOutput &output) {
    if (tap_.awaitsAnother && pinch_ == Finger::None && now - tap_.released > tapGap)
        tap_ = {};
    output.awaitingSecondPinch = tap_.awaitsAnother;
}

void GestureTracker::startPinch(const HandObservation &hand, float ease) {
    const bool index = index_.closed(ease);
    const bool middle = middle_.closed(ease);
    if (!index && !middle)
        return;
    // Wobbling around the threshold is one pinch, not two.
    if (std::min(index_.value, middle_.value) > reopened_ - reclosing)
        return;
    pinch_ = index && (!middle || index_.value <= middle_.value) ? Finger::Index : Finger::Middle;
    const bool fromFist = hand.timestamp - folded_ <= afterFist;
    pinchUse_ = !armed_ || !hand.raised || fromFist ? PinchUse::Spent
                : hand.timestamp - lastSteady_ <= steadyMemory ? PinchUse::Undecided : PinchUse::Moving;
    pinchStart_ = restingSince_ = hand.timestamp;
    pinchX_ = restX_ = x_;
    pinchY_ = restY_ = y_;
    pinchTravel_ = 0.0f;
    rested_ = false;
    fluid_ = false;
    turnaroundX_ = x_;
    turnaroundY_ = y_;
    turnaroundAt_ = hand.timestamp;
    cameFrom_ = x_ < previousX_ ? -1.0f : 1.0f;
    bump_ = {};
    openFrames_ = 0;
    turnProgress_ = 0.0f;
    turnSpeed_ = 0.0f;
    index_.closest = index_.value;
    middle_.closest = middle_.value;
}

void GestureTracker::updatePinch(const HandObservation &hand, GestureOutput &output) {
    const double now = hand.timestamp;
    const float ease = std::clamp(std::sqrt(sensitivity_), 0.8f, 1.25f);
    const double elapsed = std::max(now - lastUpdate_, 1e-3);
    index_.follow(hand.indexPinch, elapsed);
    middle_.follow(hand.middlePinch, elapsed);
    if (std::min(index_.value, middle_.value) >= unmeasured)
        folded_ = now;

    if (pinch_ == Finger::None) {
        reopened_ = std::max(reopened_, std::min(index_.value, middle_.value));
        startPinch(hand, ease);
        if (pinch_ == Finger::None) {
            armed_ = armed_ || now >= armedAt_;
            showTap(now, output);
            return;
        }
    }

    pinchTravel_ = std::max(pinchTravel_, std::hypot(x_ - pinchX_, y_ - pinchY_) / palmSize_);
    const bool undecided = pinchUse_ == PinchUse::Undecided || pinchUse_ == PinchUse::Moving;
    const bool waited = pinchUse_ == PinchUse::Moving || now - pinchStart_ > pullDelay;
    if (undecided) {
        rested_ = now - restingSince_ >= restBeforePull;
        if (!rested_ && std::hypot(x_ - restX_, y_ - restY_) > restRadius * palmSize_) {
            restX_ = x_;
            restY_ = y_;
            restingSince_ = now;
        }
        if (waited) {
            // The pull starts where the hand rested, not where it wandered from.
            pinchX_ = restX_;
            pinchY_ = restY_;
        }
    }
    float dx = (x_ - pinchX_) / palmSize_;
    const float dy = (y_ - pinchY_) / palmSize_;
    if (undecided && now - pinchStart_ > longestWait) {
        pinchUse_ = PinchUse::Spent;
    } else if (pinchUse_ == PinchUse::Moving && rested_) {
        pinchUse_ = PinchUse::Undecided;
    } else if (pinchUse_ == PinchUse::Moving) {
        if ((x_ - turnaroundX_) * cameFrom_ >= 0) {
            turnaroundX_ = x_;
            turnaroundY_ = y_;
            turnaroundAt_ = now;
        } else if (allows(DragGesture) && turnaroundAt_ - pinchStart_ <= turnaroundTime &&
                   std::abs(x_ - turnaroundX_) > pullStart * palmSize_ &&
                   std::abs(x_ - turnaroundX_) > std::abs(y_ - turnaroundY_)) {
            pinchUse_ = PinchUse::Turning;
            fluid_ = true;
            pinchX_ = turnaroundX_;
            pinchY_ = turnaroundY_;
            dx = (x_ - pinchX_) / palmSize_;
            tap_ = {};
        }
    } else if (pinchUse_ == PinchUse::Undecided && (rested_ || !waited) && std::hypot(dx, dy) > pullStart) {
        // The first direction decides until the fingers open.
        const bool sideways = std::abs(dx) > std::abs(dy);
        if (sideways && allows(DragGesture) && std::abs(dx) > pullStart)
            pinchUse_ = PinchUse::Turning;
        else if (!sideways && allows(ScrollGesture))
            pinchUse_ = PinchUse::Scrolling;
        if (pinchUse_ != PinchUse::Undecided)
            tap_ = {};
    }
    if (pinchUse_ == PinchUse::Turning) {
        // The page follows the hand: pulling it to the left brings the next page.
        const float progress = std::clamp(-dx * ease / turnDistance, -1.5f, 1.5f);
        turnSpeed_ += 0.4f * ((progress - turnProgress_) / static_cast<float>(elapsed) - turnSpeed_);
        turnProgress_ = progress;
        if (counts(now))
            output.mode = GestureMode::Turning;
        if (rested_ && std::abs(progress) >= certainProgress) {
            finishPull(now, output);
            pinchUse_ = PinchUse::Spent;
            turnProgress_ = 0.0f;
        }
    } else if (pinchUse_ == PinchUse::Scrolling) {
        // The page follows the hand here too: pulling it up scrolls down.
        output.scrollDelta = (previousY_ - y_) / palmSize_;
        output.mode = GestureMode::Scrolling;
    } else if (pinchUse_ == PinchUse::Undecided) {
        output.mode = GestureMode::Pinching;
    }

    // The finger that came closest is the one that has to open again.
    const Gap &finger = index_.closest <= middle_.closest ? index_ : middle_;
    bump_.follow(finger.value, now);
    const bool pulling = pinchUse_ == PinchUse::Turning || pinchUse_ == PinchUse::Scrolling;
    const bool open = finger.value > opened * ease || (!pulling && finger.value > finger.closest + reopening);
    openFrames_ = open ? openFrames_ + 1 : 0;
    // One misread frame must not drop a page, nor may a finger that is out of sight end a tap.
    if (openFrames_ >= (pulling || finger.value >= 5.0f ? 2 : 1)) {
        releasePinch(now, output);
        return;
    }
    output.turnProgress = counts(now) ? turnProgress_ : 0.0f;
    output.awaitingSecondPinch = tap_.awaitsAnother;
}

bool GestureTracker::counts(double now) const {
    return !fluid_ || (now - lastPull_ <= seriesTime && turnProgress_ * lastPullDirection_ > 0);
}

void GestureTracker::finishPull(double now, GestureOutput &output) {
    if (counts(now))
        fire(turnProgress_ > 0 ? GestureEvent::NextPage : GestureEvent::PreviousPage, GestureSource::Drag, now, output);
    lastPull_ = now;
    lastPullDirection_ = turnProgress_;
}

void GestureTracker::releasePinch(double now, GestureOutput &output) {
    const float lean = std::clamp(index_.closest - middle_.closest, -1.0f, 1.0f);
    const double duration = now - pinchStart_;
    const Tap first = std::exchange(tap_, {});
    pinch_ = Finger::None;
    reopened_ = std::min(index_.value, middle_.value);
    output.mode = GestureMode::Idle;
    if (pinchUse_ == PinchUse::Spent) {
        armed_ = false;
        armedAt_ = now + armAgainTime;
    } else if (pinchUse_ == PinchUse::Turning) {
        const bool flick = std::abs(turnProgress_) >= flickProgress &&
                           turnSpeed_ * turnProgress_ > 0 && std::abs(turnSpeed_) >= flickSpeed;
        if (std::abs(turnProgress_) >= 1.0f || flick)
            finishPull(now, output);
    } else if (pinchUse_ == PinchUse::Undecided && allows(DoublePinchGesture) &&
               duration >= shortestTap && duration <= (bump_.count == 1 ? longestDouble : longestTap) &&
               pinchTravel_ <= tapTravel) {
        const bool second = first.awaitsAnother && pinchStart_ - first.released <= tapGap &&
                            std::hypot(x_ - first.x, y_ - first.y) <= tapDistance * palmSize_;
        const bool opposite = first.lean * lean < 0 &&
                              std::min(std::abs(first.lean), std::abs(lean)) > oppositeLean;
        const bool tappedTwice = bump_.count == 1 && bump_.at - pinchStart_ >= shortestTap;
        if ((second && !opposite) || (tappedTwice && !first.awaitsAnother)) {
            // Both taps together tell the finger. The index finger often brings the middle finger
            // along, so going back needs a clear middle finger.
            const float both = second ? (first.lean + lean) / 2 : lean;
            fire(both > clearLean ? GestureEvent::PreviousPage : GestureEvent::NextPage,
                 GestureSource::DoublePinch, now, output);
        } else {
            tap_ = {now, lean, x_, y_, true};
            output.awaitingSecondPinch = true;
        }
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

    if (pose_ == HandPose::Point && allows(PointGesture) && now - poseSince_ >= continuousPoseTime) {
        output.mode = GestureMode::Pointing;
    } else if (pose_ == HandPose::Victory && allows(ZoomGesture) && now - poseSince_ >= continuousPoseTime) {
        output.mode = GestureMode::Zooming;
        output.zoomDelta = (previousY_ - y_) / palmSize_;
    } else if (allows(HoldGesture) && (pose_ == HandPose::OpenPalm || pose_ == HandPose::Fist)) {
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

} // namespace ultrareader
