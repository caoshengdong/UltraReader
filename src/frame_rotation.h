#pragma once

#include "video_frame.h"

#include <utility>

namespace ultrapdf {

VideoFrame rotateFrame(const VideoFrame &input, int degrees);
std::pair<float, float> rotatePoint(float x, float y, int degrees);

} // namespace ultrapdf
