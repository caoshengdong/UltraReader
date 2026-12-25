#include "gesture_engine.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <utility>

namespace ultrareader {
namespace {

// Below this score the landmark model is not looking at a hand.
constexpr float minimumHandScore = 0.5f;
constexpr float minimumPalmScore = 0.45f;

} // namespace

GestureEngine::GestureEngine(const std::filesystem::path &palmModel,
                             const std::filesystem::path &landmarkModel,
                             const std::filesystem::path &classifierModel)
    : environment_(ORT_LOGGING_LEVEL_WARNING, "ultrareader") {
    try {
        options_.SetIntraOpNumThreads(1);
        options_.SetInterOpNumThreads(1);
        options_.SetGraphOptimizationLevel(GraphOptimizationLevel::ORT_ENABLE_ALL);
        palm_.emplace(environment_, palmModel.string().c_str(), options_);
        landmark_.emplace(environment_, landmarkModel.string().c_str(), options_);
        if (!classifierModel.empty())
            classifier_.emplace(environment_, classifierModel.string().c_str(), options_);
        Ort::AllocatorWithDefaultOptions allocator;
        auto palmName = palm_->GetInputNameAllocated(0, allocator);
        auto landmarkName = landmark_->GetInputNameAllocated(0, allocator);
        palmInput_ = palmName.get();
        landmarkInput_ = landmarkName.get();
        if (classifier_) {
            auto classifierName = classifier_->GetInputNameAllocated(0, allocator);
            classifierInput_ = classifierName.get();
        }
    } catch (const Ort::Exception &exception) {
        error_ = exception.what();
        palm_.reset();
        landmark_.reset();
        classifier_.reset();
    }
}

bool GestureEngine::available() const {
    return palm_.has_value() && landmark_.has_value();
}

const std::string &GestureEngine::error() const {
    return error_;
}

void GestureEngine::resetTracking() {
    tracked_.reset();
}

std::vector<Ort::Value> GestureEngine::infer(Ort::Session &session, const char *inputName,
                                             const VideoFrame &frame, int size,
                                             const Region &region) {
    std::vector<float> input(static_cast<std::size_t>(3) * size * size);
    const std::size_t plane = static_cast<std::size_t>(size) * size;
    const float step = region.size / size;
    const float stepX = std::cos(region.angle) * step;
    const float stepY = std::sin(region.angle) * step;
    for (int y = 0; y < size; ++y) {
        const float v = y + 0.5f - size / 2.0f;
        for (int x = 0; x < size; ++x) {
            const float u = x + 0.5f - size / 2.0f;
            const float sourceX = region.centerX + u * stepX - v * stepY - 0.5f;
            const float sourceY = region.centerY + u * stepY + v * stepX - 0.5f;
            // Outside the frame the models expect black, not a smeared border.
            if (sourceX < 0 || sourceY < 0 || sourceX > frame.width - 1 || sourceY > frame.height - 1)
                continue;
            const int x0 = static_cast<int>(sourceX);
            const int y0 = static_cast<int>(sourceY);
            const std::size_t right = x0 + 1 < frame.width ? 3 : 0;
            const std::size_t below = y0 + 1 < frame.height ? static_cast<std::size_t>(frame.width) * 3 : 0;
            const float fx = sourceX - x0;
            const float fy = sourceY - y0;
            const auto *pixel = frame.rgb.data() + (static_cast<std::size_t>(y0) * frame.width + x0) * 3;
            const std::size_t target = static_cast<std::size_t>(y) * size + x;
            for (int channel = 0; channel < 3; ++channel) {
                const float upper = pixel[channel] * (1.0f - fx) + pixel[right + channel] * fx;
                const float lower = pixel[below + channel] * (1.0f - fx) + pixel[below + right + channel] * fx;
                input[channel * plane + target] = (upper * (1.0f - fy) + lower * fy) / 255.0f;
            }
        }
    }

    const std::array<std::int64_t, 4> shape{1, 3, size, size};
    Ort::MemoryInfo memory = Ort::MemoryInfo::CreateCpu(OrtArenaAllocator, OrtMemTypeDefault);
    Ort::Value tensor = Ort::Value::CreateTensor<float>(memory, input.data(), input.size(),
                                                        shape.data(), shape.size());
    const char *inputNames[]{inputName};
    Ort::AllocatorWithDefaultOptions allocator;
    std::vector<Ort::AllocatedStringPtr> allocatedNames;
    std::vector<const char *> outputNames;
    const std::size_t outputCount = session.GetOutputCount();
    allocatedNames.reserve(outputCount);
    outputNames.reserve(outputCount);
    for (std::size_t i = 0; i < outputCount; ++i) {
        allocatedNames.push_back(session.GetOutputNameAllocated(i, allocator));
        outputNames.push_back(allocatedNames.back().get());
    }
    return session.Run(Ort::RunOptions{nullptr}, inputNames, &tensor, 1,
                       outputNames.data(), outputNames.size());
}

// Returns 0 for an open hand, 1 for a closed one, 2 for a pointing one and -1 without an answer.
int GestureEngine::classifyGesture(const float *landmarks) {
    if (!classifier_)
        return -1;

    std::vector<float> input(42);
    float maxValue = 0.0f;
    for (int i = 0; i < 21; ++i) {
        const float x = landmarks[i * 3] - landmarks[0];
        const float y = landmarks[i * 3 + 1] - landmarks[1];
        input[i * 2] = x;
        input[i * 2 + 1] = y;
        maxValue = std::max(maxValue, std::max(std::abs(x), std::abs(y)));
    }
    if (maxValue > 0) {
        for (float &value : input)
            value /= maxValue;
    }

    const std::array<std::int64_t, 2> shape{1, 42};
    Ort::MemoryInfo memory = Ort::MemoryInfo::CreateCpu(OrtArenaAllocator, OrtMemTypeDefault);
    Ort::Value tensor = Ort::Value::CreateTensor<float>(memory, input.data(), input.size(),
                                                        shape.data(), shape.size());
    Ort::AllocatorWithDefaultOptions allocator;
    auto outputName = classifier_->GetOutputNameAllocated(0, allocator);
    const char *inputNames[]{classifierInput_.c_str()};
    const char *outputNames[]{outputName.get()};
    auto outputs = classifier_->Run(Ort::RunOptions{nullptr}, inputNames, &tensor, 1,
                                    outputNames, 1);
    // The model ends in an ArgMax: it returns the class of each hand, not scores.
    if (outputs.empty())
        return -1;
    const auto info = outputs.front().GetTensorTypeAndShapeInfo();
    if (info.GetElementCount() < 1 || info.GetElementType() != ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64)
        return -1;
    return static_cast<int>(outputs.front().GetTensorData<std::int64_t>()[0]);
}

std::optional<GestureEngine::Region> GestureEngine::findPalm(const VideoFrame &frame) {
    // The detector takes a square image: center the frame in one instead of stretching it.
    const float side = static_cast<float>(std::max(frame.width, frame.height));
    const Region whole{frame.width / 2.0f, frame.height / 2.0f, side, 0.0f};
    const auto palms = infer(*palm_, palmInput_.c_str(), frame, 192, whole);
    if (palms.empty())
        return std::nullopt;

    // Each row: score, box center x and y, box size, wrist x and y, middle knuckle x and y.
    constexpr std::size_t columns = 8;
    const auto info = palms.front().GetTensorTypeAndShapeInfo();
    const auto shape = info.GetShape();
    if (shape.size() != 2 || shape[1] != static_cast<std::int64_t>(columns))
        return std::nullopt;
    const float *rows = palms.front().GetTensorData<float>();
    const float *best = nullptr;
    for (std::size_t i = 0; i < info.GetElementCount() / columns; ++i) {
        const float *row = rows + i * columns;
        if (row[0] >= minimumPalmScore && (!best || row[0] > best[0]))
            best = row;
    }
    if (!best)
        return std::nullopt;

    // Turn the crop so that the fingers point up, as in the landmark model's training images.
    const float angle = std::atan2(best[6] - best[4], best[5] - best[7]);
    const float box = best[3] * side;
    return Region{
        whole.centerX + (best[1] - 0.5f) * side + 0.5f * box * std::sin(angle),
        whole.centerY + (best[2] - 0.5f) * side - 0.5f * box * std::cos(angle),
        2.9f * box,
        angle,
    };
}

std::optional<HandObservation> GestureEngine::readHand(const VideoFrame &frame, const Region &region,
                                                       double timestamp) {
    constexpr float inputSize = 224.0f;
    const float shortSide = static_cast<float>(std::min(frame.width, frame.height));
    if (region.size < shortSide * 0.08f || region.size > shortSide * 3.0f)
        return std::nullopt;
    const auto outputs = infer(*landmark_, landmarkInput_.c_str(), frame, 224, region);
    if (outputs.size() < 2 || outputs[0].GetTensorTypeAndShapeInfo().GetElementCount() < 63 ||
        outputs[1].GetTensorTypeAndShapeInfo().GetElementCount() < 1)
        return std::nullopt;
    const float score = outputs[1].GetTensorData<float>()[0];
    if (score < minimumHandScore)
        return std::nullopt;

    const float *raw = outputs[0].GetTensorData<float>();
    const float cosine = std::cos(region.angle);
    const float sine = std::sin(region.angle);
    HandLandmarks upright;
    HandLandmarks pixels;
    for (std::size_t i = 0; i < upright.size(); ++i) {
        const float u = (raw[i * 3] / inputSize - 0.5f) * region.size;
        const float v = (raw[i * 3 + 1] / inputSize - 0.5f) * region.size;
        upright[i] = {u, v};
        pixels[i] = {region.centerX + u * cosine - v * sine,
                     region.centerY + u * sine + v * cosine};
    }

    // Follow the hand: the next crop surrounds the palm and the lower finger joints found here.
    const HandPoint wrist = pixels[0];
    const HandPoint knuckles{(pixels[5].x + 2 * pixels[9].x + pixels[13].x) / 4,
                             (pixels[5].y + 2 * pixels[9].y + pixels[13].y) / 4};
    const float angle = std::atan2(knuckles.x - wrist.x, wrist.y - knuckles.y);
    const float nextCosine = std::cos(angle);
    const float nextSine = std::sin(angle);
    float left = 1e9f, top = 1e9f, right = -1e9f, bottom = -1e9f;
    for (const int i : {0, 1, 2, 3, 5, 6, 9, 10, 13, 14, 17, 18}) {
        const float u = pixels[i].x * nextCosine + pixels[i].y * nextSine;
        const float v = -pixels[i].x * nextSine + pixels[i].y * nextCosine;
        left = std::min(left, u);
        right = std::max(right, u);
        top = std::min(top, v);
        bottom = std::max(bottom, v);
    }
    const float extent = std::max(right - left, bottom - top);
    const float middleU = (left + right) / 2;
    const float middleV = (top + bottom) / 2 - 0.1f * extent;
    tracked_ = Region{middleU * nextCosine - middleV * nextSine,
                      middleU * nextSine + middleV * nextCosine, 2.0f * extent, angle};

    const HandFeatures features = analyzeHand(upright);
    HandObservation observation;
    observation.confidence = score;
    observation.timestamp = timestamp;
    observation.pose = features.pose;
    observation.indexPinch = features.indexPinch;
    observation.middlePinch = features.middlePinch;
    observation.raised = isRaised(pixels);
    observation.palmSize = features.palmSize / frame.height;
    observation.aspect = static_cast<float>(frame.width) / frame.height;
    observation.x = pixels[9].x / frame.width;
    observation.y = pixels[9].y / frame.height;
    for (std::size_t i = 0; i < pixels.size(); ++i)
        observation.landmarks[i] = {pixels[i].x / frame.width, pixels[i].y / frame.height};
    if (observation.x < 0 || observation.x > 1 || observation.y < 0 || observation.y > 1)
        return std::nullopt;

    // The two poses that turn a page on their own need the trained classifier not to disagree.
    if (features.pose == HandPose::OpenPalm || features.pose == HandPose::Fist) {
        const int gesture = classifyGesture(raw);
        if (gesture == (features.pose == HandPose::OpenPalm ? 1 : 0))
            observation.pose = HandPose::Neutral;
    }
    return observation;
}

std::optional<HandObservation> GestureEngine::process(const VideoFrame &frame, double timestamp) {
    if (!available() || frame.width < 2 || frame.height < 2 ||
        frame.rgb.size() != static_cast<std::size_t>(frame.width) * frame.height * 3)
        return std::nullopt;

    try {
        // Searching the whole image is the slow part. Do it only without a hand to follow.
        if (const auto region = std::exchange(tracked_, std::nullopt)) {
            if (const auto observation = readHand(frame, *region, timestamp))
                return observation;
            tracked_.reset();
        }
        const auto palm = findPalm(frame);
        return palm ? readHand(frame, *palm, timestamp) : std::nullopt;
    } catch (const Ort::Exception &exception) {
        error_ = exception.what();
        return std::nullopt;
    }
}

} // namespace ultrareader
