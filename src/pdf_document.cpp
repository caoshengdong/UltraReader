#include "pdf_document.h"

#include "unicode.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <mutex>
#include <set>
#include <utility>

#include <fpdf_doc.h>
#include <fpdf_text.h>
#include <fpdfview.h>

namespace ultrapdf {
namespace {

void initializeLibrary() {
    static std::once_flag once;
    std::call_once(once, [] {
        FPDF_LIBRARY_CONFIG config{};
        config.version = 2;
        FPDF_InitLibraryWithConfig(&config);
    });
}

std::string lastError() {
    switch (FPDF_GetLastError()) {
    case FPDF_ERR_SUCCESS:
        return "无法打开 PDF";
    case FPDF_ERR_FILE:
        return "找不到文件，或文件无法读取";
    case FPDF_ERR_FORMAT:
        return "文件不是有效的 PDF，或 PDF 已损坏";
    case FPDF_ERR_PASSWORD:
        return "需要密码才能打开这个 PDF";
    case FPDF_ERR_SECURITY:
        return "PDF 的安全设置不受支持";
    case FPDF_ERR_PAGE:
        return "PDF 页面不存在或无法读取";
    default:
        return "PDF 渲染失败";
    }
}

// Page positions are measured on a square this wide, which hides the page's own box and rotation.
constexpr int pageUnits = 100'000;
constexpr std::size_t maximumOutlineItems = 10'000;
constexpr int maximumOutlineDepth = 32;
constexpr int snippetLength = 24;

class Page {
public:
    Page(FPDF_DOCUMENT document, int index)
        : page_(document && index >= 0 && index < FPDF_GetPageCount(document) ? FPDF_LoadPage(document, index)
                                                                             : nullptr) {}
    ~Page() {
        if (page_)
            FPDF_ClosePage(page_);
    }
    Page(const Page &) = delete;
    Page &operator=(const Page &) = delete;

    explicit operator bool() const { return page_ != nullptr; }
    FPDF_PAGE get() const { return page_; }

    PageRect rect(double left, double top, double right, double bottom) const {
        int x0 = 0, y0 = 0, x1 = 0, y1 = 0;
        FPDF_PageToDevice(page_, 0, 0, pageUnits, pageUnits, 0, left, top, &x0, &y0);
        FPDF_PageToDevice(page_, 0, 0, pageUnits, pageUnits, 0, right, bottom, &x1, &y1);
        constexpr float unit = 1.0f / pageUnits;
        return {std::min(x0, x1) * unit, std::min(y0, y1) * unit, std::abs(x1 - x0) * unit, std::abs(y1 - y0) * unit};
    }

    std::pair<double, double> position(PagePoint point) const {
        double x = 0, y = 0;
        FPDF_DeviceToPage(page_, 0, 0, pageUnits, pageUnits, 0, static_cast<int>(point.x * pageUnits),
                          static_cast<int>(point.y * pageUnits), &x, &y);
        return {x, y};
    }

private:
    FPDF_PAGE page_;
};

class PageText {
public:
    explicit PageText(const Page &page) : page_(page), text_(page ? FPDFText_LoadPage(page.get()) : nullptr) {}
    ~PageText() {
        if (text_)
            FPDFText_ClosePage(text_);
    }
    PageText(const PageText &) = delete;
    PageText &operator=(const PageText &) = delete;

    explicit operator bool() const { return text_ != nullptr; }
    FPDF_TEXTPAGE get() const { return text_; }
    int count() const { return std::max(0, FPDFText_CountChars(text_)); }

    std::u16string text(int start, int length) const {
        start = std::max(0, start);
        length = std::min(length, count() - start);
        if (length <= 0)
            return {};
        std::vector<unsigned short> buffer(static_cast<std::size_t>(length) + 1);
        const int written = FPDFText_GetText(text_, start, length, buffer.data());
        std::u16string result;
        for (int i = 0; i + 1 < written; ++i)
            result.push_back(static_cast<char16_t>(buffer[i]));
        return result;
    }

    std::vector<PageRect> rects(int start, int length) const {
        std::vector<PageRect> result;
        const int rectCount = FPDFText_CountRects(text_, start, length);
        for (int i = 0; i < rectCount; ++i) {
            double left = 0, top = 0, right = 0, bottom = 0;
            if (FPDFText_GetRect(text_, i, &left, &top, &right, &bottom))
                result.push_back(page_.rect(left, top, right, bottom));
        }
        return result;
    }

    // The character at a point, or the nearest one on the page.
    int characterAt(PagePoint point) const {
        const auto [x, y] = page_.position(point);
        const int exact = FPDFText_GetCharIndexAtPos(text_, x, y, 2.0, 2.0);
        if (exact >= 0)
            return exact;
        int nearest = -1;
        double nearestDistance = 0.0;
        for (int i = 0; i < count(); ++i) {
            // As high as the line, so that no letter with a descender is nearer than its neighbors.
            FS_RECTF box{};
            if (!FPDFText_GetLooseCharBox(text_, i, &box) || box.right <= box.left || box.top <= box.bottom)
                continue;
            const double left = box.left, right = box.right, bottom = box.bottom, top = box.top;
            const double dx = std::max({left - x, 0.0, x - right});
            // Lines count more than columns: beside a line, its end is meant.
            const double dy = std::max({bottom - y, 0.0, y - top}) * 4.0;
            const double distance = dx * dx + dy * dy;
            if (nearest < 0 || distance < nearestDistance) {
                nearest = i;
                nearestDistance = distance;
            }
        }
        return nearest;
    }

private:
    const Page &page_;
    FPDF_TEXTPAGE text_;
};

std::string singleLine(std::u16string text) {
    std::u16string result;
    for (const char16_t c : text) {
        const bool space = c <= u' ' || c == u'\u00a0' || c == u'\ufffe' || c == u'\uffff';
        if (!space)
            result.push_back(c);
        else if (result.empty() || result.back() != u' ')
            result.push_back(u' ');
    }
    return toUtf8(result);
}

bool isWordCharacter(unsigned int c) {
    if (c < 0x80)
        return (c >= '0' && c <= '9') || (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || c == '_' || c == '\'';
    // General punctuation, CJK punctuation and full width punctuation end a word.
    return !(c == 0xa0 || (c >= 0x2000 && c <= 0x206f && c != 0x2019) || (c >= 0x3000 && c <= 0x303f) ||
             (c >= 0xff00 && c <= 0xff0f) || (c >= 0xff1a && c <= 0xff20) || c >= 0xfffe);
}

// A string that PDFium writes as UTF-16LE with a final zero.
template <typename Read> std::string readUtf16(Read read) {
    const unsigned long bytes = read(nullptr, 0UL);
    if (bytes <= sizeof(char16_t))
        return {};
    std::u16string buffer(bytes / sizeof(char16_t), u'\0');
    read(buffer.data(), bytes);
    buffer.resize(std::min(buffer.find(u'\0'), buffer.size()));
    return toUtf8(buffer);
}

} // namespace

void applyPageColors(Image &image, PageColors colors) {
    if (colors == PageColors::Original)
        return;
    using Color = std::array<int, 3>; // blue, green, red
    const bool dark = colors == PageColors::Dark;
    // What black and white become once the lightness is turned over for a dark page.
    const Color black = dark ? Color{30, 25, 24} : Color{42, 54, 67};
    const Color white = dark ? Color{220, 216, 214} : Color{217, 236, 246};
    for (std::size_t i = 0; i + 3 < image.bgra.size(); i += 4) {
        std::uint8_t *pixel = image.bgra.data() + i;
        const auto [darkest, lightest] = std::minmax({pixel[0], pixel[1], pixel[2]});
        const int turn = dark ? 255 - darkest - lightest : 0;
        for (int channel = 0; channel < 3; ++channel) {
            const int value = std::clamp(pixel[channel] + turn, 0, 255);
            pixel[channel] = static_cast<std::uint8_t>(
                black[channel] + (white[channel] - black[channel]) * value / 255);
        }
    }
}

PdfDocument::PdfDocument() {
    initializeLibrary();
}

PdfDocument::~PdfDocument() {
    close();
}

bool PdfDocument::open(const std::filesystem::path &path, std::string &error, const std::string &password) {
    FPDF_DOCUMENT opened = FPDF_LoadDocument(path.string().c_str(), password.empty() ? nullptr : password.c_str());
    if (!opened) {
        error = !password.empty() && FPDF_GetLastError() == FPDF_ERR_PASSWORD ? "密码不正确，请重新输入" : lastError();
        return false;
    }
    if (FPDF_GetPageCount(opened) <= 0) {
        FPDF_CloseDocument(opened);
        error = "PDF 没有可以显示的页面";
        return false;
    }
    close();
    document_ = opened;
    path_ = path;
    return true;
}

void PdfDocument::close() {
    if (document_) {
        FPDF_CloseDocument(document_);
        document_ = nullptr;
    }
    path_.clear();
}

int PdfDocument::pageCount() const {
    return document_ ? FPDF_GetPageCount(document_) : 0;
}

std::string PdfDocument::title() const {
    if (!document_)
        return {};
    const std::string title = readUtf16([&](void *buffer, unsigned long size) {
        return FPDF_GetMetaText(document_, "Title", buffer, size);
    });
    return title.empty() ? path_.filename().string() : title;
}

const std::filesystem::path &PdfDocument::path() const {
    return path_;
}

std::vector<PageSize> PdfDocument::pageSizes() const {
    std::vector<PageSize> sizes;
    if (!document_)
        return sizes;
    sizes.reserve(pageCount());
    for (int i = 0; i < pageCount(); ++i) {
        // Reads the size only. Loading every page would take seconds for a long book.
        FS_SIZEF size{};
        if (!FPDF_GetPageSizeByIndexF(document_, i, &size) || size.width <= 0 || size.height <= 0)
            size = {612.0f, 792.0f};
        sizes.push_back({size.width, size.height});
    }
    return sizes;
}

std::vector<OutlineItem> PdfDocument::outline() const {
    std::vector<OutlineItem> items;
    if (!document_)
        return items;
    // A damaged outline can lead back to itself.
    std::set<FPDF_BOOKMARK> seen;
    std::vector<std::pair<FPDF_BOOKMARK, int>> pending{{FPDFBookmark_GetFirstChild(document_, nullptr), 0}};
    while (!pending.empty() && items.size() < maximumOutlineItems) {
        const auto [bookmark, depth] = pending.back();
        pending.pop_back();
        if (!bookmark || !seen.insert(bookmark).second)
            continue;
        pending.emplace_back(FPDFBookmark_GetNextSibling(document_, bookmark), depth);
        if (depth < maximumOutlineDepth)
            pending.emplace_back(FPDFBookmark_GetFirstChild(document_, bookmark), depth + 1);

        FPDF_DEST destination = FPDFBookmark_GetDest(document_, bookmark);
        if (!destination) {
            if (FPDF_ACTION action = FPDFBookmark_GetAction(bookmark))
                destination = FPDFAction_GetDest(document_, action);
        }
        const std::string title = readUtf16([&](void *buffer, unsigned long size) {
            return FPDFBookmark_GetTitle(bookmark, buffer, size);
        });
        items.push_back({title, destination ? FPDFDest_GetDestPageIndex(document_, destination) : -1, depth});
    }
    return items;
}

std::vector<TextMatch> PdfDocument::search(int pageNumber, const std::string &query) const {
    std::vector<TextMatch> matches;
    const std::u16string wanted = toUtf16(query);
    const Page page(document_, pageNumber);
    const PageText text(page);
    if (wanted.empty() || !text)
        return matches;
    FPDF_SCHHANDLE search = FPDFText_FindStart(
        text.get(), reinterpret_cast<FPDF_WIDESTRING>(wanted.c_str()), 0, 0);
    if (!search)
        return matches;
    while (FPDFText_FindNext(search)) {
        const int start = FPDFText_GetSchResultIndex(search);
        const int length = FPDFText_GetSchCount(search);
        if (length <= 0)
            break;
        const int before = std::max(0, start - snippetLength);
        matches.push_back({text.rects(start, length), singleLine(text.text(before, start - before)),
                           singleLine(text.text(start, length)),
                           singleLine(text.text(start + length, snippetLength * 2))});
    }
    FPDFText_FindClose(search);
    return matches;
}

TextSelection PdfDocument::select(int pageNumber, PagePoint from, PagePoint to, bool word) const {
    const Page page(document_, pageNumber);
    const PageText text(page);
    if (!text)
        return {};
    int first = text.characterAt(from);
    int last = word ? first : text.characterAt(to);
    if (first < 0 || last < 0)
        return {};
    if (first > last)
        std::swap(first, last);
    if (word) {
        const auto inWord = [&](int index) { return isWordCharacter(FPDFText_GetUnicode(text.get(), index)); };
        if (inWord(first)) {
            while (first > 0 && inWord(first - 1))
                --first;
            while (last + 1 < text.count() && inWord(last + 1))
                ++last;
        }
    }
    const int length = last - first + 1;
    return {toUtf8(text.text(first, length)), text.rects(first, length)};
}

std::optional<PageLink> PdfDocument::linkAt(int pageNumber, PagePoint point) const {
    const Page page(document_, pageNumber);
    if (!page)
        return std::nullopt;
    const auto [x, y] = page.position(point);
    if (FPDF_LINK link = FPDFLink_GetLinkAtPoint(page.get(), x, y)) {
        FPDF_DEST destination = FPDFLink_GetDest(document_, link);
        FPDF_ACTION action = FPDFLink_GetAction(link);
        if (!destination && action)
            destination = FPDFAction_GetDest(document_, action);
        if (destination) {
            const int target = FPDFDest_GetDestPageIndex(document_, destination);
            if (target >= 0)
                return PageLink{target, {}};
        }
        if (action && FPDFAction_GetType(action) == PDFACTION_URI) {
            const unsigned long bytes = FPDFAction_GetURIPath(document_, action, nullptr, 0);
            std::string address(bytes, '\0');
            FPDFAction_GetURIPath(document_, action, address.data(), bytes);
            address.resize(std::min(address.find('\0'), address.size()));
            if (!address.empty())
                return PageLink{-1, address};
        }
    }

    // An address written in the text, without a link of its own.
    const PageText text(page);
    if (!text)
        return std::nullopt;
    std::optional<PageLink> result;
    if (FPDF_PAGELINK links = FPDFLink_LoadWebLinks(text.get())) {
        for (int i = 0; !result && i < FPDFLink_CountWebLinks(links); ++i) {
            for (int k = 0; k < FPDFLink_CountRects(links, i); ++k) {
                double left = 0, top = 0, right = 0, bottom = 0;
                if (!FPDFLink_GetRect(links, i, k, &left, &top, &right, &bottom) || x < left || x > right ||
                    y < bottom || y > top)
                    continue;
                const int length = FPDFLink_GetURL(links, i, nullptr, 0);
                std::vector<unsigned short> buffer(std::max(1, length));
                FPDFLink_GetURL(links, i, buffer.data(), length);
                std::u16string address(buffer.begin(), buffer.end());
                address.resize(std::min(address.find(u'\0'), address.size()));
                result = PageLink{-1, toUtf8(address)};
                break;
            }
        }
        FPDFLink_CloseWebLinks(links);
    }
    return result;
}

Image PdfDocument::render(int pageNumber, int viewportWidth, int viewportHeight,
                          int rotation, float zoom, float pixelRatio,
                          std::string &error) const {
    if (!document_ || pageNumber < 0 || pageNumber >= pageCount()) {
        error = "没有可渲染的 PDF 页面";
        return {};
    }

    FPDF_PAGE page = FPDF_LoadPage(document_, pageNumber);
    if (!page) {
        error = lastError();
        return {};
    }

    const int normalizedRotation = ((rotation % 360) + 360) % 360;
    const bool sideways = normalizedRotation == 90 || normalizedRotation == 270;
    const float pageWidth = static_cast<float>(FPDF_GetPageWidth(page));
    const float pageHeight = static_cast<float>(FPDF_GetPageHeight(page));
    const float orientedWidth = sideways ? pageHeight : pageWidth;
    const float orientedHeight = sideways ? pageWidth : pageHeight;
    const float fit = std::min(viewportWidth / orientedWidth, viewportHeight / orientedHeight);
    const float scale = std::clamp(fit * std::clamp(zoom, 0.5f, 4.0f) * pixelRatio,
                                   0.1f, 16.0f);

    Image image;
    image.width = std::max(1, static_cast<int>(std::ceil(orientedWidth * scale)));
    image.height = std::max(1, static_cast<int>(std::ceil(orientedHeight * scale)));
    if (image.width > 8192 || image.height > 8192 ||
        static_cast<std::size_t>(image.width) * image.height > 32'000'000) {
        FPDF_ClosePage(page);
        error = "页面尺寸过大，请缩小后再试";
        return {};
    }

    FPDF_BITMAP bitmap = FPDFBitmap_CreateEx(image.width, image.height, FPDFBitmap_BGRA,
                                             nullptr, image.width * 4);
    if (!bitmap) {
        FPDF_ClosePage(page);
        error = "无法分配页面图像";
        return {};
    }
    FPDFBitmap_FillRect(bitmap, 0, 0, image.width, image.height, 0xffffffff);
    FPDF_RenderPageBitmap(bitmap, page, 0, 0, image.width, image.height,
                          normalizedRotation / 90, FPDF_LCD_TEXT | FPDF_ANNOT);

    const int stride = FPDFBitmap_GetStride(bitmap);
    const auto *pixels = static_cast<const std::uint8_t *>(FPDFBitmap_GetBuffer(bitmap));
    image.bgra.resize(static_cast<std::size_t>(image.width) * image.height * 4);
    for (int y = 0; y < image.height; ++y) {
        std::copy_n(pixels + static_cast<std::size_t>(y) * stride,
                    static_cast<std::size_t>(image.width) * 4,
                    image.bgra.begin() + static_cast<std::size_t>(y) * image.width * 4);
    }

    FPDFBitmap_Destroy(bitmap);
    FPDF_ClosePage(page);
    return image;
}

} // namespace ultrapdf
