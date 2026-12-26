#pragma once

#include "gesture_tracker.h"
#include "video_frame.h"

#include <condition_variable>
#include <cstdio>
#include <deque>
#include <filesystem>
#include <fstream>
#include <mutex>
#include <optional>
#include <string>
#include <thread>
#include <utility>

namespace ultrareader {

// What the recognizer was told and what it answered for one frame.
struct RecordedFrame {
    double time = 0.0;
    // What the reader was asked to do, or empty.
    std::string label;
    float sensitivity = 1.0f;
    unsigned allowed = AllGestures;
    std::optional<HandObservation> hand;
    GestureOutput output;
};

// Keeps the camera images of one session as a video, and a table with one line for each of its
// frames. Both stay on this computer. The video is compressed by the ffmpeg program.
//
// A thread of its own writes them: the encoder and the disk stall at times, and the camera
// thread must not wait for them, or the gestures stall as well. Frames that arrive while more
// than a few seconds wait are left out of both files, so that line n stays frame n. The table
// has the time of every frame; the video plays them at 30 a second.
class GestureRecorder {
public:
    GestureRecorder(const std::filesystem::path &directory, int width, int height);
    ~GestureRecorder();
    GestureRecorder(const GestureRecorder &) = delete;
    GestureRecorder &operator=(const GestureRecorder &) = delete;

    // False when the frame does not belong into this video, because its size is another one.
    bool fits(const VideoFrame &image) const;
    // Returns at once: the frame is written later.
    void write(const VideoFrame &image, const RecordedFrame &frame);
    // Empty while all is well. Nothing more is written after an error.
    std::string error() const;
    const std::filesystem::path &video() const;
    // The frames left out because the encoder could not keep up.
    long dropped() const;

private:
    void run();
    void store(const VideoFrame &image, const RecordedFrame &frame);
    void fail(const std::string &message);
    void close();

    std::filesystem::path video_;
    std::ofstream table_;
    std::FILE *encoder_ = nullptr;
    int width_ = 0;
    int height_ = 0;
    long frames_ = 0;

    mutable std::mutex mutex_;
    std::condition_variable waiting_;
    std::deque<std::pair<VideoFrame, RecordedFrame>> queue_;
    std::size_t queuedBytes_ = 0;
    bool ending_ = false;
    long dropped_ = 0;
    std::string error_;
    std::thread writer_;
};

// The ffmpeg program, or an empty path. An app started from the desktop has a short PATH.
std::filesystem::path findFfmpeg();
// One argument of a shell command.
std::string shellQuoted(const std::string &text);

} // namespace ultrareader
