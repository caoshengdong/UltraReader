#pragma once

#include <array>

namespace ultrareader {

struct HandPoint {
    float x = 0.0f;
    float y = 0.0f;
};

// The 21 MediaPipe hand landmarks. Both axes must use the same unit (pixels, for example).
using HandLandmarks = std::array<HandPoint, 21>;

enum class HandPose {
    Neutral,
    OpenPalm,
    Fist,
    Point,
    Victory,
};

struct HandFeatures {
    HandPose pose = HandPose::Neutral;
    // Thumb-to-fingertip distance divided by the palm size. A large value means "not pinching".
    float indexPinch = 10.0f;
    float middlePinch = 10.0f;
    // Wrist-to-knuckle length, in the unit of the landmarks.
    float palmSize = 0.0f;
};

// Classifies a hand from its landmarks alone. The result does not depend on hand rotation or size.
HandFeatures analyzeHand(const HandLandmarks &points);

// The fingers point up, give or take 65 degrees. Takes the landmarks as the frame shows them.
bool isRaised(const HandLandmarks &points);

} // namespace ultrareader
