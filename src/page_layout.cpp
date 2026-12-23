#include "page_layout.h"

#include <algorithm>
#include <cmath>

namespace ultrapdf {

DocumentLayout computePageLayout(const std::vector<PageSize> &sizes, int rotation,
                                 float viewportWidth, float viewportHeight,
                                 float zoom, FitMode fitMode) {
    DocumentLayout layout;
    layout.pages.reserve(sizes.size());
    const bool sideways = rotation % 180 != 0;
    float y = 16.0f;
    for (const auto &size : sizes) {
        const float width = sideways ? size.height : size.width;
        const float height = sideways ? size.width : size.height;
        if (width <= 0 || height <= 0)
            continue;
        const float horizontalFit = std::max(64.0f, viewportWidth - 40.0f) / width;
        const float verticalFit = std::max(64.0f, viewportHeight - 32.0f) / height;
        const float scale = std::min(fitMode == FitMode::Width ? horizontalFit
                                                               : std::min(horizontalFit, verticalFit),
                                     16.0f) * zoom;
        PageLayout page;
        page.width = width * scale;
        page.height = height * scale;
        page.x = std::max(20.0f, (viewportWidth - page.width) / 2.0f);
        page.y = y;
        y += page.height + 16.0f;
        layout.pages.push_back(page);
    }
    layout.height = y;
    return layout;
}

int pageAtPosition(const DocumentLayout &layout, float position) {
    int nearest = 0;
    float bestDistance = 0.0f;
    for (std::size_t i = 0; i < layout.pages.size(); ++i) {
        const auto &page = layout.pages[i];
        const float center = page.y + page.height / 2.0f;
        const float distance = std::abs(center - position);
        if (i == 0 || distance < bestDistance) {
            nearest = static_cast<int>(i);
            bestDistance = distance;
        }
    }
    return nearest;
}

} // namespace ultrapdf
