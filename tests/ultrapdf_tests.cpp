#include "frame_rotation.h"
#include "gesture_engine.h"
#include "gesture_setup.h"
#include "gesture_tracker.h"
#include "page_layout.h"
#include "pdf_document.h"
#include "render_worker.h"

#include <chrono>
#include <filesystem>
#include <iostream>
#include <fstream>
#include <optional>
#include <stdexcept>
#include <string>
#include <thread>

namespace {

void require(bool condition, const std::string &message) {
    if (!condition)
        throw std::runtime_error(message);
}

ultrapdf::HandObservation hand(float y, double time, float x = 0.5f) {
    return {x, y, 0.95f, true, time, false};
}

ultrapdf::HandObservation fist(float y, double time, float x = 0.5f) {
    return {x, y, 0.95f, false, time, true};
}

ultrapdf::HandObservation otherHand(float y, double time) {
    return {0.5f, y, 0.95f, false, time, false};
}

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

void testGestureTracker() {
    ultrapdf::GestureTracker tracker;
    require(tracker.update(hand(0.5f, 0.0)) == ultrapdf::GestureEvent::None,
            "An open palm needs a stable hold");
    require(tracker.update(hand(0.5f, 0.3)) == ultrapdf::GestureEvent::None,
            "A short open-palm hold should not turn a page");
    require(tracker.update(hand(0.5f, 0.6)) == ultrapdf::GestureEvent::NextPage,
            "Holding an open palm should go to the next page");
    require(tracker.update(hand(0.5f, 0.8)) == ultrapdf::GestureEvent::None,
            "Holding the same pose should not repeatedly turn pages");
    require(tracker.update(fist(0.5f, 1.0)) == ultrapdf::GestureEvent::None,
            "A different pose must rearm before the next gesture");
    require(tracker.update(fist(0.5f, 1.6)) == ultrapdf::GestureEvent::PreviousPage,
            "Holding a fist after rearming should go to the previous page");

    tracker.reset();
    require(tracker.update(fist(0.5f, 0.0)) == ultrapdf::GestureEvent::None,
            "A fist also needs a stable hold");
    require(tracker.update(fist(0.5f, 0.6)) == ultrapdf::GestureEvent::PreviousPage,
            "A stable fist should be recognized without any swipe");

    tracker.reset();
    for (int i = 0; i < 6; ++i)
        require(tracker.update(otherHand(0.5f, i * 0.2)) == ultrapdf::GestureEvent::None,
                "A neutral hand pose should never turn a page");

    tracker.reset();
    tracker.update(hand(0.5f, 0.0));
    tracker.update(hand(0.5f, 0.6));
    for (int i = 0; i < 5; ++i)
        tracker.update(std::nullopt);
    require(tracker.update(fist(0.5f, 1.0)) == ultrapdf::GestureEvent::None,
            "A fist immediately after removing the hand needs a full hold");
    require(tracker.update(fist(0.5f, 1.6)) == ultrapdf::GestureEvent::PreviousPage,
            "Removing the hand should rearm gesture recognition");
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
    const auto [x, y] = ultrapdf::rotatePoint(0.25f, 0.75f, 90);
    require(x == 0.75f && y == 0.75f, "Point rotation must use image coordinates");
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
    const auto observation = engine.process(handImage, 2.0);
    require(observation.has_value(), "A real open hand should pass palm and landmark models");
    require(observation->openPalm && observation->confidence > 0.5f,
            "The real hand should be classified as an open palm");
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
        testGestureTracker();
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
