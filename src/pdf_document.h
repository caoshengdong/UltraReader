#pragma once

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

struct fpdf_document_t__;

namespace ultrapdf {

struct Image {
    int width = 0;
    int height = 0;
    std::vector<std::uint8_t> bgra;
};

struct PageSize {
    float width = 0;
    float height = 0;
};

class PdfDocument {
public:
    PdfDocument();
    ~PdfDocument();

    PdfDocument(const PdfDocument &) = delete;
    PdfDocument &operator=(const PdfDocument &) = delete;

    bool open(const std::filesystem::path &path, std::string &error);
    void close();
    int pageCount() const;
    std::string title() const;
    const std::filesystem::path &path() const;
    std::vector<PageSize> pageSizes() const;
    Image render(int page, int viewportWidth, int viewportHeight, int rotation,
                 float zoom, float pixelRatio, std::string &error) const;

private:
    fpdf_document_t__ *document_ = nullptr;
    std::filesystem::path path_;
};

} // namespace ultrapdf
