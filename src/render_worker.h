#pragma once

#include "pdf_document.h"

#include <condition_variable>
#include <cstdint>
#include <deque>
#include <filesystem>
#include <mutex>
#include <optional>
#include <string>
#include <thread>
#include <vector>

namespace ultrapdf {

struct RenderRequest {
    std::filesystem::path path;
    int page = 0;
    int viewportWidth = 900;
    int viewportHeight = 650;
    int rotation = 0;
    float zoom = 1.0f;
    float pixelRatio = 1.0f;
    std::uint64_t generation = 0;
    bool thumbnail = false;
    bool metadataOnly = false;
};

struct RenderResult {
    RenderRequest request;
    Image image;
    int pageCount = 0;
    std::string title;
    std::vector<PageSize> pageSizes;
    std::string error;
};

class RenderWorker {
public:
    RenderWorker();
    ~RenderWorker();

    RenderWorker(const RenderWorker &) = delete;
    RenderWorker &operator=(const RenderWorker &) = delete;

    void submit(RenderRequest request);
    std::vector<RenderResult> takeResults();

private:
    void run(std::stop_token stopToken);

    PdfDocument document_;
    std::filesystem::path loadedPath_;
    std::mutex mutex_;
    std::condition_variable wake_;
    std::deque<RenderRequest> pending_;
    std::deque<RenderResult> results_;
    std::jthread thread_;
};

} // namespace ultrapdf
