#pragma once

#include "gesture_controller.h"
#include "gesture_setup.h"
#include "page_layout.h"
#include "render_worker.h"

#include <cstdint>
#include <filesystem>
#include <map>
#include <memory>
#include <string>

#include <SDL3/SDL_render.h>
#include <SDL3/SDL_video.h>

namespace ultrapdf {

class App {
public:
    App(SDL_Window *window, SDL_Renderer *renderer);
    ~App();

    int run(const std::filesystem::path &initialFile,
            const std::filesystem::path &screenshot);

private:
    struct PageTexture {
        SDL_Texture *texture = nullptr;
        int width = 0;
        int height = 0;
        std::uint64_t generation = 0;
        bool loading = false;
        bool failed = false;
    };

    void processEvent(const SDL_Event &event);
    void draw();
    void drawToolbar();
    void drawSidebar();
    void drawReader();
    void drawGestureStatus();
    void drawGestureSetup();
    void drawHelp();
    void openDialog();
    void openFile(const std::filesystem::path &path);
    void requestMetadata();
    void ensurePage(int page, bool thumbnail);
    void takeRenderResults();
    void takeGestureUpdate();
    void clearTextures();
    void invalidateRenders();
    void rebuildLayout();
    void nextPage();
    void previousPage();
    void goToPage(int page);
    void rotate(int degrees);
    void setZoom(float zoom);
    void setFitMode(FitMode mode);
    void toggleGestures();
    void openGestureSetup();
    void closeGestureSetup(bool enable);
    void setError(const std::string &error);
    std::filesystem::path modelPath(const std::string &name) const;

    SDL_Window *window_;
    SDL_Renderer *renderer_;
    SDL_Texture *previewTexture_ = nullptr;
    std::shared_ptr<VideoFrame> cameraPreview_;
    std::shared_ptr<VideoFrame> uploadedPreview_;
    RenderWorker worker_;
    GestureController gestures_;
    GestureSetup gestureSetup_;
    std::map<int, PageTexture> pages_;
    std::map<int, PageTexture> thumbnails_;
    std::vector<PageSize> pageSizes_;
    DocumentLayout layout_;
    std::filesystem::path filePath_;
    std::string documentTitle_ = "Ultra PDF Reader";
    std::string error_;
    std::string gestureStatus_ = "手势翻页已关闭";
    std::string lastGesture_;
    int currentPage_ = 0;
    int pageInput_ = 1;
    int pageCount_ = 0;
    int rotation_ = 0;
    int viewportWidth_ = 900;
    int viewportHeight_ = 650;
    float pixelRatio_ = 1.0f;
    float zoom_ = 1.0f;
    float sensitivity_ = 1.0f;
    float lastGestureAt_ = -100.0f;
    float smoothScrollTarget_ = -1.0f;
    FitMode fitMode_ = FitMode::Page;
    bool loading_ = false;
    bool running_ = true;
    bool fullscreen_ = false;
    bool showHelp_ = false;
    bool showSidebar_ = true;
    bool gestureEnabled_ = false;
    bool gestureSetupOpen_ = false;
    bool handVisible_ = false;
    float handX_ = 0.5f;
    float handY_ = 0.5f;
    int previewWidth_ = 0;
    int previewHeight_ = 0;
    std::uint64_t generation_ = 0;
};

} // namespace ultrapdf
