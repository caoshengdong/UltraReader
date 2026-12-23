#include "app.h"

#include <algorithm>
#include <cmath>
#include <cstdlib>

#include <SDL3/SDL_dialog.h>
#include <SDL3/SDL_error.h>
#include <SDL3/SDL_events.h>
#include <SDL3/SDL_filesystem.h>
#include <SDL3/SDL_init.h>
#include <SDL3/SDL_keyboard.h>
#include <SDL3/SDL_surface.h>
#include <SDL3/SDL_timer.h>

#include <imgui.h>
#include <imgui_impl_sdl3.h>
#include <imgui_impl_sdlrenderer3.h>

namespace ultrapdf {
namespace {

void SDLCALL fileSelected(void *, const char *const *filelist, int) {
    if (!filelist || !filelist[0])
        return;
    SDL_Event event{};
    event.type = SDL_EVENT_USER;
    event.user.code = 0;
    event.user.data1 = SDL_strdup(filelist[0]);
    SDL_PushEvent(&event);
}

ImVec4 accentColor() {
    return ImVec4(0.55f, 0.75f, 1.0f, 1.0f);
}

ImTextureRef textureRef(SDL_Texture *texture) {
    return ImTextureRef(reinterpret_cast<ImTextureID>(texture));
}

} // namespace

App::App(SDL_Window *window, SDL_Renderer *renderer) : window_(window), renderer_(renderer) {
    ImGuiIO &io = ImGui::GetIO();
    const char *fonts[]{
        "/usr/share/fonts/TTF/MapleMono-NF-CN-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    };
    for (const char *font : fonts) {
        if (io.Fonts->AddFontFromFileTTF(font, 17.0f, nullptr,
                                         io.Fonts->GetGlyphRangesChineseSimplifiedCommon()))
            break;
    }

    ImGuiStyle &style = ImGui::GetStyle();
    style.WindowRounding = 0.0f;
    style.ChildRounding = 0.0f;
    style.FrameRounding = 4.0f;
    style.PopupRounding = 6.0f;
    style.WindowBorderSize = 0.0f;
    style.FramePadding = ImVec2(8, 5);
    style.ItemSpacing = ImVec2(6, 6);
    style.ScrollbarSize = 12.0f;
    style.Colors[ImGuiCol_WindowBg] = ImVec4(0.16f, 0.17f, 0.18f, 1.0f);
    style.Colors[ImGuiCol_ChildBg] = ImVec4(0.16f, 0.17f, 0.18f, 1.0f);
    style.Colors[ImGuiCol_Text] = ImVec4(0.93f, 0.93f, 0.92f, 1.0f);
    style.Colors[ImGuiCol_Button] = ImVec4(0, 0, 0, 0);
    style.Colors[ImGuiCol_ButtonHovered] = ImVec4(1, 1, 1, 0.09f);
    style.Colors[ImGuiCol_ButtonActive] = ImVec4(1, 1, 1, 0.16f);
    style.Colors[ImGuiCol_FrameBg] = ImVec4(0.07f, 0.075f, 0.08f, 0.75f);
    style.Colors[ImGuiCol_CheckMark] = accentColor();
    style.Colors[ImGuiCol_SliderGrab] = accentColor();
    style.Colors[ImGuiCol_SliderGrabActive] = accentColor();
    style.Colors[ImGuiCol_HeaderHovered] = ImVec4(1, 1, 1, 0.09f);
}

App::~App() {
    gestures_.stop();
    clearTextures();
    if (previewTexture_)
        SDL_DestroyTexture(previewTexture_);
}

std::filesystem::path App::modelPath(const std::string &name) const {
    const std::filesystem::path base = SDL_GetBasePath();
    const std::filesystem::path local = base / "models" / name;
    if (std::filesystem::exists(local))
        return local;
    return base.parent_path().parent_path() / "share" / "ultrapdf" / "models" / name;
}

void App::clearTextures() {
    for (auto &[_, page] : pages_)
        if (page.texture)
            SDL_DestroyTexture(page.texture);
    for (auto &[_, page] : thumbnails_)
        if (page.texture)
            SDL_DestroyTexture(page.texture);
    pages_.clear();
    thumbnails_.clear();
}

void App::invalidateRenders() {
    clearTextures();
    ++generation_;
}

void App::openDialog() {
    static const SDL_DialogFileFilter filters[]{
        {"PDF 文档", "pdf"},
        {"所有文件", "*"},
    };
    SDL_ShowOpenFileDialog(fileSelected, this, window_, filters, 2, nullptr, false);
}

void App::openFile(const std::filesystem::path &path) {
    filePath_ = path;
    documentTitle_ = path.filename().string();
    currentPage_ = 0;
    pageInput_ = 1;
    pageCount_ = 0;
    pageSizes_.clear();
    layout_ = {};
    error_.clear();
    smoothScrollTarget_ = -1.0f;
    invalidateRenders();
    requestMetadata();
}

void App::requestMetadata() {
    RenderRequest request;
    request.path = filePath_;
    request.generation = generation_;
    request.metadataOnly = true;
    loading_ = true;
    worker_.submit(std::move(request));
}

void App::rebuildLayout() {
    layout_ = computePageLayout(pageSizes_, rotation_, static_cast<float>(viewportWidth_),
                                static_cast<float>(viewportHeight_), zoom_, fitMode_);
}

void App::ensurePage(int page, bool thumbnail) {
    if (page < 0 || page >= pageCount_)
        return;
    auto &cache = thumbnail ? thumbnails_ : pages_;
    auto &entry = cache[page];
    if (entry.generation == generation_ && (entry.texture || entry.loading || entry.failed))
        return;
    if (entry.texture) {
        SDL_DestroyTexture(entry.texture);
        entry.texture = nullptr;
    }
    entry = {};
    entry.generation = generation_;
    entry.loading = true;

    RenderRequest request;
    request.path = filePath_;
    request.page = page;
    request.rotation = rotation_;
    request.generation = generation_;
    request.thumbnail = thumbnail;
    if (thumbnail) {
        request.viewportWidth = 108;
        request.viewportHeight = 140;
    } else {
        const auto &pageLayout = layout_.pages.at(page);
        request.viewportWidth = std::max(1, static_cast<int>(std::ceil(pageLayout.width)));
        request.viewportHeight = std::max(1, static_cast<int>(std::ceil(pageLayout.height)));
        request.pixelRatio = pixelRatio_;
    }
    worker_.submit(std::move(request));
}

void App::takeRenderResults() {
    for (auto &result : worker_.takeResults()) {
        if (result.request.metadataOnly) {
            if (result.request.path != filePath_)
                continue;
            loading_ = false;
            if (!result.error.empty()) {
                setError(result.error);
                continue;
            }
            error_.clear();
            pageCount_ = result.pageCount;
            pageSizes_ = std::move(result.pageSizes);
            documentTitle_ = result.title;
            rebuildLayout();
            const std::string title = documentTitle_ + " — Ultra PDF Reader";
            SDL_SetWindowTitle(window_, title.c_str());
            continue;
        }
        if (result.request.generation != generation_)
            continue;

        auto &cache = result.request.thumbnail ? thumbnails_ : pages_;
        auto &entry = cache[result.request.page];
        entry.generation = result.request.generation;
        entry.loading = false;
        if (!result.error.empty()) {
            entry.failed = true;
            continue;
        }
        entry.failed = false;
        entry.width = result.image.width;
        entry.height = result.image.height;
        entry.texture = SDL_CreateTexture(renderer_, SDL_PIXELFORMAT_BGRA32,
                                          SDL_TEXTUREACCESS_STATIC, entry.width, entry.height);
        if (!entry.texture || !SDL_UpdateTexture(entry.texture, nullptr, result.image.bgra.data(),
                                                 entry.width * 4)) {
            entry.failed = true;
            if (entry.texture) {
                SDL_DestroyTexture(entry.texture);
                entry.texture = nullptr;
            }
        }
    }
}

void App::takeGestureUpdate() {
    GestureUpdate update = gestures_.takeUpdate();
    gestureStatus_ = update.status;
    handVisible_ = update.handVisible;
    handX_ = update.handX;
    handY_ = update.handY;
    if (update.preview)
        cameraPreview_ = std::move(update.preview);

    const double now = SDL_GetTicks() / 1000.0;
    if (gestureSetupOpen_) {
        const auto previousStep = gestureSetup_.step();
        const auto step = gestureSetup_.update(update.handVisible,
                                               update.event.value_or(GestureEvent::None), now);
        if (step != previousStep)
            gestures_.resetTracking();
        return;
    }
    if (!gestureEnabled_)
        return;
    if (update.event == GestureEvent::NextPage) {
        lastGesture_ = "向上挥 → 下一页";
        lastGestureAt_ = now;
        nextPage();
    } else if (update.event == GestureEvent::PreviousPage) {
        lastGesture_ = "向下挥 → 上一页";
        lastGestureAt_ = now;
        previousPage();
    }
}

void App::nextPage() {
    goToPage(currentPage_ + 1);
}

void App::previousPage() {
    goToPage(currentPage_ - 1);
}

void App::goToPage(int page) {
    if (pageCount_ <= 0 || layout_.pages.empty())
        return;
    currentPage_ = std::clamp(page, 0, pageCount_ - 1);
    pageInput_ = currentPage_ + 1;
    smoothScrollTarget_ = std::max(0.0f, layout_.pages[currentPage_].y - 8.0f);
}

void App::rotate(int degrees) {
    rotation_ = (rotation_ + degrees + 360) % 360;
    rebuildLayout();
    invalidateRenders();
    if (!layout_.pages.empty())
        smoothScrollTarget_ = layout_.pages[currentPage_].y;
}

void App::setZoom(float zoom) {
    const float target = std::clamp(zoom, 0.5f, 4.0f);
    if (std::abs(target - zoom_) < 0.001f)
        return;
    zoom_ = target;
    rebuildLayout();
    invalidateRenders();
    if (!layout_.pages.empty())
        smoothScrollTarget_ = layout_.pages[currentPage_].y;
}

void App::setFitMode(FitMode mode) {
    if (fitMode_ == mode)
        return;
    fitMode_ = mode;
    zoom_ = 1.0f;
    rebuildLayout();
    invalidateRenders();
    if (!layout_.pages.empty())
        smoothScrollTarget_ = layout_.pages[currentPage_].y;
}

void App::toggleGestures() {
    if (gestureSetupOpen_) {
        closeGestureSetup(false);
    } else if (gestureEnabled_) {
        gestureEnabled_ = false;
        gestures_.stop();
        gestureStatus_ = "手势翻页已关闭";
        handVisible_ = false;
    } else {
        openGestureSetup();
    }
}

void App::openGestureSetup() {
    gestureEnabled_ = false;
    gestureSetupOpen_ = true;
    gestureSetup_.start(SDL_GetTicks() / 1000.0);
    gestures_.setSensitivity(sensitivity_);
    gestures_.setPreviewEnabled(true);
    gestures_.start(modelPath("palm_detection.onnx"), modelPath("hand_landmark.onnx"));
}

void App::closeGestureSetup(bool enable) {
    gestureSetupOpen_ = false;
    gestureEnabled_ = enable;
    cameraPreview_.reset();
    uploadedPreview_.reset();
    if (previewTexture_) {
        SDL_DestroyTexture(previewTexture_);
        previewTexture_ = nullptr;
    }
    gestures_.setPreviewEnabled(false);
    if (enable) {
        gestureStatus_ = "手势翻页已启用";
        gestures_.resetTracking();
    } else {
        gestures_.stop();
        gestureStatus_ = "手势翻页已关闭";
        handVisible_ = false;
    }
}

void App::setError(const std::string &error) {
    error_ = error;
    loading_ = false;
}

void App::processEvent(const SDL_Event &event) {
    ImGui_ImplSDL3_ProcessEvent(&event);
    if (event.type == SDL_EVENT_QUIT) {
        running_ = false;
        return;
    }
    if (event.type == SDL_EVENT_USER && event.user.code == 0) {
        const char *path = static_cast<const char *>(event.user.data1);
        if (path) {
            openFile(path);
            SDL_free(event.user.data1);
        }
        return;
    }
    if (event.type == SDL_EVENT_MOUSE_WHEEL) {
        smoothScrollTarget_ = -1.0f;
        if (SDL_GetModState() & SDL_KMOD_CTRL) {
            setZoom(zoom_ + event.wheel.y * 0.15f);
            return;
        }
    }
    if (event.type != SDL_EVENT_KEY_DOWN || event.key.repeat || ImGui::GetIO().WantTextInput)
        return;

    const SDL_Keymod modifiers = SDL_GetModState();
    const bool ctrl = modifiers & SDL_KMOD_CTRL;
    switch (event.key.key) {
    case SDLK_O:
        if (ctrl)
            openDialog();
        break;
    case SDLK_Q:
        running_ = false;
        break;
    case SDLK_F11:
        fullscreen_ = !fullscreen_;
        SDL_SetWindowFullscreen(window_, fullscreen_);
        break;
    case SDLK_R:
        rotate(modifiers & SDL_KMOD_SHIFT ? -90 : 90);
        break;
    case SDLK_F:
        setFitMode(fitMode_ == FitMode::Page ? FitMode::Width : FitMode::Page);
        break;
    case SDLK_RIGHT:
    case SDLK_DOWN:
    case SDLK_PAGEDOWN:
    case SDLK_SPACE:
        modifiers & SDL_KMOD_SHIFT ? previousPage() : nextPage();
        break;
    case SDLK_LEFT:
    case SDLK_UP:
    case SDLK_PAGEUP:
        previousPage();
        break;
    case SDLK_HOME:
        goToPage(0);
        break;
    case SDLK_END:
        goToPage(pageCount_ - 1);
        break;
    case SDLK_EQUALS:
    case SDLK_KP_PLUS:
        setZoom(zoom_ + 0.25f);
        break;
    case SDLK_MINUS:
    case SDLK_KP_MINUS:
        setZoom(zoom_ - 0.25f);
        break;
    case SDLK_0:
        setZoom(1.0f);
        break;
    case SDLK_G:
        toggleGestures();
        break;
    case SDLK_SLASH:
    case SDLK_F1:
        showHelp_ = true;
        break;
    case SDLK_ESCAPE:
        if (gestureSetupOpen_)
            closeGestureSetup(false);
        else
            showHelp_ = false;
        break;
    default:
        break;
    }
}

void App::drawToolbar() {
    ImGui::BeginChild("Toolbar", ImVec2(0, 56), ImGuiChildFlags_None,
                      ImGuiWindowFlags_NoScrollbar | ImGuiWindowFlags_NoScrollWithMouse);
    const float width = ImGui::GetWindowWidth();
    const bool compact = width < 920;
    if (ImGui::Button("☰##sidebar", ImVec2(36, 36)))
        showSidebar_ = !showSidebar_;
    if (ImGui::IsItemHovered())
        ImGui::SetTooltip("显示或隐藏缩略图");
    if (!compact) {
        ImGui::SameLine();
        ImGui::SetCursorPosX(54);
        ImGui::BeginChild("DocumentTitle", ImVec2(std::max(100.0f, width * 0.22f), 36),
                          ImGuiChildFlags_None, ImGuiWindowFlags_NoScrollbar);
        ImGui::SetCursorPosY(7);
        ImGui::TextUnformatted(documentTitle_.c_str());
        ImGui::EndChild();
    }

    ImGui::SameLine(compact ? 54.0f : std::max(width * 0.30f, 320.0f));
    ImGui::SetNextItemWidth(48);
    if (ImGui::InputInt("##page", &pageInput_, 0, 0,
                        ImGuiInputTextFlags_EnterReturnsTrue | ImGuiInputTextFlags_AutoSelectAll))
        goToPage(pageInput_ - 1);
    if (!ImGui::IsItemActive())
        pageInput_ = currentPage_ + 1;
    ImGui::SameLine();
    ImGui::Text("/ %d", pageCount_);
    ImGui::SameLine();
    ImGui::TextDisabled("│");
    ImGui::SameLine();
    if (ImGui::Button("−##zoomout", ImVec2(32, 32)))
        setZoom(zoom_ - 0.25f);
    ImGui::SameLine();
    ImGui::SetNextItemWidth(54);
    ImGui::Text("%d%%", static_cast<int>(zoom_ * 100));
    ImGui::SameLine();
    if (ImGui::Button("+##zoomin", ImVec2(32, 32)))
        setZoom(zoom_ + 0.25f);
    ImGui::SameLine();
    ImGui::TextDisabled("│");
    ImGui::SameLine();
    if (ImGui::Button(fitMode_ == FitMode::Page ? "整页##fit" : "页宽##fit", ImVec2(48, 32)))
        setFitMode(fitMode_ == FitMode::Page ? FitMode::Width : FitMode::Page);
    if (ImGui::IsItemHovered())
        ImGui::SetTooltip("在适应整页与适应页宽之间切换 (F)");
    ImGui::SameLine();
    if (ImGui::Button("旋转##rotate", ImVec2(46, 32)))
        rotate(90);
    if (ImGui::IsItemHovered())
        ImGui::SetTooltip("顺时针旋转 90° (R)");

    ImGui::SameLine(width - 154);
    if (ImGui::Button("打开##open", ImVec2(52, 32)))
        openDialog();
    ImGui::SameLine();
    if (gestureEnabled_ || gestureSetupOpen_)
        ImGui::PushStyleColor(ImGuiCol_Text, accentColor());
    if (ImGui::Button("手势##gestures", ImVec2(52, 32)))
        toggleGestures();
    if (gestureEnabled_ || gestureSetupOpen_)
        ImGui::PopStyleColor();
    ImGui::SameLine();
    if (ImGui::Button("...##more", ImVec2(32, 32)))
        ImGui::OpenPopup("MoreActions");
    if (ImGui::BeginPopup("MoreActions")) {
        ImGui::MenuItem("显示缩略图", nullptr, &showSidebar_);
        if (ImGui::MenuItem("适应整页", "F", fitMode_ == FitMode::Page))
            setFitMode(FitMode::Page);
        if (ImGui::MenuItem("适应页宽", "F", fitMode_ == FitMode::Width))
            setFitMode(FitMode::Width);
        ImGui::Separator();
        ImGui::SetNextItemWidth(180);
        if (ImGui::SliderFloat("手势灵敏度", &sensitivity_, 0.5f, 2.0f, "%.1f"))
            gestures_.setSensitivity(sensitivity_);
        if (ImGui::MenuItem("全屏", "F11")) {
            fullscreen_ = !fullscreen_;
            SDL_SetWindowFullscreen(window_, fullscreen_);
        }
        if (ImGui::MenuItem("键盘快捷键", "F1"))
            showHelp_ = true;
        ImGui::EndPopup();
    }
    ImGui::EndChild();
    if (loading_) {
        auto *drawList = ImGui::GetWindowDrawList();
        const ImVec2 origin = ImGui::GetWindowPos();
        drawList->AddRectFilled(ImVec2(origin.x, origin.y + 54),
                                ImVec2(origin.x + width, origin.y + 56),
                                ImGui::ColorConvertFloat4ToU32(accentColor()));
    }
}

void App::drawSidebar() {
    ImGui::PushStyleColor(ImGuiCol_ChildBg, ImVec4(0.14f, 0.15f, 0.16f, 1.0f));
    ImGui::BeginChild("Thumbnails", ImVec2(154, 0), ImGuiChildFlags_None);
    if (pageCount_ > 0) {
        const float rowHeight = 184.0f;
        const float scroll = ImGui::GetScrollY();
        const int first = std::max(0, static_cast<int>(scroll / rowHeight) - 1);
        const int last = std::min(pageCount_, static_cast<int>((scroll + ImGui::GetWindowHeight()) / rowHeight) + 2);
        for (int page = first; page < last; ++page) {
            ensurePage(page, true);
            ImGui::PushID(page);
            ImGui::SetCursorPos(ImVec2(23, 16 + page * rowHeight));
            auto &thumbnail = thumbnails_[page];
            bool clicked = false;
            if (thumbnail.texture && thumbnail.generation == generation_) {
                const float x = 23 + (108 - thumbnail.width) / 2.0f;
                const float y = 16 + page * rowHeight + (140 - thumbnail.height) / 2.0f;
                ImGui::SetCursorPos(ImVec2(x, y));
                const float alpha = page == currentPage_ ? 1.0f : 0.58f;
                clicked = ImGui::ImageButton("thumbnail", textureRef(thumbnail.texture),
                                             ImVec2(thumbnail.width, thumbnail.height),
                                             ImVec2(0, 0), ImVec2(1, 1), ImVec4(0, 0, 0, 0),
                                             ImVec4(1, 1, 1, alpha));
            } else {
                clicked = ImGui::Button("##loading", ImVec2(108, 140));
            }
            if (clicked)
                goToPage(page);
            if (page == currentPage_) {
                auto *drawList = ImGui::GetWindowDrawList();
                drawList->AddRect(ImGui::GetItemRectMin(), ImGui::GetItemRectMax(),
                                  ImGui::ColorConvertFloat4ToU32(accentColor()), 0, 0, 4.0f);
            }
            ImGui::SetCursorPos(ImVec2(0, 160 + page * rowHeight));
            ImGui::SetCursorPosX((154 - ImGui::CalcTextSize(std::to_string(page + 1).c_str()).x) / 2);
            ImGui::Text("%d", page + 1);
            ImGui::PopID();
        }
        ImGui::SetCursorPos(ImVec2(1, pageCount_ * rowHeight));
        ImGui::Dummy(ImVec2(1, 1));
    }
    ImGui::EndChild();
    ImGui::PopStyleColor();
}

void App::drawGestureStatus() {
    const float now = SDL_GetTicks() / 1000.0f;
    if (!gestureEnabled_ && now - lastGestureAt_ >= 2.0f)
        return;
    auto *drawList = ImGui::GetWindowDrawList();
    const ImVec2 origin = ImGui::GetWindowPos();
    const std::string text = !lastGesture_.empty() && now - lastGestureAt_ < 2.0f
                                 ? lastGesture_
                                 : gestureStatus_;
    const ImVec2 textSize = ImGui::CalcTextSize(text.c_str());
    const ImVec2 min(origin.x + 16, origin.y + ImGui::GetWindowHeight() - 42);
    const ImVec2 max(min.x + textSize.x + 20, min.y + 30);
    drawList->AddRectFilled(min, max, IM_COL32(25, 27, 29, 225), 6.0f);
    drawList->AddText(ImVec2(min.x + 10, min.y + 6),
                      handVisible_ ? ImGui::ColorConvertFloat4ToU32(accentColor()) : IM_COL32(210, 210, 210, 255),
                      text.c_str());
}

void App::drawReader() {
    ImGui::PushStyleColor(ImGuiCol_ChildBg, ImVec4(0.32f, 0.34f, 0.35f, 1.0f));
    ImGui::BeginChild("Reader", ImVec2(0, 0), ImGuiChildFlags_None,
                      ImGuiWindowFlags_HorizontalScrollbar);
    const ImVec2 available = ImGui::GetContentRegionAvail();
    const int newWidth = std::max(64, static_cast<int>(available.x));
    const int newHeight = std::max(64, static_cast<int>(available.y));
    const float newRatio = std::max(1.0f, SDL_GetWindowDisplayScale(window_));
    if ((std::abs(newWidth - viewportWidth_) > 2 || std::abs(newHeight - viewportHeight_) > 2 ||
         std::abs(newRatio - pixelRatio_) > 0.01f)) {
        viewportWidth_ = newWidth;
        viewportHeight_ = newHeight;
        pixelRatio_ = newRatio;
        rebuildLayout();
        invalidateRenders();
    }

    if (filePath_.empty()) {
        const char *message = "打开一个 PDF，开始阅读";
        const ImVec2 textSize = ImGui::CalcTextSize(message);
        ImGui::SetCursorPos(ImVec2((available.x - textSize.x) / 2, available.y * 0.40f));
        ImGui::TextUnformatted(message);
        ImGui::SetCursorPos(ImVec2((available.x - 132) / 2, available.y * 0.40f + 44));
        if (ImGui::Button("选择 PDF 文件", ImVec2(132, 38)))
            openDialog();
    } else if (!error_.empty() && layout_.pages.empty()) {
        ImGui::SetCursorPos(ImVec2(24, 40));
        ImGui::TextWrapped("%s", error_.c_str());
    } else if (layout_.pages.empty()) {
        const char *message = "正在打开 PDF…";
        ImGui::SetCursorPos(ImVec2((available.x - ImGui::CalcTextSize(message).x) / 2, available.y * 0.42f));
        ImGui::TextUnformatted(message);
    } else {
        if (smoothScrollTarget_ >= 0) {
            const float current = ImGui::GetScrollY();
            const float next = current + (smoothScrollTarget_ - current) * 0.28f;
            if (std::abs(smoothScrollTarget_ - next) < 1.0f) {
                ImGui::SetScrollY(smoothScrollTarget_);
                smoothScrollTarget_ = -1.0f;
            } else {
                ImGui::SetScrollY(next);
            }
        }

        const float scroll = ImGui::GetScrollY();
        const int nextPage = pageAtPosition(layout_, scroll + available.y * 0.4f);
        currentPage_ = std::clamp(nextPage, 0, pageCount_ - 1);

        loading_ = false;
        for (std::size_t i = 0; i < layout_.pages.size(); ++i) {
            const auto &pageLayout = layout_.pages[i];
            if (pageLayout.y + pageLayout.height < scroll - pageLayout.height ||
                pageLayout.y > scroll + available.y + pageLayout.height)
                continue;
            ensurePage(static_cast<int>(i), false);
            auto &page = pages_[i];
            loading_ = loading_ || page.loading;
            const float visibleTop = std::max(pageLayout.y, scroll);
            const float visibleBottom = std::min(pageLayout.y + pageLayout.height, scroll + available.y);
            const float visibleHeight = visibleBottom - visibleTop;
            if (visibleHeight <= 0)
                continue;
            ImGui::SetCursorPos(ImVec2(pageLayout.x, visibleTop));
            const ImVec2 screen = ImGui::GetCursorScreenPos();
            auto *drawList = ImGui::GetWindowDrawList();
            drawList->AddRectFilled(ImVec2(screen.x + 3, screen.y + 4),
                                    ImVec2(screen.x + pageLayout.width + 3, screen.y + visibleHeight + 4),
                                    IM_COL32(0, 0, 0, 45));
            if (page.texture && page.generation == generation_) {
                const float v0 = (visibleTop - pageLayout.y) / pageLayout.height;
                const float v1 = (visibleBottom - pageLayout.y) / pageLayout.height;
                ImGui::Image(textureRef(page.texture), ImVec2(pageLayout.width, visibleHeight),
                             ImVec2(0, v0), ImVec2(1, v1));
            } else {
                ImGui::Dummy(ImVec2(pageLayout.width, visibleHeight));
                drawList->AddRectFilled(screen, ImVec2(screen.x + pageLayout.width, screen.y + visibleHeight),
                                        IM_COL32(255, 255, 255, 255));
                const char *message = page.failed ? "页面渲染失败" : "正在渲染…";
                const ImVec2 textSize = ImGui::CalcTextSize(message);
                drawList->AddText(ImVec2(screen.x + (pageLayout.width - textSize.x) / 2,
                                         screen.y + (visibleHeight - textSize.y) / 2),
                                  IM_COL32(90, 90, 90, 255), message);
            }
        }
        ImGui::SetCursorPos(ImVec2(1, layout_.height));
        ImGui::Dummy(ImVec2(1, 1));
    }
    drawGestureStatus();
    ImGui::EndChild();
    ImGui::PopStyleColor();
}

void App::drawGestureSetup() {
    if (gestureSetupOpen_ && !ImGui::IsPopupOpen("设置空中翻页"))
        ImGui::OpenPopup("设置空中翻页");
    ImGui::SetNextWindowSize(ImVec2(820, 590), ImGuiCond_Always);
    if (!ImGui::BeginPopupModal("设置空中翻页", nullptr, ImGuiWindowFlags_NoResize))
        return;

    const auto step = gestureSetup_.step();
    ImGui::BeginChild("SetupInstructions", ImVec2(292, 450), ImGuiChildFlags_None);
    ImGui::Text("实时校准，完成后才启用翻页");
    ImGui::Spacing();
    const auto stepLabel = [&](GestureSetupStep ownStep, const char *label) {
        const bool active = step == ownStep;
        const bool done = static_cast<int>(step) > static_cast<int>(ownStep);
        ImGui::TextColored(active || done ? accentColor() : ImVec4(0.55f, 0.56f, 0.57f, 1),
                           "%s %s", done ? "✓" : active ? "●" : "○", label);
    };
    stepLabel(GestureSetupStep::PositionHand, "1  张开手掌定位");
    stepLabel(GestureSetupStep::SwipeUp, "2  测试向上挥动");
    stepLabel(GestureSetupStep::SwipeDown, "3  测试向下挥动");
    ImGui::Spacing();
    ImGui::Separator();
    ImGui::Spacing();

    if (step == GestureSetupStep::PositionHand) {
        ImGui::TextWrapped("将完整手掌放入右侧画面，五指自然张开，保持约 1 秒。");
        ImGui::Spacing();
        ImGui::TextWrapped("蓝色圆点表示已经跟踪到手掌。保持手臂与摄像头距离约 40–80 厘米。");
        ImGui::Spacing();
        ImGui::ProgressBar(gestureSetup_.holdProgress(SDL_GetTicks() / 1000.0), ImVec2(260, 12));
    } else if (step == GestureSetupStep::SwipeUp) {
        ImGui::TextWrapped("保持手掌张开，在画面中央快速向上挥动一次。");
        ImGui::Spacing();
        ImGui::TextWrapped("这次动作对应“下一页”。测试成功后会自动进入下一步，不会翻动文档。");
    } else if (step == GestureSetupStep::SwipeDown) {
        ImGui::TextWrapped("上挥已识别。现在张开手掌，快速向下挥动一次。");
        ImGui::Spacing();
        ImGui::TextWrapped("这次动作对应“上一页”。如果识别到相反方向，请回到画面中央再试。");
    } else {
        ImGui::TextWrapped("上挥和下挥都已通过测试。点击“完成并启用”，之后才会用手势翻动 PDF。");
    }
    ImGui::Spacing();
    ImGui::TextWrapped("手离画面太远、光线不足或手掌只露出一部分，都可能降低识别率。可稍提高灵敏度后重新测试。");
    ImGui::EndChild();

    ImGui::SameLine();
    ImGui::BeginChild("CameraPreview", ImVec2(0, 450), ImGuiChildFlags_None);
    const ImVec2 previewSize(452, 339);
    if (cameraPreview_ && uploadedPreview_ != cameraPreview_) {
        uploadedPreview_ = cameraPreview_;
        if (!previewTexture_ || previewWidth_ != cameraPreview_->width || previewHeight_ != cameraPreview_->height) {
            if (previewTexture_)
                SDL_DestroyTexture(previewTexture_);
            previewWidth_ = cameraPreview_->width;
            previewHeight_ = cameraPreview_->height;
            previewTexture_ = SDL_CreateTexture(renderer_, SDL_PIXELFORMAT_RGB24,
                                                SDL_TEXTUREACCESS_STATIC, previewWidth_, previewHeight_);
        }
        if (previewTexture_)
            SDL_UpdateTexture(previewTexture_, nullptr, cameraPreview_->rgb.data(), previewWidth_ * 3);
    }

    ImGui::SetCursorPos(ImVec2(8, 4));
    if (previewTexture_) {
        ImGui::Image(textureRef(previewTexture_), previewSize);
    } else {
        ImGui::Dummy(previewSize);
        auto *loadingDrawList = ImGui::GetWindowDrawList();
        const ImVec2 min = ImGui::GetItemRectMin();
        const ImVec2 max = ImGui::GetItemRectMax();
        loadingDrawList->AddRectFilled(min, max, IM_COL32(20, 22, 24, 255));
        loadingDrawList->AddText(ImVec2(min.x + 20, min.y + 150), IM_COL32(210, 210, 210, 255),
                                 "正在等待摄像头画面…");
    }
    const ImVec2 previewMin = ImGui::GetItemRectMin();
    const ImVec2 previewMax = ImGui::GetItemRectMax();
    auto *drawList = ImGui::GetWindowDrawList();
    drawList->AddRect(previewMin, previewMax, IM_COL32(90, 94, 98, 255));
    if (handVisible_ && previewTexture_) {
        const ImVec2 hand(previewMin.x + handX_ * previewSize.x,
                          previewMin.y + handY_ * previewSize.y);
        drawList->AddCircleFilled(hand, 10, ImGui::ColorConvertFloat4ToU32(accentColor()));
        drawList->AddCircle(hand, 16, IM_COL32(255, 255, 255, 220), 0, 2.0f);
    }
    if (step == GestureSetupStep::SwipeUp || step == GestureSetupStep::SwipeDown) {
        const float x = previewMin.x + previewSize.x / 2;
        const float startY = step == GestureSetupStep::SwipeUp ? previewMin.y + 250 : previewMin.y + 80;
        const float endY = step == GestureSetupStep::SwipeUp ? previewMin.y + 80 : previewMin.y + 250;
        const auto color = ImGui::ColorConvertFloat4ToU32(accentColor());
        drawList->AddLine(ImVec2(x, startY), ImVec2(x, endY), color, 8.0f);
        const float direction = step == GestureSetupStep::SwipeUp ? 1.0f : -1.0f;
        drawList->AddLine(ImVec2(x, endY), ImVec2(x - 22, endY + 28 * direction), color, 8.0f);
        drawList->AddLine(ImVec2(x, endY), ImVec2(x + 22, endY + 28 * direction), color, 8.0f);
    }
    ImGui::Spacing();
    ImGui::SetNextItemWidth(300);
    if (ImGui::SliderFloat("识别灵敏度", &sensitivity_, 0.5f, 2.0f, "%.1f"))
        gestures_.setSensitivity(sensitivity_);
    ImGui::TextWrapped("画面只用于本机实时识别，不保存、不上传。");
    ImGui::EndChild();

    ImGui::TextColored(handVisible_ ? accentColor() : ImVec4(0.72f, 0.73f, 0.74f, 1),
                       "%s", gestureStatus_.c_str());
    ImGui::Spacing();
    if (ImGui::Button("取消", ImVec2(90, 34)))
        closeGestureSetup(false);
    ImGui::SameLine();
    if (ImGui::Button("重新开始", ImVec2(110, 34)))
        openGestureSetup();
    ImGui::SameLine();
    ImGui::BeginDisabled(step != GestureSetupStep::Complete);
    if (ImGui::Button("完成并启用", ImVec2(140, 34)))
        closeGestureSetup(true);
    ImGui::EndDisabled();
    ImGui::EndPopup();
}

void App::drawHelp() {
    if (showHelp_ && !ImGui::IsPopupOpen("键盘快捷键"))
        ImGui::OpenPopup("键盘快捷键");
    if (ImGui::BeginPopupModal("键盘快捷键", &showHelp_, ImGuiWindowFlags_AlwaysAutoResize)) {
        const std::pair<const char *, const char *> shortcuts[]{
            {"Ctrl+O", "打开 PDF"}, {"Space / → / ↓ / PageDown", "下一页"},
            {"← / ↑ / PageUp", "上一页"}, {"Home / End", "第一页 / 最后一页"},
            {"R / Shift+R", "顺时针 / 逆时针旋转 90°"}, {"F", "适应整页 / 适应页宽"},
            {"+ / − / 0", "放大 / 缩小 / 重置缩放"}, {"Ctrl + 滚轮", "连续缩放"},
            {"G", "设置手势或关闭手势翻页"}, {"F11", "全屏"}, {"Q", "退出"},
        };
        for (const auto &[key, action] : shortcuts) {
            ImGui::TextColored(accentColor(), "%s", key);
            ImGui::SameLine(240);
            ImGui::Text("%s", action);
        }
        ImGui::Separator();
        ImGui::TextWrapped("按 G 打开手势设置向导：先张开手掌定位，再分别测试上挥和下挥，完成后才启用翻页。图像只在本机内存中处理，不保存也不上传。");
        if (ImGui::Button("知道了", ImVec2(120, 0)))
            showHelp_ = false;
        ImGui::EndPopup();
    }
}

void App::draw() {
    takeRenderResults();
    if (gestureEnabled_ || gestureSetupOpen_)
        takeGestureUpdate();

    ImGui_ImplSDLRenderer3_NewFrame();
    ImGui_ImplSDL3_NewFrame();
    ImGui::NewFrame();

    const ImGuiIO &io = ImGui::GetIO();
    ImGui::SetNextWindowPos(ImVec2(0, 0));
    ImGui::SetNextWindowSize(io.DisplaySize);
    ImGui::Begin("Ultra PDF Reader", nullptr,
                 ImGuiWindowFlags_NoTitleBar | ImGuiWindowFlags_NoResize |
                 ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoCollapse |
                 ImGuiWindowFlags_NoBringToFrontOnFocus | ImGuiWindowFlags_NoScrollbar);
    drawToolbar();
    ImGui::BeginChild("ReadingArea", ImVec2(0, 0), ImGuiChildFlags_None,
                      ImGuiWindowFlags_NoScrollbar);
    if (showSidebar_) {
        drawSidebar();
        ImGui::SameLine();
    }
    drawReader();
    ImGui::EndChild();
    drawGestureSetup();
    drawHelp();
    ImGui::End();

    ImGui::Render();
    SDL_SetRenderDrawColor(renderer_, 41, 43, 45, 255);
    SDL_RenderClear(renderer_);
    ImGui_ImplSDLRenderer3_RenderDrawData(ImGui::GetDrawData(), renderer_);
    SDL_RenderPresent(renderer_);
}

int App::run(const std::filesystem::path &initialFile, const std::filesystem::path &screenshot) {
    if (!initialFile.empty())
        openFile(initialFile);

    int frames = 0;
    int result = 0;
    while (running_) {
        SDL_Event event;
        while (SDL_PollEvent(&event))
            processEvent(event);
        draw();
        ++frames;
        if (frames == 20) {
            const std::string keys = std::getenv("OMARCHY_LOOK_KEYS") ? std::getenv("OMARCHY_LOOK_KEYS") : "";
            std::size_t start = 0;
            while (start < keys.size()) {
                const std::size_t end = keys.find(' ', start);
                const std::string key = keys.substr(start, end - start);
                SDL_Event injected{};
                injected.type = SDL_EVENT_KEY_DOWN;
                if (key == "R")
                    injected.key.key = SDLK_R;
                else if (key == "F")
                    injected.key.key = SDLK_F;
                else if (key == "G")
                    injected.key.key = SDLK_G;
                else if (key == "Space")
                    injected.key.key = SDLK_SPACE;
                else if (key == "End")
                    injected.key.key = SDLK_END;
                else if (key == "Down")
                    injected.key.key = SDLK_DOWN;
                if (injected.key.key)
                    processEvent(injected);
                if (end == std::string::npos)
                    break;
                start = end + 1;
            }
        }
        if (!screenshot.empty() && frames == 90) {
            SDL_Surface *surface = SDL_RenderReadPixels(renderer_, nullptr);
            if (!surface || !SDL_SaveBMP(surface, screenshot.string().c_str()))
                result = 1;
            if (surface)
                SDL_DestroySurface(surface);
            running_ = false;
        }
        SDL_Delay(10);
    }
    return result;
}

} // namespace ultrapdf
