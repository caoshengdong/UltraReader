#include "render_worker.h"

#include <algorithm>
#include <utility>

namespace ultrapdf {
namespace {

bool sameRequest(const RenderRequest &a, const RenderRequest &b) {
    return a.path == b.path && a.page == b.page && a.generation == b.generation &&
           a.thumbnail == b.thumbnail && a.viewportWidth == b.viewportWidth &&
           a.viewportHeight == b.viewportHeight && a.rotation == b.rotation &&
           a.zoom == b.zoom && a.pixelRatio == b.pixelRatio;
}

} // namespace

RenderWorker::RenderWorker() : thread_([this](std::stop_token token) { run(token); }) {}

RenderWorker::~RenderWorker() {
    thread_.request_stop();
    wake_.notify_all();
}

void RenderWorker::submit(RenderRequest request) {
    {
        std::lock_guard lock(mutex_);
        if (request.metadataOnly)
            pending_.clear();
        const auto duplicate = std::find_if(pending_.begin(), pending_.end(),
                                            [&](const auto &queued) { return sameRequest(queued, request); });
        if (duplicate != pending_.end())
            return;
        if (request.thumbnail) {
            if (pending_.size() < 40)
                pending_.push_back(std::move(request));
        } else {
            if (pending_.size() >= 40)
                pending_.pop_back();
            pending_.push_front(std::move(request));
        }
    }
    wake_.notify_one();
}

std::vector<RenderResult> RenderWorker::takeResults() {
    std::lock_guard lock(mutex_);
    std::vector<RenderResult> results;
    results.reserve(results_.size());
    while (!results_.empty()) {
        results.push_back(std::move(results_.front()));
        results_.pop_front();
    }
    return results;
}

void RenderWorker::run(std::stop_token stopToken) {
    while (!stopToken.stop_requested()) {
        RenderRequest request;
        {
            std::unique_lock lock(mutex_);
            wake_.wait(lock, [&] { return !pending_.empty() || stopToken.stop_requested(); });
            if (stopToken.stop_requested())
                break;
            request = std::move(pending_.front());
            pending_.pop_front();
        }

        RenderResult result;
        result.request = request;
        if (loadedPath_ != request.path) {
            if (!document_.open(request.path, result.error)) {
                loadedPath_.clear();
            } else {
                loadedPath_ = request.path;
            }
        }

        if (!result.error.empty()) {
            document_.close();
            loadedPath_.clear();
        } else {
            result.pageCount = document_.pageCount();
            result.title = document_.title();
            if (request.metadataOnly) {
                result.pageSizes = document_.pageSizes();
            } else {
                result.image = document_.render(request.page, request.viewportWidth,
                                                request.viewportHeight, request.rotation,
                                                request.zoom, request.pixelRatio, result.error);
            }
        }

        {
            std::lock_guard lock(mutex_);
            if (results_.size() >= 80)
                results_.pop_front();
            results_.push_back(std::move(result));
        }
    }
}

} // namespace ultrapdf
