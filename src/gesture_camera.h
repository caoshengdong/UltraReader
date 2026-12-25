#pragma once

#include <optional>
#include <string>
#include <vector>

namespace ultrareader {

struct CameraFormat {
    int width = 0;
    int height = 0;
    double framesPerSecond = 0.0;
};

// Gives cameras of the same model different names: "Camera", "Camera (2)".
std::vector<std::string> uniqueCameraNames(std::vector<std::string> names);

// The preferred camera when it is connected. Otherwise an external one, which the reader
// connected on purpose, before the one built into the computer.
std::optional<std::size_t> chooseCamera(const std::vector<std::string> &names, const std::string &preferred);

// The smallest format that is fast and detailed enough to follow fingers. Asking for a size the
// camera does not have would squeeze its image, and the hand in it.
std::optional<std::size_t> chooseCameraFormat(const std::vector<CameraFormat> &formats);

} // namespace ultrareader
