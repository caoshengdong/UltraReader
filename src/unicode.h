#pragma once

#include <string>
#include <string_view>

namespace ultrapdf {

// Broken input becomes U+FFFD: text in a PDF can hold anything.
std::string toUtf8(std::u16string_view text);
std::u16string toUtf16(std::string_view text);

} // namespace ultrapdf
