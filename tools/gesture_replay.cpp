// Plays recorded gestures to the current recognizer, and compares its answers with what the reader
// was asked to do. Usage: gesture_replay MODEL_DIRECTORY VIDEO...
#include "gesture_engine.h"
#include "gesture_recorder.h"
#include "gesture_tracker.h"

#include <cstdio>
#include <fstream>
#include <iostream>
#include <map>
#include <sstream>

namespace {

struct Attempt {
    int next = 0;
    int previous = 0;
};

struct Exercise {
    // A numbered label is one attempt. Labels without a number are things that turn no page.
    std::map<std::string, Attempt> attempts;
    double seconds = 0.0;
};

std::pair<int, int> videoSize(const std::string &ffmpeg, const std::string &video) {
    const std::string probe = ffmpeg.substr(0, ffmpeg.size() - 6) + "ffprobe";
    const std::string command = ultrareader::shellQuoted(probe)
        + " -v error -select_streams v:0 -show_entries stream=width,height -of csv=p=0 "
        + ultrareader::shellQuoted(video);
    int width = 0;
    int height = 0;
    if (std::FILE *pipe = popen(command.c_str(), "r")) {
        if (std::fscanf(pipe, "%d,%d", &width, &height) != 2)
            width = height = 0;
        pclose(pipe);
    }
    return {width, height};
}

} // namespace

int main(int argc, char **argv) {
    const std::string ffmpeg = ultrareader::findFfmpeg().string();
    if (argc < 3 || ffmpeg.empty()) {
        std::cerr << "usage: gesture_replay MODEL_DIRECTORY VIDEO...   (needs ffmpeg)\n";
        return 2;
    }
    const std::filesystem::path models = argv[1];
    std::map<std::string, Exercise> recorded;
    std::map<std::string, Exercise> replayed;
    for (int i = 2; i < argc; ++i) {
        const std::filesystem::path video = argv[i];
        ultrareader::GestureEngine engine(models / "palm_detection.onnx", models / "hand_landmark.onnx",
                                       models / "keypoint_classifier.onnx");
        std::ifstream table(std::filesystem::path(video).replace_extension(".csv"));
        ultrareader::VideoFrame frame;
        std::tie(frame.width, frame.height) = videoSize(ffmpeg, video.string());
        if (!engine.available() || !table || frame.width <= 0) {
            std::cerr << "cannot read " << video << " " << engine.error() << '\n';
            return 1;
        }
        frame.rgb.resize(static_cast<std::size_t>(frame.width) * frame.height * 3);
        const std::string command = ultrareader::shellQuoted(ffmpeg) + " -loglevel error -i "
            + ultrareader::shellQuoted(video.string()) + " -fps_mode passthrough -f rawvideo -pix_fmt rgb24 -";
        std::FILE *decoder = popen(command.c_str(), "r");
        ultrareader::GestureTracker tracker;
        double before = 0.0;
        std::string line;
        std::getline(table, line);
        while (decoder && std::getline(table, line)
               && std::fread(frame.rgb.data(), 1, frame.rgb.size(), decoder) == frame.rgb.size()) {
            std::istringstream cells(line);
            std::string time, label, sensitivity, allowed, event;
            std::getline(cells, time, ',');
            std::getline(cells, label, ',');
            std::getline(cells, sensitivity, ',');
            std::getline(cells, allowed, ',');
            std::getline(cells, event, ',');
            const double now = std::stod(time);
            tracker.setSensitivity(std::stof(sensitivity));
            tracker.setAllowed(static_cast<unsigned>(std::stoul(allowed)));
            const auto answer = tracker.update(engine.process(frame, now), now).event;
            const std::string exercise = label.substr(0, label.find(' '));
            const std::string attempt = video.string() + label;
            const auto note = [&](Exercise &target, int direction) {
                Attempt &entry = target.attempts[attempt];
                entry.next += direction > 0;
                entry.previous += direction < 0;
                target.seconds += before > 0.0 ? std::min(0.5, now - before) : 0.0;
            };
            note(recorded[exercise], std::stoi(event));
            note(replayed[exercise], answer == ultrareader::GestureEvent::NextPage ? 1
                                     : answer == ultrareader::GestureEvent::PreviousPage ? -1 : 0);
            before = now;
        }
        if (decoder)
            pclose(decoder);
    }

    const auto describe = [](const std::string &name, const Exercise &exercise) {
        const int expected = name.starts_with("next") ? 1 : name.starts_with("previous") ? -1 : 0;
        int right = 0, wrong = 0, missed = 0, turns = 0;
        for (const auto &[label, attempt] : exercise.attempts) {
            const int hits = expected > 0 ? attempt.next : attempt.previous;
            const int others = expected > 0 ? attempt.previous : attempt.next;
            turns += attempt.next + attempt.previous;
            wrong += others > 0 || hits > 1;
            right += others == 0 && hits == 1;
            missed += others == 0 && hits == 0;
        }
        std::ostringstream text;
        if (expected != 0)
            text << right << "/" << exercise.attempts.size() << " right, " << wrong << " wrong, " << missed << " missed";
        else
            text << turns << " turns in " << static_cast<int>(exercise.seconds) << " s";
        return text.str();
    };
    for (const auto &[name, exercise] : recorded)
        std::cout << (name.empty() ? "(no label)" : name) << "\n  then: " << describe(name, exercise)
                  << "\n  now:  " << describe(name, replayed[name]) << '\n';
    return 0;
}
