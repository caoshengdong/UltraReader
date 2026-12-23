#include "gesture_engine.h"

#include <algorithm>
#include <array>
#include <cmath>

namespace ultrapdf {
namespace {

float clamp(float value, float low, float high) {
    return std::max(low, std::min(value, high));
}

float distance(const float *landmarks, int a, int b) {
    return std::hypot(landmarks[a * 3] - landmarks[b * 3],
                      landmarks[a * 3 + 1] - landmarks[b * 3 + 1]);
}

bool isOpenPalm(const float *landmarks) {
    constexpr std::array<std::pair<int, int>, 5> fingers{{
        {4, 3}, {8, 6}, {12, 10}, {16, 14}, {20, 18},
    }};
    int extended = 0;
    for (const auto [tip, joint] : fingers) {
        if (distance(landmarks, tip, 0) > distance(landmarks, joint, 0) * 1.08f)
            ++extended;
    }
    return extended >= 3;
}

bool isClosedFist(const float *landmarks) {
    constexpr std::array<std::pair<int, int>, 4> fingers{{
        {8, 6}, {12, 10}, {16, 14}, {20, 18},
    }};
    int folded = 0;
    for (const auto [tip, joint] : fingers) {
        if (distance(landmarks, tip, 0) < distance(landmarks, joint, 0) * 1.12f)
            ++folded;
    }
    return folded == 4;
}

} // namespace

GestureEngine::GestureEngine(const std::filesystem::path &palmModel,
                             const std::filesystem::path &landmarkModel,
                             const std::filesystem::path &classifierModel)
    : environment_(ORT_LOGGING_LEVEL_WARNING, "ultrapdf") {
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

std::vector<Ort::Value> GestureEngine::infer(Ort::Session &session, const char *inputName,
                                             const VideoFrame &frame, int size,
                                             const std::optional<Crop> &crop) {
    const float left = crop ? crop->left : 0.0f;
    const float top = crop ? crop->top : 0.0f;
    const float width = crop ? crop->right - crop->left : static_cast<float>(frame.width);
    const float height = crop ? crop->bottom - crop->top : static_cast<float>(frame.height);
    std::vector<float> input(static_cast<std::size_t>(3) * size * size);

    for (int y = 0; y < size; ++y) {
        const float sourceY = clamp(top + (y + 0.5f) * height / size - 0.5f,
                                    0.0f, static_cast<float>(frame.height - 1));
        const int y0 = static_cast<int>(sourceY);
        const int y1 = std::min(y0 + 1, frame.height - 1);
        const float fy = sourceY - y0;
        for (int x = 0; x < size; ++x) {
            const float sourceX = clamp(left + (x + 0.5f) * width / size - 0.5f,
                                        0.0f, static_cast<float>(frame.width - 1));
            const int x0 = static_cast<int>(sourceX);
            const int x1 = std::min(x0 + 1, frame.width - 1);
            const float fx = sourceX - x0;
            for (int channel = 0; channel < 3; ++channel) {
                const auto pixel = [&](int px, int py) {
                    return static_cast<float>(frame.rgb[(static_cast<std::size_t>(py) * frame.width + px) * 3 + channel]);
                };
                const float upper = pixel(x0, y0) * (1.0f - fx) + pixel(x1, y0) * fx;
                const float lower = pixel(x0, y1) * (1.0f - fx) + pixel(x1, y1) * fx;
                const float value = (upper * (1.0f - fy) + lower * fy) / 255.0f;
                input[(static_cast<std::size_t>(channel) * size + y) * size + x] = value;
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

std::pair<int, float> GestureEngine::classifyGesture(const float *landmarks) {
    if (!classifier_)
        return {-1, 0.0f};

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
    if (outputs.empty() || outputs.front().GetTensorTypeAndShapeInfo().GetElementCount() < 3)
        return {-1, 0.0f};
    const float *scores = outputs.front().GetTensorData<float>();
    int best = 0;
    for (int i = 1; i < 3; ++i) {
        if (scores[i] > scores[best])
            best = i;
    }
    return {best, scores[best]};
}

std::optional<HandObservation> GestureEngine::process(const VideoFrame &frame, double timestamp) {
    if (!available() || frame.width < 2 || frame.height < 2 ||
        frame.rgb.size() != static_cast<std::size_t>(frame.width) * frame.height * 3)
        return std::nullopt;

    try {
        auto palms = infer(*palm_, palmInput_.c_str(), frame, 192, std::nullopt);
        if (palms.empty())
            return std::nullopt;
        const auto &output = palms.front();
        const auto info = output.GetTensorTypeAndShapeInfo();
        const float *boxes = output.GetTensorData<float>();
        const std::size_t values = info.GetElementCount();
        if (values < 5)
            return std::nullopt;

        const std::size_t boxCount = info.GetShape().size() == 2 && info.GetShape()[0] > 0
                                         ? static_cast<std::size_t>(info.GetShape()[0])
                                         : 1;
        const std::size_t stride = values / boxCount;
        if (stride < 5)
            return std::nullopt;
        std::size_t best = 0;
        for (std::size_t i = 1; i < boxCount; ++i) {
            if (boxes[i * stride] > boxes[best * stride])
                best = i;
        }
        const float *box = boxes + best * stride;
        const float palmScore = box[0];
        if (palmScore < 0.45f)
            return std::nullopt;

        const float cx = box[1] * frame.width;
        const float cy = box[2] * frame.height;
        const float boxWidth = std::abs(box[3]) * frame.width;
        const float boxHeight = std::abs(box[4]) * frame.height;
        const float side = std::clamp(std::max(boxWidth, boxHeight) * 2.6f,
                                      std::min(frame.width, frame.height) * 0.3f,
                                      std::min(frame.width, frame.height) * 1.2f);
        const float centerY = cy - side * 0.12f;
        Crop crop{
            clamp(cx - side / 2, 0.0f, static_cast<float>(frame.width - 2)),
            clamp(centerY - side / 2, 0.0f, static_cast<float>(frame.height - 2)),
            clamp(cx + side / 2, 2.0f, static_cast<float>(frame.width)),
            clamp(centerY + side / 2, 2.0f, static_cast<float>(frame.height)),
        };
        if (crop.right - crop.left < 8 || crop.bottom - crop.top < 8)
            return std::nullopt;

        auto landmarks = infer(*landmark_, landmarkInput_.c_str(), frame, 224, crop);
        if (landmarks.empty() || landmarks.front().GetTensorTypeAndShapeInfo().GetElementCount() < 63)
            return std::nullopt;
        const float *points = landmarks.front().GetTensorData<float>();

        float handScore = palmScore;
        if (landmarks.size() > 1 && landmarks[1].GetTensorTypeAndShapeInfo().GetElementCount() > 0)
            handScore = std::min(handScore, landmarks[1].GetTensorData<float>()[0]);
        if (handScore < 0.4f)
            return std::nullopt;

        const auto [gestureClass, gestureScore] = classifyGesture(points);
        HandObservation observation;
        observation.confidence = handScore;
        if (gestureClass >= 0) {
            observation.openPalm = gestureClass == 0 && gestureScore >= 0.55f;
            observation.closedFist = gestureClass == 1 && gestureScore >= 0.55f;
        } else {
            observation.openPalm = isOpenPalm(points);
            observation.closedFist = isClosedFist(points);
        }
        observation.timestamp = timestamp;
        observation.x = (crop.left + points[9 * 3] / 224.0f * (crop.right - crop.left)) / frame.width;
        observation.y = (crop.top + points[9 * 3 + 1] / 224.0f * (crop.bottom - crop.top)) / frame.height;
        if (observation.x < 0 || observation.x > 1 || observation.y < 0 || observation.y > 1)
            return std::nullopt;
        return observation;
    } catch (const Ort::Exception &exception) {
        error_ = exception.what();
        return std::nullopt;
    }
}

} // namespace ultrapdf
