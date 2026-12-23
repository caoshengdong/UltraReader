#include "frame_rotation.h"

#include <algorithm>

namespace ultrapdf {

VideoFrame rotateFrame(const VideoFrame &input, int degrees) {
    const int rotation = ((degrees % 360) + 360) % 360;
    if (rotation == 0)
        return input;
    VideoFrame output;
    output.width = rotation == 180 ? input.width : input.height;
    output.height = rotation == 180 ? input.height : input.width;
    output.rgb.resize(input.rgb.size());
    for (int y = 0; y < output.height; ++y) {
        for (int x = 0; x < output.width; ++x) {
            int sourceX = x;
            int sourceY = y;
            if (rotation == 90) {
                sourceX = y;
                sourceY = output.width - 1 - x;
            } else if (rotation == 180) {
                sourceX = input.width - 1 - x;
                sourceY = input.height - 1 - y;
            } else if (rotation == 270) {
                sourceX = input.width - 1 - y;
                sourceY = x;
            }
            const auto *source = input.rgb.data() + (static_cast<std::size_t>(sourceY) * input.width + sourceX) * 3;
            auto *target = output.rgb.data() + (static_cast<std::size_t>(y) * output.width + x) * 3;
            std::copy_n(source, 3, target);
        }
    }
    return output;
}

std::pair<float, float> rotatePoint(float x, float y, int degrees) {
    const int rotation = ((degrees % 360) + 360) % 360;
    if (rotation == 90)
        return {y, 1.0f - x};
    if (rotation == 180)
        return {1.0f - x, 1.0f - y};
    if (rotation == 270)
        return {1.0f - y, x};
    return {x, y};
}

} // namespace ultrapdf
