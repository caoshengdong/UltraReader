#include "gesture_camera.h"

#include <algorithm>
#include <array>
#include <cctype>
#include <cmath>
#include <string_view>
#include <tuple>

namespace ultrareader {
namespace {

bool contains(const std::string &name, std::string_view part) {
    return std::search(name.begin(), name.end(), part.begin(), part.end(), [](char left, char right) {
               return std::tolower(static_cast<unsigned char>(left)) == right;
           }) != name.end();
}

// 0 for an external camera, 1 for a built-in one, 2 for one that rarely shows the reader's hand.
int automaticRank(const std::string &name) {
    constexpr std::array<std::string_view, 5> unlikely{"iphone", "ipad", "desk view", "virtual", "infrared"};
    constexpr std::array<std::string_view, 5> builtIn{"facetime", "built-in", "builtin", "integrated", "internal"};
    const auto matches = [&](std::string_view part) { return contains(name, part); };
    if (std::ranges::any_of(unlikely, matches))
        return 2;
    return std::ranges::any_of(builtIn, matches) ? 1 : 0;
}

} // namespace

std::vector<std::string> uniqueCameraNames(std::vector<std::string> names) {
    std::vector<std::string> unique;
    for (const auto &name : names) {
        std::string candidate = name;
        for (int number = 2; std::ranges::find(unique, candidate) != unique.end(); ++number)
            candidate = name + " (" + std::to_string(number) + ")";
        unique.push_back(std::move(candidate));
    }
    return unique;
}

std::optional<std::size_t> chooseCamera(const std::vector<std::string> &names, const std::string &preferred) {
    if (names.empty())
        return std::nullopt;
    if (const auto found = std::ranges::find(names, preferred); found != names.end())
        return found - names.begin();
    return std::ranges::min_element(names, {}, automaticRank) - names.begin();
}

std::optional<std::size_t> chooseCameraFormat(const std::vector<CameraFormat> &formats) {
    if (formats.empty())
        return std::nullopt;
    const auto cost = [](const CameraFormat &format) {
        const bool slow = format.framesPerSecond < 24.0;
        const bool small = format.width < 640 || format.height < 480;
        const long area = static_cast<long>(format.width) * format.height;
        // More than 30 images a second would only be thrown away.
        const double speed = std::abs(format.framesPerSecond - 30.0);
        return std::tuple(slow, small, small ? -area : area, speed);
    };
    return std::ranges::min_element(formats, {}, cost) - formats.begin();
}

} // namespace ultrareader
