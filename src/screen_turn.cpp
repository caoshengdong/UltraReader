#include "screen_turn.h"

#if defined(__APPLE__)
#include <CoreGraphics/CoreGraphics.h>
#include <cmath>
#endif

namespace ultrareader {

#if defined(__APPLE__)

int systemScreenTurn(double x, double y) {
    CGDirectDisplayID display = kCGNullDirectDisplay;
    uint32_t count = 0;
    if (CGGetDisplaysWithPoint(CGPointMake(x, y), 1, &display, &count) != kCGErrorSuccess || count == 0)
        display = CGMainDisplayID();
    // Core Graphics tells how far the panel is turned clockwise: at 90 its top is on the right.
    // The picture on it is then turned the other way.
    const int panel = static_cast<int>(std::lround(CGDisplayRotation(display)));
    return ((360 - panel) % 360 + 360) % 360 / 90 * 90;
}

#else

// Wayland and X11 tell it in ways whose direction is not settled here yet.
int systemScreenTurn(double, double) {
    return 0;
}

#endif

} // namespace ultrareader
