#include "frame_rotation.h"
#include "gesture_engine.h"
#include "gesture_recorder.h"
#include "gesture_tracker.h"
#include "gesture_camera.h"
#include "hand_pose.h"
#include "screen_turn.h"

#include <algorithm>
#include <array>
#include <cstring>
#include <chrono>
#include <cmath>
#include <filesystem>
#include <iostream>
#include <fstream>
#include <optional>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

namespace {

void require(bool condition, const std::string &message) {
    if (!condition)
        throw std::runtime_error(message);
}

using ultrareader::GestureEvent;
using ultrareader::GestureMode;
using ultrareader::GestureOutput;
using ultrareader::GestureSource;
using ultrareader::GestureTracker;
using ultrareader::HandLandmarks;
using ultrareader::HandObservation;
using ultrareader::HandPose;

// The gaps between the thumb and the fingers, of an open hand unless given.
struct Pinch {
    float index = 0.8f;
    float middle = 0.9f;
};

constexpr Pinch indexPinch{0.1f, 0.6f};
constexpr Pinch middlePinch{0.6f, 0.1f};

HandObservation hand(HandPose pose, double time, float x = 0.5f, float y = 0.5f, Pinch pinch = {}) {
    HandObservation observation;
    observation.x = x;
    observation.y = y;
    observation.confidence = 0.95f;
    observation.timestamp = time;
    observation.pose = pose;
    // As in analyzeHand(), a fist and a victory sign have no gaps to measure.
    const bool measured = pose != HandPose::Fist && pose != HandPose::Victory;
    observation.indexPinch = measured ? pinch.index : 10.0f;
    observation.middlePinch = measured ? pinch.middle : 10.0f;
    observation.landmarks[8] = {x, y};
    return observation;
}

// Plays a hand to a tracker at 30 frames per second and collects what it recognized.
class Player {
public:
    GestureTracker tracker;
    double now = 0.0;
    std::vector<GestureOutput> events;
    GestureOutput last;
    float scrolled = 0.0f;
    float zoomed = 0.0f;
    float farthestTurn = 0.0f;
    bool raised = true;

    // Moves the hand from its position to (x, y) over the given time.
    void play(HandPose pose, double seconds, Pinch pinch = {}, float x = 0.5f, float y = 0.5f) {
        const int frames = std::max(1, static_cast<int>(seconds * 30.0 + 0.5));
        const float startX = x_, startY = y_;
        for (int i = 1; i <= frames; ++i) {
            x_ = startX + (x - startX) * i / frames;
            y_ = startY + (y - startY) * i / frames;
            auto observation = hand(pose, now, x_, y_, pinch);
            observation.raised = raised;
            step(observation);
        }
    }

    void hide(double seconds) {
        for (int i = 0; i < static_cast<int>(seconds * 30.0 + 0.5); ++i)
            step(std::nullopt);
    }

    void tap(Pinch pinch) {
        play(HandPose::Neutral, 0.12, pinch);
        play(HandPose::OpenPalm, 0.15);
    }

private:
    void step(const std::optional<HandObservation> &observation) {
        last = tracker.update(observation, now);
        now += 1.0 / 30.0;
        scrolled += last.scrollDelta;
        zoomed += last.zoomDelta;
        if (std::abs(last.turnProgress) > std::abs(farthestTurn))
            farthestTurn = last.turnProgress;
        if (last.event != GestureEvent::None)
            events.push_back(last);
    }

    float x_ = 0.5f;
    float y_ = 0.5f;
};

void testHolds() {
    Player palm;
    palm.play(HandPose::OpenPalm, 0.4);
    require(palm.events.empty(), "A short open palm should not turn a page");
    require(palm.last.holdProgress > 0.4f && palm.last.holdDirection == 1,
            "A held palm should report its progress");
    palm.play(HandPose::OpenPalm, 3.0);
    require(palm.events.size() == 1 && palm.events[0].event == GestureEvent::NextPage &&
                palm.events[0].source == GestureSource::Hold,
            "A held palm should turn exactly one page");
    palm.play(HandPose::Fist, 1.0);
    require(palm.events.size() == 2 && palm.events[1].event == GestureEvent::PreviousPage,
            "A held fist should go back");

    Player glitch;
    glitch.play(HandPose::OpenPalm, 0.3);
    glitch.play(HandPose::Neutral, 0.033);
    glitch.play(HandPose::OpenPalm, 0.3);
    require(glitch.events.size() == 1, "One misread frame should not restart a hold");

    Player away;
    away.play(HandPose::OpenPalm, 1.0);
    away.hide(0.4);
    require(!away.tracker.handVisible(), "A missing hand should be reported");
    away.play(HandPose::OpenPalm, 1.0);
    require(away.events.size() == 2, "Taking the hand away should rearm the same pose");

    Player waving;
    for (int i = 0; i < 6; ++i)
        waving.play(HandPose::OpenPalm, 0.25, {}, i % 2 ? 0.2f : 0.8f);
    require(waving.events.empty(), "A waving hand is not a held palm");

    Player neutral;
    neutral.play(HandPose::Neutral, 2.0);
    require(neutral.events.empty(), "A relaxed hand should never turn a page");
}

void testDoublePinch() {
    Player next;
    next.play(HandPose::Neutral, 0.3);
    next.tap(indexPinch);
    require(next.events.empty() && next.last.awaitingSecondPinch, "One pinch should wait for a second");
    next.tap(indexPinch);
    require(next.events.size() == 1 && next.events[0].event == GestureEvent::NextPage &&
                next.events[0].source == GestureSource::DoublePinch,
            "A double pinch should turn to the next page");
    next.play(HandPose::OpenPalm, 2.0);
    require(next.events.size() == 1, "The open hand after a double pinch should not turn another page");
    next.tap(indexPinch);
    next.tap(indexPinch);
    require(next.events.size() == 2, "Another double pinch should turn another page");

    Player previous;
    previous.play(HandPose::Neutral, 0.3);
    previous.tap(middlePinch);
    previous.tap(middlePinch);
    require(previous.events.size() == 1 && previous.events[0].event == GestureEvent::PreviousPage,
            "A double pinch with the middle finger should go back");

    Player single;
    single.play(HandPose::Neutral, 0.3);
    single.tap(indexPinch);
    single.play(HandPose::Neutral, 0.8);
    single.tap(indexPinch);
    single.play(HandPose::Neutral, 0.8);
    require(single.events.empty(), "Two separate pinches are not a double pinch");

    Player mixed;
    mixed.play(HandPose::Neutral, 0.3);
    mixed.tap(indexPinch);
    mixed.tap(middlePinch);
    mixed.play(HandPose::Neutral, 0.8);
    require(mixed.events.empty(), "Pinches with different fingers are not a double pinch");

    Player slow;
    slow.play(HandPose::Neutral, 0.7, indexPinch);
    slow.tap(indexPinch);
    slow.play(HandPose::Neutral, 0.8);
    require(slow.events.empty(), "A long pinch is not a tap");

    // Between quick taps the fingers open only a little, and they need not touch.
    Player quick;
    quick.play(HandPose::Neutral, 0.4, {0.8f, 0.9f});
    for (int i = 0; i < 2; ++i) {
        quick.play(HandPose::Neutral, 0.1, {0.28f, 0.6f});
        quick.play(HandPose::Neutral, 0.07, {0.48f, 0.7f});
    }
    require(quick.events.size() == 1 && quick.events[0].event == GestureEvent::NextPage,
            "Quick, loose taps should count");

    // The middle finger comes along with the index finger. That is no way back.
    Player together;
    together.play(HandPose::Neutral, 0.3);
    together.tap({0.15f, 0.12f});
    together.tap({0.12f, 0.1f});
    require(together.events.size() == 1 && together.events[0].event == GestureEvent::NextPage,
            "Three fingers together should turn to the next page");

    Player wobble;
    wobble.play(HandPose::Neutral, 0.4, {0.8f, 0.9f});
    for (int i = 0; i < 8; ++i)
        wobble.play(HandPose::Neutral, 0.067, {i % 2 ? 0.28f : 0.2f, 0.6f});
    wobble.play(HandPose::Neutral, 0.5, {0.8f, 0.9f});
    require(wobble.events.empty(), "Fingers that tremble around the threshold pinch once");

    Player glitches;
    for (int i = 0; i < 12; ++i) {
        glitches.play(HandPose::Neutral, 0.2, {0.7f, 0.8f});
        glitches.play(HandPose::Neutral, 0.033, {0.1f, 0.6f});
    }
    require(glitches.events.empty(), "Single misread frames are no taps");

    Player lowered;
    lowered.raised = false;
    lowered.play(HandPose::Neutral, 0.3);
    for (int i = 0; i < 6; ++i)
        lowered.tap(indexPinch);
    require(lowered.events.empty(), "Hands on the keyboard should not turn pages");

    Player holding;
    holding.tap(indexPinch);
    holding.tap(indexPinch);
    require(holding.events.empty(), "A hand that comes with closed fingers holds something");
}

void testPinchDrag() {
    // The palm is a quarter of the frame height, so 0.3 of a 4:3 frame's width is 1.6 palms.
    Player next;
    next.play(HandPose::Neutral, 0.3);
    next.play(HandPose::Neutral, 0.5, indexPinch, 0.2f);
    require(next.last.mode == GestureMode::Turning && next.last.turnProgress >= 1.0f,
            "Pulling a pinched page to the left should show the next page coming");
    require(next.events.empty(), "The page should turn when the fingers open");
    next.play(HandPose::OpenPalm, 1.5, {}, 0.2f);
    require(next.events.size() == 1 && next.events[0].event == GestureEvent::NextPage &&
                next.events[0].source == GestureSource::Drag,
            "Letting go of a pulled page should turn it once");

    Player previous;
    previous.play(HandPose::Neutral, 0.3);
    previous.play(HandPose::Neutral, 0.5, indexPinch, 0.8f);
    previous.play(HandPose::Neutral, 0.2, {}, 0.8f);
    require(previous.events.size() == 1 && previous.events[0].event == GestureEvent::PreviousPage,
            "Pulling a page to the right should go back");

    Player undecided;
    undecided.play(HandPose::Neutral, 0.3);
    undecided.play(HandPose::Neutral, 0.4, indexPinch, 0.4f);
    require(undecided.farthestTurn > 0.2f, "A small pull should already move the page");
    undecided.play(HandPose::Neutral, 0.4, indexPinch, 0.5f);
    undecided.play(HandPose::Neutral, 0.3);
    require(undecided.events.empty(), "Putting a page back should not turn it");

    Player lost;
    lost.play(HandPose::Neutral, 0.3);
    lost.play(HandPose::Neutral, 0.5, indexPinch, 0.2f);
    lost.hide(0.5);
    require(lost.events.empty() && lost.last.turnProgress == 0.0f,
            "Losing the hand should put the page back");

    Player flick;
    flick.play(HandPose::Neutral, 0.3);
    flick.play(HandPose::Neutral, 0.1, indexPinch);
    flick.play(HandPose::Neutral, 0.13, indexPinch, 0.38f);
    flick.play(HandPose::Neutral, 0.2, {}, 0.38f);
    require(flick.events.size() == 1 && flick.events[0].event == GestureEvent::NextPage,
            "A short, quick pull should turn the page");

    Player pen;
    pen.play(HandPose::Neutral, 0.3);
    for (const float x : {0.53f, 0.47f, 0.53f, 0.47f, 0.53f, 0.47f})
        pen.play(HandPose::Neutral, 0.3, indexPinch, x);
    pen.play(HandPose::Neutral, 0.4, indexPinch, 0.2f);
    pen.play(HandPose::Neutral, 0.3, {}, 0.2f);
    require(pen.events.empty(), "A hand that keeps moving, as if it wrote, should not turn a page");

    Player holding;
    holding.play(HandPose::Neutral, 0.3);
    holding.play(HandPose::Neutral, 6.0, indexPinch);
    holding.play(HandPose::Neutral, 0.4, indexPinch, 0.2f);
    holding.play(HandPose::Neutral, 0.3, {}, 0.2f);
    require(holding.events.empty(), "Moving something held for long should not turn a page");

    // Seen in recordings: pinch, wait, pull far, and go back before the fingers open.
    Player patient;
    patient.play(HandPose::Neutral, 0.3);
    patient.play(HandPose::Neutral, 1.8, indexPinch);
    patient.play(HandPose::Neutral, 0.5, indexPinch, 0.2f);
    require(patient.events.size() == 1 && patient.events[0].event == GestureEvent::NextPage,
            "A far pull after a rest should turn the page at once");
    patient.play(HandPose::Neutral, 0.4, indexPinch, 0.5f);
    patient.play(HandPose::Neutral, 0.4, {}, 0.5f);
    require(patient.events.size() == 1, "Going back with closed fingers should not turn another page");

    // The hand still comes back from the last pull while the fingers close.
    Player returning;
    returning.play(HandPose::Neutral, 0.3);
    returning.play(HandPose::Neutral, 0.4, {}, 0.8f);
    returning.play(HandPose::Neutral, 0.1, indexPinch, 0.85f);
    returning.play(HandPose::Neutral, 1.2, indexPinch, 0.85f);
    returning.play(HandPose::Neutral, 0.5, indexPinch, 0.5f);
    returning.play(HandPose::Neutral, 0.3, {}, 0.5f);
    require(returning.events.size() == 1 && returning.events[0].event == GestureEvent::NextPage,
            "A pinch that began in motion can pull after a rest");

    // Turning page after page: the fingers close on the way back and pull at once.
    Player series;
    const auto pullInMotion = [&series] {
        series.play(HandPose::Neutral, 0.4, {}, 0.7f);
        series.play(HandPose::Neutral, 0.15, indexPinch, 0.8f);
        series.play(HandPose::Neutral, 0.4, indexPinch, 0.45f);
        series.play(HandPose::Neutral, 0.2, {}, 0.45f);
    };
    series.play(HandPose::Neutral, 0.3);
    for (std::size_t i = 0; i < 3; ++i) {
        pullInMotion();
        require(series.events.size() == i, "Pulls in motion count from the second one on");
    }
    require(series.events[0].event == GestureEvent::NextPage && series.events[1].event == GestureEvent::NextPage,
            "A series of pulls goes one way");
    series.play(HandPose::Neutral, 3.0, {}, 0.45f);
    pullInMotion();
    require(series.events.size() == 2, "A single pull in motion looks like a talking hand");

    // A fist whose fingertips flicker, as seen from a hand at the edge of the picture.
    Player flicker;
    flicker.play(HandPose::OpenPalm, 0.4);
    flicker.play(HandPose::Fist, 0.2);
    flicker.play(HandPose::Neutral, 0.13, Pinch{0.2f, 0.35f});
    flicker.play(HandPose::Fist, 0.13);
    flicker.play(HandPose::Neutral, 0.13, Pinch{0.2f, 0.45f});
    flicker.play(HandPose::Fist, 0.5);
    require(flicker.events.empty(), "A flickering fist does not tap");
    flicker.tracker.setAllowed(ultrareader::DoublePinchGesture | ultrareader::DragGesture);
    flicker.play(HandPose::OpenPalm, 0.6);
    flicker.tap(indexPinch);
    flicker.tap(indexPinch);
    require(flicker.events.size() == 1, "The hand can turn a page again once it opened");

    // A quick double tap whose fingers hardly open in between.
    for (const bool middle : {false, true}) {
        Player split;
        const Pinch closed = middle ? middlePinch : indexPinch;
        const Pinch ajar = middle ? Pinch{0.75f, 0.25f} : Pinch{0.25f, 0.75f};
        split.play(HandPose::Neutral, 0.4);
        split.play(HandPose::Neutral, 0.2, closed);
        split.play(HandPose::Neutral, 0.07, ajar);
        split.play(HandPose::Neutral, 0.2, closed);
        split.play(HandPose::Neutral, 0.6);
        require(split.events.size() == 1 && split.events[0].event ==
                    (middle ? GestureEvent::PreviousPage : GestureEvent::NextPage),
                "Fingers that open just a little still tap twice");
    }

    Player waving;
    waving.play(HandPose::Neutral, 0.3);
    waving.play(HandPose::Neutral, 0.4, {}, 0.8f);
    waving.play(HandPose::Neutral, 0.4, indexPinch, 0.3f);
    waving.play(HandPose::Neutral, 0.3, {}, 0.3f);
    require(waving.events.empty(), "Fingers that close while the hand moves about do not pull");

    Player turnsOnly;
    turnsOnly.tracker.setAllowed(ultrareader::DoublePinchGesture | ultrareader::DragGesture);
    turnsOnly.play(HandPose::OpenPalm, 1.5);
    turnsOnly.play(HandPose::Fist, 1.5);
    turnsOnly.play(HandPose::Victory, 0.6);
    turnsOnly.play(HandPose::Point, 0.6);
    require(turnsOnly.events.empty() && turnsOnly.last.mode == GestureMode::Idle,
            "Gestures that are off should not do anything");
    turnsOnly.play(HandPose::Neutral, 0.4, indexPinch, 0.5f, 0.35f);
    require(turnsOnly.scrolled == 0.0f, "A pull up does not scroll when that is off");
    turnsOnly.play(HandPose::Neutral, 0.4, indexPinch, 0.2f, 0.35f);
    turnsOnly.play(HandPose::Neutral, 0.2, {}, 0.2f, 0.35f);
    require(turnsOnly.events.size() == 1, "It can still become a pull to the side");

    Player scroll;
    scroll.play(HandPose::Neutral, 0.3);
    scroll.play(HandPose::Neutral, 0.6, indexPinch, 0.5f, 0.25f);
    require(scroll.last.mode == GestureMode::Scrolling && scroll.scrolled > 0.4f,
            "Pulling a pinched page up should scroll down");
    scroll.play(HandPose::Neutral, 0.3, {}, 0.5f, 0.25f);
    require(scroll.events.empty(), "Scrolling should not turn pages");
}

void testContinuousPoses() {
    Player zoom;
    zoom.play(HandPose::Victory, 0.5);
    require(zoom.last.mode == GestureMode::Zooming, "Two raised fingers should start zooming");
    zoom.play(HandPose::Victory, 0.5, {}, 0.5f, 0.3f);
    require(zoom.zoomed > 0.4f && zoom.events.empty(), "Raising two fingers should zoom in");

    Player point;
    point.play(HandPose::Point, 0.5);
    point.play(HandPose::Point, 0.5, {}, 0.7f, 0.3f);
    point.play(HandPose::Point, 0.3, {}, 0.7f, 0.3f);
    require(point.last.mode == GestureMode::Pointing, "A raised index finger should point");
    require(std::abs(point.last.pointerX - 0.7f) < 0.02f && std::abs(point.last.pointerY - 0.3f) < 0.02f,
            "The pointer should follow the fingertip");
    require(point.events.empty(), "Pointing should not turn pages");
}

// A right hand seen from the palm: the wrist at the origin, fingers up, one palm length to the knuckles.
HandLandmarks makeHand(std::array<bool, 4> raised) {
    HandLandmarks points{};
    points[1] = {-0.3f, -0.2f};
    points[2] = {-0.55f, -0.45f};
    points[3] = {-0.75f, -0.65f};
    points[4] = {-0.95f, -0.8f};
    constexpr std::array<ultrareader::HandPoint, 4> knuckles{{{-0.35f, -0.95f}, {-0.1f, -1.0f},
                                                           {0.13f, -0.93f}, {0.35f, -0.8f}}};
    for (std::size_t finger = 0; finger < 4; ++finger) {
        const auto base = knuckles[finger];
        const std::size_t first = 5 + finger * 4;
        points[first] = base;
        points[first + 1] = {base.x, base.y - (raised[finger] ? 0.4f : 0.25f)};
        points[first + 2] = {base.x, base.y - (raised[finger] ? 0.65f : 0.1f)};
        points[first + 3] = {base.x, base.y - (raised[finger] ? 0.9f : -0.1f)};
    }
    return points;
}

HandLandmarks turned(HandLandmarks points, float angle, float scale) {
    for (auto &point : points)
        point = {(point.x * std::cos(angle) - point.y * std::sin(angle)) * scale + 300.0f,
                 (point.x * std::sin(angle) + point.y * std::cos(angle)) * scale + 200.0f};
    return points;
}

void testHandPoses() {
    HandLandmarks fist = makeHand({false, false, false, false});
    fist[3] = {-0.3f, -0.8f};
    fist[4] = {-0.1f, -0.85f};
    HandLandmarks pointing = makeHand({true, false, false, false});
    pointing[3] = {-0.35f, -0.7f};
    pointing[4] = {-0.1f, -0.85f};
    HandLandmarks victory = makeHand({true, true, false, false});
    victory[4] = {0.05f, -0.85f};
    HandLandmarks index = makeHand({true, true, true, true});
    index[6] = {-0.5f, -1.25f};
    index[7] = {-0.6f, -1.3f};
    index[8] = {-0.7f, -1.25f};
    index[3] = {-0.72f, -0.9f};
    index[4] = {-0.74f, -1.2f};
    // A relaxed pinch with the other fingers curled looks a lot like a fist.
    HandLandmarks curled = makeHand({false, false, false, false});
    for (const int i : {3, 4, 6, 7, 8})
        curled[i] = index[i];
    HandLandmarks middle = makeHand({true, true, true, true});
    middle[10] = {-0.25f, -1.35f};
    middle[11] = {-0.4f, -1.4f};
    middle[12] = {-0.55f, -1.3f};
    middle[3] = {-0.6f, -0.95f};
    middle[4] = {-0.58f, -1.25f};

    HandLandmarks straight = makeHand({true, false, false, false});
    for (const int i : {3, 4, 10, 11, 12})
        straight[i] = middle[i];

    const HandLandmarks open = makeHand({true, true, true, true});
    require(ultrareader::isRaised(turned(open, 0.0f, 100.0f)) && ultrareader::isRaised(turned(open, -0.9f, 100.0f)),
            "A hand held up, also at an angle");
    require(!ultrareader::isRaised(turned(open, 1.6f, 100.0f)) && !ultrareader::isRaised(turned(open, 3.1f, 100.0f)),
            "A hand that lies or hangs down is not raised");

    for (const float angle : {0.0f, 1.5708f, 3.1416f, -1.5708f, 0.5f}) {
        for (const float scale : {30.0f, 150.0f}) {
            const auto analyze = [&](const HandLandmarks &points) {
                return ultrareader::analyzeHand(turned(points, angle, scale));
            };
            require(analyze(makeHand({true, true, true, true})).pose == HandPose::OpenPalm, "Open palm");
            require(analyze(makeHand({true, true, true, true})).indexPinch > 0.4f, "An open palm is not a pinch");
            require(analyze(fist).pose == HandPose::Fist, "Fist");
            require(analyze(fist).indexPinch > 1.0f && analyze(fist).middlePinch > 1.0f, "A fist is not a pinch");
            require(analyze(pointing).pose == HandPose::Point, "Pointing finger");
            require(analyze(pointing).middlePinch > 1.0f, "A pointing hand is not a pinch");
            require(analyze(victory).pose == HandPose::Victory, "Two raised fingers");
            require(analyze(victory).middlePinch > 1.0f, "Two raised fingers are not a pinch");
            require(analyze(index).indexPinch < 0.2f && analyze(index).middlePinch > 0.4f, "Index pinch");
            require(analyze(curled).indexPinch < 0.2f && analyze(curled).pose != HandPose::Fist,
                    "A pinch with curled fingers is not a fist");
            require(analyze(straight).middlePinch < 0.2f, "Middle pinch beside a straight index finger");
            require(analyze(middle).middlePinch < 0.2f && analyze(middle).indexPinch > 0.25f, "Middle pinch");
        }
    }
}

void testScreenTurn() {
    // Whatever display this runs on: a quarter turn or none, also for a point on no display.
    for (const auto &[x, y] : {std::pair{10.0, 10.0}, std::pair{-1e7, -1e7}}) {
        const int turn = ultrareader::systemScreenTurn(x, y);
        require(turn >= 0 && turn < 360 && turn % 90 == 0, "The screen is turned by quarter turns");
    }
}

void testFrameRotation() {
    ultrareader::VideoFrame frame;
    frame.width = 2;
    frame.height = 2;
    frame.rgb = {1, 0, 0, 2, 0, 0, 3, 0, 0, 4, 0, 0};
    const auto rotated = ultrareader::rotateFrame(frame, 90);
    require((rotated.rgb == std::vector<std::uint8_t>{3, 0, 0, 1, 0, 0, 4, 0, 0, 2, 0, 0}),
            "Clockwise rotation must move the bottom-left pixel to the top-left");
    const auto restored = ultrareader::rotateFrame(rotated, 270);
    require(restored.rgb == frame.rgb, "Opposite rotations must restore the original frame");
}

void testGestureModel(const std::filesystem::path &root) {
    ultrareader::GestureEngine engine(root / "third_party/models/palm_detection.onnx",
                                   root / "third_party/models/hand_landmark.onnx",
                                   root / "third_party/models/keypoint_classifier.onnx");
    require(engine.available(), engine.error());
    ultrareader::VideoFrame blank;
    blank.width = 64;
    blank.height = 64;
    blank.rgb.assign(64 * 64 * 3, 0);
    engine.process(blank, 1.0);
    require(engine.error().empty(), engine.error());

    ultrareader::VideoFrame handImage;
    handImage.width = 640;
    handImage.height = 480;
    const std::filesystem::path handPath = root / "tests/data/hand.rgb";
    const std::size_t bytes = static_cast<std::size_t>(handImage.width) * handImage.height * 3;
    std::ifstream input(handPath, std::ios::binary);
    handImage.rgb.resize(bytes);
    input.read(reinterpret_cast<char *>(handImage.rgb.data()), bytes);
    require(input.good() && input.gcount() == static_cast<std::streamsize>(bytes),
            "Hand test image should load");
    // The person in the image raises two fingers. Reading that as an open palm would turn a page.
    const auto check = [](const std::optional<HandObservation> &observation, const std::string &name) {
        require(observation.has_value(), name + ": the hand should be found");
        require(observation->confidence > 0.5f, name + ": the hand should be found with confidence");
        require(observation->pose == HandPose::Victory, name + ": two raised fingers should be recognized");
    };
    const auto found = engine.process(handImage, 2.0);
    check(found, "Search");
    require(std::abs(found->landmarks[8].x * 640 - 452) < 15 && std::abs(found->landmarks[8].y * 480 - 149) < 15,
            "The index fingertip should be where the image shows it");
    const auto followed = engine.process(handImage, 2.03);
    check(followed, "Follow");
    require(std::abs(followed->landmarks[8].x - found->landmarks[8].x) < 0.02f &&
                std::abs(followed->landmarks[8].y - found->landmarks[8].y) < 0.02f,
            "Following a hand should agree with searching for it");

    for (const int degrees : {90, 180, 270}) {
        engine.resetTracking();
        const auto turnedImage = ultrareader::rotateFrame(handImage, degrees);
        check(engine.process(turnedImage, 3.0), "Turned by " + std::to_string(degrees));
        check(engine.process(turnedImage, 3.03), "Followed, turned by " + std::to_string(degrees));
    }

    require(!engine.process(blank, 4.0).has_value(), "A hand that left should not be reported");
    require(engine.error().empty(), engine.error());
}

} // namespace

void testCameraChoice() {
    using Names = std::vector<std::string>;
    const Names mac{"FaceTime HD Camera", "Studio Display Camera"};
    require(ultrareader::chooseCamera(mac, "") == 1u, "an external camera comes before the built-in one");
    require(ultrareader::chooseCamera(mac, "FaceTime HD Camera") == 0u, "the preferred camera wins");
    require(ultrareader::chooseCamera(mac, "Unplugged Camera") == 1u, "a missing camera falls back");
    require(ultrareader::chooseCamera({"OBS Virtual Camera", "Integrated Camera"}, "") == 1u,
            "a virtual camera is the last choice");
    require(!ultrareader::chooseCamera({}, "").has_value(), "no camera, no choice");
    require(ultrareader::uniqueCameraNames({"Webcam", "Webcam"}) == Names{"Webcam", "Webcam (2)"},
            "cameras of one model can be told apart");

    require(ultrareader::chooseCameraFormat({{1920, 1080, 30}, {640, 480, 30}, {640, 480, 15}}) == 1u,
            "a small and fast format is enough");
    require(ultrareader::chooseCameraFormat({{1920, 1080, 30}, {1280, 720, 30}, {320, 180, 30}}) == 1u,
            "a wide camera keeps its shape and enough detail");
    require(ultrareader::chooseCameraFormat({{640, 480, 5}, {1280, 720, 30}}) == 1u, "speed comes first");
}

void testRecorder(const std::filesystem::path &directory) {
    require(ultrareader::shellQuoted("a'b c") == "'a'\\''b c'", "a path cannot leave its quotes");
    if (ultrareader::findFfmpeg().empty()) {
        std::cout << "No ffmpeg: the recorder is not tested\n";
        return;
    }
    const auto recordings = directory / "it's a recording";
    std::filesystem::remove_all(recordings);
    ultrareader::VideoFrame image;
    image.width = 65;
    image.height = 48;
    image.rgb.assign(65 * 48 * 3, 90);
    std::filesystem::path video;
    {
        ultrareader::GestureRecorder recorder(recordings, image.width, image.height);
        for (int i = 0; i < 40; ++i) {
            ultrareader::RecordedFrame frame;
            frame.time = i / 30.0;
            frame.label = "next-pinch 1";
            if (i == 20)
                frame.output.event = GestureEvent::NextPage;
            recorder.write(image, frame);
        }
        require(recorder.error().empty(), "Recording should work: " + recorder.error());
        image.width = 64;
        require(!recorder.fits(image), "a frame of another size needs a new video");
        video = recorder.video();
    }
    require(std::filesystem::file_size(video) > 500, "The video should hold the images");
    std::ifstream table(std::filesystem::path(video).replace_extension(".csv"));
    int lines = 0;
    int turns = 0;
    for (std::string line; std::getline(table, line); ++lines)
        turns += line.find(",next-pinch 1,1,63,1,") != std::string::npos;
    require(lines == 41 && turns == 1, "The table should have a line for each frame");
    require((std::filesystem::status(recordings).permissions() & std::filesystem::perms::others_all)
                == std::filesystem::perms::none, "Nobody else should see the recordings");
    std::filesystem::remove_all(recordings);
}

int main(int argc, char **argv) {
    if (argc != 3) {
        std::cerr << "usage: ultrareader_tests SOURCE_DIR BUILD_DIR\n";
        return 2;
    }
    try {
        const std::filesystem::path root = argv[1];
        testHandPoses();
        testHolds();
        testDoublePinch();
        testPinchDrag();
        testContinuousPoses();
        testCameraChoice();
        testFrameRotation();
        testScreenTurn();
        testGestureModel(root);
        testRecorder(argv[2]);
        std::cout << "Gesture tracking, recorder and ONNX model tests passed\n";
        return 0;
    } catch (const std::exception &error) {
        std::cerr << "TEST FAILED: " << error.what() << '\n';
        return 1;
    }
}
