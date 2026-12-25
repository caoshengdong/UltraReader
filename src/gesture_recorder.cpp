#include "gesture_recorder.h"

#include <chrono>
#include <csignal>
#include <cstdlib>
#include <ctime>
#include <sstream>

#include <unistd.h>

namespace ultrareader {
namespace {

constexpr std::uintmax_t reservedSpace = 5ull << 30;
constexpr long framesBetweenChecks = 150;
// About three seconds of a 640 x 480 camera.
constexpr std::size_t mostQueuedBytes = 96u << 20;

std::string sessionName() {
    const auto now = std::chrono::system_clock::now();
    const std::time_t seconds = std::chrono::system_clock::to_time_t(now);
    const auto milliseconds = std::chrono::duration_cast<std::chrono::milliseconds>(now.time_since_epoch()).count() % 1000;
    std::tm local{};
    localtime_r(&seconds, &local);
    char text[40];
    const auto length = std::strftime(text, sizeof text, "%Y%m%d-%H%M%S", &local);
    std::snprintf(text + length, sizeof text - length, "-%03d", static_cast<int>(milliseconds));
    return text;
}

bool lacksSpace(const std::filesystem::path &directory) {
    std::error_code failure;
    const auto space = std::filesystem::space(directory, failure);
    return !failure && space.available < reservedSpace;
}

} // namespace

std::filesystem::path findFfmpeg() {
    std::istringstream directories(std::string(std::getenv("PATH") ? std::getenv("PATH") : "")
                                   + ":/opt/homebrew/bin:/usr/local/bin:/usr/bin");
    for (std::string directory; std::getline(directories, directory, ':');) {
        const auto program = std::filesystem::path(directory) / "ffmpeg";
        if (!directory.empty() && access(program.c_str(), X_OK) == 0)
            return program;
    }
    return {};
}

std::string shellQuoted(const std::string &text) {
    std::string quoted = "'";
    for (const char letter : text)
        quoted += letter == '\'' ? std::string("'\\''") : std::string(1, letter);
    return quoted + "'";
}

GestureRecorder::GestureRecorder(const std::filesystem::path &directory, int width, int height)
    : width_(width), height_(height) {
    const auto ffmpeg = findFfmpeg();
    if (ffmpeg.empty()) {
        error_ = "录制需要 ffmpeg，请先安装";
        return;
    }
    std::error_code failure;
    std::filesystem::create_directories(directory, failure);
    // The images show the reader and the room: nobody else on this computer gets to see them.
    if (!failure)
        std::filesystem::permissions(directory, std::filesystem::perms::owner_all, failure);
    if (failure) {
        error_ = "无法创建录像文件夹：" + failure.message();
        return;
    }
    if (lacksSpace(directory)) {
        error_ = "磁盘剩余空间不足 5 GB，没有录制";
        return;
    }
    const auto name = directory / sessionName();
    video_ = name.string() + ".mp4";
    table_.open(name.string() + ".csv");
    table_ << "time,label,sensitivity,allowed,event,source,mode,hand,x,y,confidence,pose,"
              "indexPinch,middlePinch,palmSize,aspect,raised";
    for (int i = 0; i < 21; ++i)
        table_ << ",x" << i << ",y" << i;
    table_ << '\n';

    // A broken pipe is an error of a write, not the end of the reader.
    std::signal(SIGPIPE, SIG_IGN);
    // In short fragments, so that a video survives a crash. Chroma needs even sizes.
    const std::string command = shellQuoted(ffmpeg.string())
        + " -loglevel error -f rawvideo -pixel_format rgb24 -framerate 30 -video_size "
        + std::to_string(width) + "x" + std::to_string(height)
        + " -i - -an -vf 'crop=trunc(iw/2)*2:trunc(ih/2)*2' -c:v libx264 -preset veryfast -crf 18 -g 30"
          " -pix_fmt yuv420p -movflags +frag_keyframe+empty_moov+default_base_moof -y "
        + shellQuoted(video_.string()) + " 2>/dev/null";
    encoder_ = popen(command.c_str(), "w");
    if (!encoder_ || !table_) {
        error_ = "无法开始录制";
        return;
    }
    writer_ = std::thread([this] { run(); });
}

GestureRecorder::~GestureRecorder() {
    {
        const std::lock_guard lock(mutex_);
        ending_ = true;
    }
    waiting_.notify_all();
    if (writer_.joinable())
        writer_.join();
    close();
}

void GestureRecorder::run() {
    std::unique_lock lock(mutex_);
    for (;;) {
        waiting_.wait(lock, [this] { return ending_ || !queue_.empty(); });
        // What still waits at the end is written: the last seconds are often the ones that matter.
        if (queue_.empty())
            return;
        auto [image, frame] = std::move(queue_.front());
        queue_.pop_front();
        queuedBytes_ -= image.rgb.size();
        const bool failed = !error_.empty();
        lock.unlock();
        if (!failed)
            store(image, frame);
        lock.lock();
    }
}

void GestureRecorder::fail(const std::string &message) {
    const std::lock_guard lock(mutex_);
    if (error_.empty())
        error_ = message;
}

void GestureRecorder::close() {
    if (encoder_)
        pclose(encoder_);
    encoder_ = nullptr;
    table_.close();
}

bool GestureRecorder::fits(const VideoFrame &image) const {
    return image.width == width_ && image.height == height_;
}

std::string GestureRecorder::error() const {
    const std::lock_guard lock(mutex_);
    return error_;
}

long GestureRecorder::dropped() const {
    const std::lock_guard lock(mutex_);
    return dropped_;
}

const std::filesystem::path &GestureRecorder::video() const {
    return video_;
}

void GestureRecorder::write(const VideoFrame &image, const RecordedFrame &frame) {
    if (!fits(image))
        return;
    {
        const std::lock_guard lock(mutex_);
        if (!error_.empty() || !writer_.joinable())
            return;
        if (queuedBytes_ + image.rgb.size() > mostQueuedBytes) {
            ++dropped_;
            return;
        }
        queuedBytes_ += image.rgb.size();
        queue_.emplace_back(image, frame);
    }
    waiting_.notify_one();
}

void GestureRecorder::store(const VideoFrame &image, const RecordedFrame &frame) {
    if (std::fwrite(image.rgb.data(), 1, image.rgb.size(), encoder_) != image.rgb.size()) {
        fail("录制中断：视频无法写入");
        return;
    }
    const HandObservation hand = frame.hand.value_or(HandObservation{});
    table_ << std::to_string(frame.time) << ',' << frame.label << ',' << frame.sensitivity << ',' << frame.allowed << ','
           << (frame.output.event == GestureEvent::NextPage ? 1 : frame.output.event == GestureEvent::PreviousPage ? -1 : 0)
           << ',' << static_cast<int>(frame.output.source) << ',' << static_cast<int>(frame.output.mode) << ','
           << frame.hand.has_value() << ',' << hand.x << ',' << hand.y << ',' << hand.confidence << ','
           << static_cast<int>(hand.pose) << ',' << hand.indexPinch << ',' << hand.middlePinch << ','
           << hand.palmSize << ',' << hand.aspect << ',' << hand.raised;
    for (const HandPoint &point : hand.landmarks)
        table_ << ',' << point.x << ',' << point.y;
    table_ << '\n';
    if (++frames_ % 30 == 0)
        table_.flush();
    if (frames_ % framesBetweenChecks == 0 && lacksSpace(video_.parent_path()))
        fail("磁盘剩余空间不足 5 GB，录制已停止");
}

} // namespace ultrareader
