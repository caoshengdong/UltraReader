#include "hand_pose.h"

#include <algorithm>
#include <cmath>

namespace ultrareader {
namespace {

float distance(const HandPoint &a, const HandPoint &b) {
    return std::hypot(a.x - b.x, a.y - b.y);
}

// A finger is extended when it is straight at its middle joint and its tip is the farthest point
// from the wrist.
bool extended(const HandLandmarks &p, int mcp, int pip, int tip) {
    const HandPoint lower{p[pip].x - p[mcp].x, p[pip].y - p[mcp].y};
    const HandPoint upper{p[tip].x - p[pip].x, p[tip].y - p[pip].y};
    const float lengths = std::hypot(lower.x, lower.y) * std::hypot(upper.x, upper.y);
    if (lengths <= 0.0f)
        return false;
    const float straightness = (lower.x * upper.x + lower.y * upper.y) / lengths;
    return straightness > 0.6f && distance(p[tip], p[0]) > distance(p[pip], p[0]) * 1.1f;
}

// A folded fingertip comes back to its knuckle. A pinching fingertip stays in front of it.
bool reachesOut(const HandLandmarks &p, int mcp, int tip) {
    return distance(p[tip], p[0]) > distance(p[mcp], p[0]) * 1.2f;
}

} // namespace

HandFeatures analyzeHand(const HandLandmarks &p) {
    HandFeatures features;
    // The palm looks narrower when it turns and shorter when it tilts. Take the least affected side.
    features.palmSize = std::max({distance(p[0], p[9]), distance(p[0], p[5]),
                                  distance(p[5], p[17]) * 1.25f});
    if (features.palmSize <= 0.0f)
        return features;

    const bool index = extended(p, 5, 6, 8);
    const bool middle = extended(p, 9, 10, 12);
    const bool ring = extended(p, 13, 14, 16);
    const bool pinky = extended(p, 17, 18, 20);
    const bool thumb = distance(p[4], p[17]) > distance(p[3], p[17]) * 1.05f &&
                       distance(p[4], p[5]) > features.palmSize * 0.35f;
    const bool indexOut = reachesOut(p, 5, 8);
    const bool middleOut = reachesOut(p, 9, 12);
    const bool anyOut = indexOut || middleOut || reachesOut(p, 13, 16) || reachesOut(p, 17, 20);

    if (index && middle && ring && (pinky || thumb))
        features.pose = HandPose::OpenPalm;
    else if (index && middle && !ring && !pinky)
        features.pose = HandPose::Victory;
    else if (index && !middle && !ring && !pinky)
        features.pose = HandPose::Point;
    else if (!anyOut)
        features.pose = HandPose::Fist;

    // The thumb also rests on folded fingers in a fist, a pointing hand and a victory sign.
    if (indexOut && features.pose != HandPose::Victory)
        features.indexPinch = distance(p[4], p[8]) / features.palmSize;
    // Pinching with the middle finger often leaves the index finger straight, which looks like pointing.
    if (middleOut && features.pose != HandPose::Victory)
        features.middlePinch = distance(p[4], p[12]) / features.palmSize;
    return features;
}

bool isRaised(const HandLandmarks &p) {
    return p[0].y - p[9].y > 0.42f * distance(p[0], p[9]);
}

} // namespace ultrareader
