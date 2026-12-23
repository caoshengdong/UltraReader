#include "pdf_document.h"

#include <algorithm>
#include <cmath>
#include <mutex>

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
        return "暂不支持受密码保护的 PDF";
    case FPDF_ERR_SECURITY:
        return "PDF 的安全设置不受支持";
    case FPDF_ERR_PAGE:
        return "PDF 页面不存在或无法读取";
    default:
        return "PDF 渲染失败";
    }
}

} // namespace

PdfDocument::PdfDocument() {
    initializeLibrary();
}

PdfDocument::~PdfDocument() {
    close();
}

bool PdfDocument::open(const std::filesystem::path &path, std::string &error) {
    close();
    document_ = FPDF_LoadDocument(path.string().c_str(), nullptr);
    if (!document_) {
        error = lastError();
        return false;
    }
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
    const unsigned long bytes = FPDF_GetMetaText(document_, "Title", nullptr, 0);
    if (bytes <= sizeof(char16_t))
        return path_.filename().string();
    std::vector<char16_t> buffer(bytes / sizeof(char16_t));
    FPDF_GetMetaText(document_, "Title", buffer.data(), bytes);
    std::string result;
    for (const char16_t c : buffer) {
        if (!c)
            break;
        const std::uint32_t codepoint = c;
        if (codepoint < 0x80) {
            result.push_back(static_cast<char>(codepoint));
        } else if (codepoint < 0x800) {
            result.push_back(static_cast<char>(0xc0 | (codepoint >> 6)));
            result.push_back(static_cast<char>(0x80 | (codepoint & 0x3f)));
        } else {
            result.push_back(static_cast<char>(0xe0 | (codepoint >> 12)));
            result.push_back(static_cast<char>(0x80 | ((codepoint >> 6) & 0x3f)));
            result.push_back(static_cast<char>(0x80 | (codepoint & 0x3f)));
        }
    }
    return result.empty() ? path_.filename().string() : result;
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
        FPDF_PAGE page = FPDF_LoadPage(document_, i);
        if (!page) {
            sizes.push_back({});
            continue;
        }
        sizes.push_back({static_cast<float>(FPDF_GetPageWidth(page)),
                         static_cast<float>(FPDF_GetPageHeight(page))});
        FPDF_ClosePage(page);
    }
    return sizes;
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
