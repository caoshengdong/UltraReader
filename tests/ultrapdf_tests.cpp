#include "frame_rotation.h"
#include "gesture_engine.h"
#include "gesture_setup.h"
#include "gesture_tracker.h"
#include "hand_pose.h"
#include "page_layout.h"
#include "pdf_document.h"
#include "render_worker.h"

#include <algorithm>
#include <array>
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

using ultrapdf::GestureEvent;
using ultrapdf::GestureMode;
using ultrapdf::GestureOutput;
using ultrapdf::GestureSource;
using ultrapdf::GestureTracker;
using ultrapdf::HandLandmarks;
using ultrapdf::HandObservation;
using ultrapdf::HandPose;

struct Pinch {
    float index = 10.0f;
    float middle = 10.0f;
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
    observation.indexPinch = pinch.index;
    observation.middlePinch = pinch.middle;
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

    // Moves the hand from its position to (x, y) over the given time.
    void play(HandPose pose, double seconds, Pinch pinch = {}, float x = 0.5f, float y = 0.5f) {
        const int frames = std::max(1, static_cast<int>(seconds * 30.0 + 0.5));
        const float startX = x_, startY = y_;
        for (int i = 1; i <= frames; ++i) {
            x_ = startX + (x - startX) * i / frames;
            y_ = startY + (y - startY) * i / frames;
            step(hand(pose, now, x_, y_, pinch));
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

void testPdf(const std::filesystem::path &root) {
    ultrapdf::PdfDocument document;
    std::string error;
    require(document.open(root / "tests/data/two-pages.pdf", error), error);
    require(document.pageCount() == 2, "PDF should contain two pages");
    require(document.pageSizes().size() == 2, "PDF should expose both page sizes");
    const auto portrait = document.render(0, 400, 700, 0, 1.0f, 1.0f, error);
    require(!portrait.bgra.empty(), error);
    require(portrait.height > portrait.width, "Portrait page should be taller than wide");
    const auto landscape = document.render(0, 400, 700, 90, 1.0f, 1.0f, error);
    require(!landscape.bgra.empty(), error);
    require(landscape.width > landscape.height, "Rotated page should be wider than tall");
    const auto second = document.render(1, 400, 700, 0, 1.0f, 1.0f, error);
    require(!second.bgra.empty(), "Second page should render");
    require(second.bgra != portrait.bgra, "Pages should have different content");
    require(!document.open(root / "tests/data/missing.pdf", error), "Missing PDF should fail");
    require(!error.empty(), "Missing PDF should explain the error");
}

void testRenderWorker(const std::filesystem::path &root) {
    ultrapdf::RenderWorker worker;
    ultrapdf::RenderRequest metadata;
    metadata.path = root / "tests/data/two-pages.pdf";
    metadata.generation = 42;
    metadata.metadataOnly = true;
    worker.submit(metadata);

    bool loaded = false;
    int renderedPages = 0;
    for (int attempt = 0; attempt < 150 && (!loaded || renderedPages < 2); ++attempt) {
        for (auto &result : worker.takeResults()) {
            require(result.error.empty(), result.error);
            if (result.request.metadataOnly) {
                loaded = true;
                require(result.pageCount == 2, "Worker should return the page count");
                require(result.pageSizes.size() == 2, "Worker should return page dimensions");
                ultrapdf::RenderRequest page = metadata;
                page.metadataOnly = false;
                page.rotation = 90;
                page.page = 0;
                worker.submit(page);
                page.page = 1;
                worker.submit(page);
            } else {
                require(result.image.width > result.image.height, "Worker should rotate pages");
                ++renderedPages;
            }
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(20));
    }
    require(loaded, "Worker should load document metadata");
    require(renderedPages == 2, "Worker should render multiple pages for continuous scrolling");
}

void testPageLayout() {
    const std::vector<ultrapdf::PageSize> sizes{{400, 600}, {400, 600}};
    const auto layout = ultrapdf::computePageLayout(sizes, 0, 800, 700, 1.0f,
                                                     ultrapdf::FitMode::Page);
    require(layout.pages.size() == 2, "Continuous layout should contain every page");
    require(layout.pages[1].y > layout.pages[0].y + layout.pages[0].height,
            "Continuous pages should be separated by a gap");
    require(ultrapdf::pageAtPosition(layout, layout.pages[1].y + 10) == 1,
            "Scroll position should select the second page");
    const auto rotated = ultrapdf::computePageLayout(sizes, 90, 800, 700, 1.0f,
                                                      ultrapdf::FitMode::Width);
    require(rotated.pages[0].width > rotated.pages[0].height,
            "Layout should rotate page dimensions");
}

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
    single.tap(indexPinch);
    single.play(HandPose::Neutral, 0.8);
    single.tap(indexPinch);
    single.play(HandPose::Neutral, 0.8);
    require(single.events.empty(), "Two separate pinches are not a double pinch");

    Player mixed;
    mixed.tap(indexPinch);
    mixed.tap(middlePinch);
    mixed.play(HandPose::Neutral, 0.8);
    require(mixed.events.empty(), "Pinches with different fingers are not a double pinch");

    Player slow;
    slow.play(HandPose::Neutral, 0.7, indexPinch);
    slow.tap(indexPinch);
    slow.play(HandPose::Neutral, 0.8);
    require(slow.events.empty(), "A long pinch is not a tap");
}

void testPinchDrag() {
    // The palm is a quarter of the frame height, so 0.3 of a 4:3 frame's width is 1.6 palms.
    Player next;
    next.play(HandPose::Neutral, 0.2);
    next.play(HandPose::Neutral, 0.5, indexPinch, 0.2f);
    require(next.last.mode == GestureMode::Turning && next.last.turnProgress >= 1.0f,
            "Pulling a pinched page to the left should show the next page coming");
    require(next.events.empty(), "The page should turn when the fingers open");
    next.play(HandPose::OpenPalm, 1.5, {}, 0.2f);
    require(next.events.size() == 1 && next.events[0].event == GestureEvent::NextPage &&
                next.events[0].source == GestureSource::Drag,
            "Letting go of a pulled page should turn it once");

    Player previous;
    previous.play(HandPose::Neutral, 0.2);
    previous.play(HandPose::Neutral, 0.5, indexPinch, 0.8f);
    previous.play(HandPose::Neutral, 0.2, {}, 0.8f);
    require(previous.events.size() == 1 && previous.events[0].event == GestureEvent::PreviousPage,
            "Pulling a page to the right should go back");

    Player undecided;
    undecided.play(HandPose::Neutral, 0.2);
    undecided.play(HandPose::Neutral, 0.4, indexPinch, 0.4f);
    require(undecided.farthestTurn > 0.2f, "A small pull should already move the page");
    undecided.play(HandPose::Neutral, 0.4, indexPinch, 0.5f);
    undecided.play(HandPose::Neutral, 0.3);
    require(undecided.events.empty(), "Putting a page back should not turn it");

    Player lost;
    lost.play(HandPose::Neutral, 0.2);
    lost.play(HandPose::Neutral, 0.5, indexPinch, 0.2f);
    lost.hide(0.5);
    require(lost.events.empty() && lost.last.turnProgress == 0.0f,
            "Losing the hand should put the page back");

    Player scroll;
    scroll.play(HandPose::Neutral, 0.2);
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
    constexpr std::array<ultrapdf::HandPoint, 4> knuckles{{{-0.35f, -0.95f}, {-0.1f, -1.0f},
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

    for (const float angle : {0.0f, 1.5708f, 3.1416f, -1.5708f, 0.5f}) {
        for (const float scale : {30.0f, 150.0f}) {
            const auto analyze = [&](const HandLandmarks &points) {
                return ultrapdf::analyzeHand(turned(points, angle, scale));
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
            require(analyze(middle).middlePinch < 0.2f && analyze(middle).indexPinch > 0.25f, "Middle pinch");
        }
    }
}

void testGestureSetup() {
    ultrapdf::GestureSetup setup;
    setup.start(0.0);
    require(setup.update(false, ultrapdf::GestureEvent::None, 0.2) == ultrapdf::GestureSetupStep::PositionHand,
            "Setup should wait for a visible hand");
    setup.update(true, ultrapdf::GestureEvent::None, 0.3);
    require(setup.holdProgress(0.7) > 0.0f && setup.holdProgress(0.7) < 1.0f,
            "Setup should show hand-hold progress");
    require(setup.update(true, ultrapdf::GestureEvent::None, 1.2) == ultrapdf::GestureSetupStep::SwipeUp,
            "A stable hand should advance to the upward swipe test");
    require(setup.update(true, ultrapdf::GestureEvent::PreviousPage, 1.5) == ultrapdf::GestureSetupStep::SwipeUp,
            "The wrong direction should not complete setup");
    require(setup.update(true, ultrapdf::GestureEvent::NextPage, 1.8) == ultrapdf::GestureSetupStep::SwipeDown,
            "An upward swipe should advance to the downward test");
    require(setup.update(true, ultrapdf::GestureEvent::PreviousPage, 2.8) == ultrapdf::GestureSetupStep::Complete,
            "A downward swipe should complete setup");
}
void testFrameRotation() {
    ultrapdf::VideoFrame frame;
    frame.width = 2;
    frame.height = 2;
    frame.rgb = {1, 0, 0, 2, 0, 0, 3, 0, 0, 4, 0, 0};
    const auto rotated = ultrapdf::rotateFrame(frame, 90);
    require((rotated.rgb == std::vector<std::uint8_t>{3, 0, 0, 1, 0, 0, 4, 0, 0, 2, 0, 0}),
            "Clockwise rotation must move the bottom-left pixel to the top-left");
    const auto restored = ultrapdf::rotateFrame(rotated, 270);
    require(restored.rgb == frame.rgb, "Opposite rotations must restore the original frame");
}

void testGestureModel(const std::filesystem::path &root) {
    ultrapdf::GestureEngine engine(root / "third_party/models/palm_detection.onnx",
                                   root / "third_party/models/hand_landmark.onnx",
                                   root / "third_party/models/keypoint_classifier.onnx");
    require(engine.available(), engine.error());
    ultrapdf::VideoFrame blank;
    blank.width = 64;
    blank.height = 64;
    blank.rgb.assign(64 * 64 * 3, 0);
    engine.process(blank, 1.0);
    require(engine.error().empty(), engine.error());

    ultrapdf::VideoFrame handImage;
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
        const auto turnedImage = ultrapdf::rotateFrame(handImage, degrees);
        check(engine.process(turnedImage, 3.0), "Turned by " + std::to_string(degrees));
        check(engine.process(turnedImage, 3.03), "Followed, turned by " + std::to_string(degrees));
    }

    require(!engine.process(blank, 4.0).has_value(), "A hand that left should not be reported");
    require(engine.error().empty(), engine.error());
}

} // namespace

int main(int argc, char **argv) {
    if (argc != 3) {
        std::cerr << "usage: ultrapdf_tests SOURCE_DIR BUILD_DIR\n";
        return 2;
    }
    try {
        const std::filesystem::path root = argv[1];
        testPdf(root);
        testRenderWorker(root);
        testPageLayout();
        testHandPoses();
        testHolds();
        testDoublePinch();
        testPinchDrag();
        testContinuousPoses();
        testGestureSetup();
        testFrameRotation();
        testGestureModel(root);
        std::cout << "PDF, render worker, gesture tracking, and ONNX model tests passed\n";
        return 0;
    } catch (const std::exception &error) {
        std::cerr << "TEST FAILED: " << error.what() << '\n';
        return 1;
    }
}
