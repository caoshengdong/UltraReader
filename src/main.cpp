#include "app.h"
#include "gesture_controller.h"
#include "pdf_document.h"

#include <chrono>
#include <cstdlib>
#include <filesystem>
#include <iostream>
#include <string>
#include <thread>

#include <SDL3/SDL_filesystem.h>
#include <SDL3/SDL_init.h>

#include <imgui.h>
#include <imgui_impl_sdl3.h>
#include <imgui_impl_sdlrenderer3.h>

namespace {

std::filesystem::path modelPath(const std::string &name) {
    const std::filesystem::path base = SDL_GetBasePath();
    const std::filesystem::path local = base / "models" / name;
    if (std::filesystem::exists(local))
        return local;
    return base.parent_path().parent_path() / "share" / "ultrapdf" / "models" / name;
}

int checkPdf(const std::filesystem::path &path) {
    ultrapdf::PdfDocument document;
    std::string error;
    if (!document.open(path, error)) {
        std::cerr << error << '\n';
        return 1;
    }
    const auto image = document.render(0, 800, 600, 90, 1.0f, 1.0f, error);
    if (image.bgra.empty()) {
        std::cerr << error << '\n';
        return 1;
    }
    std::cout << "{\"pages\":" << document.pageCount()
              << ",\"rotated_width\":" << image.width
              << ",\"rotated_height\":" << image.height << "}\n";
    return 0;
}

int cameraTest() {
    if (!SDL_Init(SDL_INIT_CAMERA)) {
        std::cerr << SDL_GetError() << '\n';
        return 1;
    }
    ultrapdf::GestureController gestures;
    gestures.start(modelPath("palm_detection.onnx"), modelPath("hand_landmark.onnx"));
    for (int second = 0; second < 6; ++second) {
        std::this_thread::sleep_for(std::chrono::seconds(1));
        const auto update = gestures.takeUpdate();
        std::cout << update.status << '\n';
        if (!gestures.running()) {
            gestures.stop();
            SDL_Quit();
            return 1;
        }
    }
    gestures.stop();
    SDL_Quit();
    return 0;
}

} // namespace

int main(int argc, char **argv) {
    SDL_SetAppMetadata("Ultra PDF Reader", "0.1.0", "ultrapdf");
    std::filesystem::path file;
    std::filesystem::path screenshot;
    if (const char *capture = std::getenv("OMARCHY_LOOK_SCREENSHOT"))
        screenshot = capture;

    for (int i = 1; i < argc; ++i) {
        const std::string argument = argv[i];
        if (argument == "--help") {
            std::cout << "用法: ultrapdf [文件.pdf] [--screenshot 截图.bmp]\n"
                         "      ultrapdf --check 文件.pdf\n"
                         "      ultrapdf --camera-test\n";
            return 0;
        }
        if (argument == "--version") {
            std::cout << "ultrapdf 0.1.0\n";
            return 0;
        }
        if (argument == "--check" && i + 1 < argc)
            return checkPdf(argv[++i]);
        if (argument == "--camera-test")
            return cameraTest();
        if (argument == "--screenshot" && i + 1 < argc) {
            screenshot = argv[++i];
        } else if (!argument.empty() && argument[0] != '-') {
            file = argument;
        } else {
            std::cerr << "未知或缺少参数: " << argument << '\n';
            return 2;
        }
    }

    if (!SDL_Init(SDL_INIT_VIDEO | SDL_INIT_CAMERA)) {
        std::cerr << SDL_GetError() << '\n';
        return 1;
    }
    SDL_Window *window = SDL_CreateWindow("Ultra PDF Reader", 1100, 780,
                                          SDL_WINDOW_RESIZABLE | SDL_WINDOW_HIGH_PIXEL_DENSITY);
    if (!window) {
        std::cerr << SDL_GetError() << '\n';
        SDL_Quit();
        return 1;
    }
    SDL_SetWindowMinimumSize(window, 720, 520);
    SDL_Renderer *renderer = SDL_CreateRenderer(window, nullptr);
    if (!renderer) {
        std::cerr << SDL_GetError() << '\n';
        SDL_DestroyWindow(window);
        SDL_Quit();
        return 1;
    }

    IMGUI_CHECKVERSION();
    ImGui::CreateContext();
    ImGui::GetIO().ConfigFlags |= ImGuiConfigFlags_NavEnableKeyboard;
    ImGui_ImplSDL3_InitForSDLRenderer(window, renderer);
    ImGui_ImplSDLRenderer3_Init(renderer);

    int result = 0;
    {
        ultrapdf::App app(window, renderer);
        result = app.run(file, screenshot);
    }

    ImGui_ImplSDLRenderer3_Shutdown();
    ImGui_ImplSDL3_Shutdown();
    ImGui::DestroyContext();
    SDL_DestroyRenderer(renderer);
    SDL_DestroyWindow(window);
    SDL_Quit();
    return result;
}
