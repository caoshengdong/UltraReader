#pragma once

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>
#include <string_view>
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

// 0..1 of the page as it is shown without extra rotation, from its top left corner.
struct PagePoint {
    float x = 0;
    float y = 0;
};

struct PageRect {
    float x = 0;
    float y = 0;
    float width = 0;
    float height = 0;
};

struct OutlineItem {
    std::string title;
    int page = -1;
    int depth = 0;
};

struct TextMatch {
    std::vector<PageRect> rects;
    // The words around the match, to recognize it in a list.
    std::string before;
    std::string text;
    std::string after;
};

struct TextSelection {
    std::string text;
    std::vector<PageRect> rects;
};

// A link leads to a page of the document or to an address outside it.
struct PageLink {
    int page = -1;
    std::string address;
};

enum class PageColors { Original, Sepia, Dark };

// Recolors a rendered page for reading. Dark keeps the hue of colored content.
void applyPageColors(Image &image, PageColors colors);

class PdfDocument {
public:
    PdfDocument();
    ~PdfDocument();

    PdfDocument(const PdfDocument &) = delete;
    PdfDocument &operator=(const PdfDocument &) = delete;

    // An open document stays open when another one cannot be opened.
    bool open(const std::filesystem::path &path, std::string &error, const std::string &password = {});
    void close();
    int pageCount() const;
    std::string title() const;
    const std::filesystem::path &path() const;
    std::vector<PageSize> pageSizes() const;
    Image render(int page, int viewportWidth, int viewportHeight, int rotation,
                 float zoom, float pixelRatio, std::string &error) const;
    std::vector<OutlineItem> outline() const;
    std::vector<TextMatch> search(int page, const std::string &query) const;
    // The text between two points in reading order, or the word at the first one.
    TextSelection select(int page, PagePoint from, PagePoint to, bool word) const;
    std::optional<PageLink> linkAt(int page, PagePoint point) const;

private:
    fpdf_document_t__ *document_ = nullptr;
    std::filesystem::path path_;
};

} // namespace ultrapdf
