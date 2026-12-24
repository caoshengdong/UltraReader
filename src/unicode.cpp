#include "unicode.h"

#include <cstdint>

namespace ultrapdf {
namespace {

constexpr char32_t replacement = 0xfffd;

void append(std::string &result, char32_t c) {
    if (c < 0x80) {
        result.push_back(static_cast<char>(c));
    } else if (c < 0x800) {
        result.push_back(static_cast<char>(0xc0 | (c >> 6)));
        result.push_back(static_cast<char>(0x80 | (c & 0x3f)));
    } else if (c < 0x10000) {
        result.push_back(static_cast<char>(0xe0 | (c >> 12)));
        result.push_back(static_cast<char>(0x80 | ((c >> 6) & 0x3f)));
        result.push_back(static_cast<char>(0x80 | (c & 0x3f)));
    } else {
        result.push_back(static_cast<char>(0xf0 | (c >> 18)));
        result.push_back(static_cast<char>(0x80 | ((c >> 12) & 0x3f)));
        result.push_back(static_cast<char>(0x80 | ((c >> 6) & 0x3f)));
        result.push_back(static_cast<char>(0x80 | (c & 0x3f)));
    }
}

} // namespace

std::string toUtf8(std::u16string_view text) {
    std::string result;
    result.reserve(text.size());
    for (std::size_t i = 0; i < text.size(); ++i) {
        const char32_t c = text[i];
        if (c < 0xd800 || c > 0xdfff) {
            append(result, c);
        } else if (c < 0xdc00 && i + 1 < text.size() && text[i + 1] >= 0xdc00 && text[i + 1] <= 0xdfff) {
            append(result, 0x10000 + ((c - 0xd800) << 10) + (text[++i] - 0xdc00));
        } else {
            append(result, replacement);
        }
    }
    return result;
}

std::u16string toUtf16(std::string_view text) {
    std::u16string result;
    result.reserve(text.size());
    for (std::size_t i = 0; i < text.size();) {
        const auto lead = static_cast<std::uint8_t>(text[i++]);
        const int following = lead < 0x80 ? 0 : lead >= 0xf0 ? 3 : lead >= 0xe0 ? 2 : lead >= 0xc0 ? 1 : -1;
        char32_t c = following < 0 ? replacement : following == 0 ? lead : lead & (0x3f >> following);
        for (int k = 0; k < following; ++k) {
            if (i >= text.size() || (static_cast<std::uint8_t>(text[i]) & 0xc0) != 0x80) {
                c = replacement;
                break;
            }
            c = (c << 6) | (static_cast<std::uint8_t>(text[i++]) & 0x3f);
        }
        if (c > 0x10ffff || (c >= 0xd800 && c <= 0xdfff))
            c = replacement;
        if (c < 0x10000) {
            result.push_back(static_cast<char16_t>(c));
        } else {
            result.push_back(static_cast<char16_t>(0xd800 + ((c - 0x10000) >> 10)));
            result.push_back(static_cast<char16_t>(0xdc00 + ((c - 0x10000) & 0x3ff)));
        }
    }
    return result;
}

} // namespace ultrapdf
