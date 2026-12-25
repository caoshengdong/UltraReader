#pragma once

#include <cstdint>
#include <vector>

namespace ultrareader {

struct VideoFrame {
    int width = 0;
    int height = 0;
    std::vector<std::uint8_t> rgb;
};

} // namespace ultrareader
