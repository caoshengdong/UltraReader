#pragma once

#include "pdf_document.h"

#include <vector>

namespace ultrapdf {

enum class FitMode {
    Page,
    Width,
};

struct PageLayout {
    float x = 0;
    float y = 0;
    float width = 0;
    float height = 0;
};

struct DocumentLayout {
    std::vector<PageLayout> pages;
    float height = 0;
};

DocumentLayout computePageLayout(const std::vector<PageSize> &sizes, int rotation,
                                 float viewportWidth, float viewportHeight,
                                 float zoom, FitMode fitMode);

int pageAtPosition(const DocumentLayout &layout, float position);

} // namespace ultrapdf
