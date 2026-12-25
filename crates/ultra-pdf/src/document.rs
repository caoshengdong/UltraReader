//! An open PDF and what PDFium tells about it.

use std::collections::HashSet;
use std::ffi::{CString, c_int, c_ulong, c_void};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null, null_mut};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::time::{Duration, Instant};

use crate::unicode::{to_utf8, to_utf16};
use crate::{
    Image, MAXIMUM_IMAGE_PIXELS, MAXIMUM_IMAGE_SIDE, OutlineItem, PageColors, PageLink, PagePoint, PageRect,
    PageSize, PixelOrder, SearchResults, TextMatch, TextSelection, apply_page_colors, json, sys,
};

/// The lock on PDFium, which the whole process shares. Whoever holds one may call PDFium, and
/// the library is set up by then.
pub(crate) struct Pdfium {
    _guard: MutexGuard<'static, ()>,
}

pub(crate) fn pdfium() -> Pdfium {
    static LOCK: Mutex<()> = Mutex::new(());
    static LIBRARY: Once = Once::new();
    // The lock guards no data of its own that a panic could have left half changed.
    let guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    LIBRARY.call_once(|| {
        let config = sys::LibraryConfig {
            version: 2,
            user_font_paths: null(),
            isolate: null_mut(),
            v8_embedder_slot: 0,
            platform: null_mut(),
            renderer_type: 0,
            font_library_type: 0,
            brotli_enabled: 0,
            isolate_per_document: 0,
        };
        // SAFETY: the lock is held, and the configuration is read during the call only.
        unsafe { sys::FPDF_InitLibraryWithConfig(&config) };
    });
    Pdfium { _guard: guard }
}

fn error_text(code: c_ulong) -> &'static str {
    match code {
        sys::FPDF_ERR_SUCCESS => "无法打开 PDF",
        sys::FPDF_ERR_FILE => "找不到文件，或文件无法读取",
        sys::FPDF_ERR_FORMAT => "文件不是有效的 PDF，或 PDF 已损坏",
        sys::FPDF_ERR_PASSWORD => "需要密码才能打开这个 PDF",
        sys::FPDF_ERR_SECURITY => "PDF 的安全设置不受支持",
        sys::FPDF_ERR_PAGE => "PDF 页面不存在或无法读取",
        _ => "PDF 渲染失败",
    }
}

fn last_error(_pdfium: &Pdfium) -> c_ulong {
    // SAFETY: the lock is held.
    unsafe { sys::FPDF_GetLastError() }
}

// Page positions are measured on a square this wide, which hides the page's own box and rotation.
const PAGE_UNITS: c_int = 100_000;
const MAXIMUM_OUTLINE_ITEMS: usize = 10_000;
const MAXIMUM_OUTLINE_DEPTH: i32 = 32;
const SNIPPET_LENGTH: c_int = 24;

/// How long [`Document::search_from`] goes on to further pages, so that pages can be drawn in
/// between.
pub const SEARCH_TIME: Duration = Duration::from_millis(30);

// The smaller and the larger of two as C++ tells them, so that every size comes out as it did
// there: the first of two that are equal or cannot be compared.
fn lesser<T: PartialOrd>(a: T, b: T) -> T {
    if b < a { b } else { a }
}

fn greater<T: PartialOrd>(a: T, b: T) -> T {
    if a < b { b } else { a }
}

fn clamped<T: PartialOrd>(value: T, low: T, high: T) -> T {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

/// Text as C reads it: up to its first zero.
fn c_text(bytes: &[u8]) -> CString {
    let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
    CString::new(&bytes[..end]).unwrap_or_default()
}

/// UTF-16 up to its first zero.
fn until_zero(text: &[u16]) -> &[u16] {
    &text[..text.iter().position(|unit| *unit == 0).unwrap_or(text.len())]
}

/// A string that PDFium writes as UTF-16LE with a final zero. `read` is called with no buffer for
/// the number of bytes, then with a buffer of that size.
fn read_utf16(read: impl Fn(*mut c_void, c_ulong) -> c_ulong) -> String {
    let bytes = read(null_mut(), 0);
    if bytes <= 2 {
        return String::new();
    }
    let mut buffer = vec![0u16; (bytes / 2) as usize];
    read(buffer.as_mut_ptr().cast(), (buffer.len() * 2) as c_ulong);
    for unit in &mut buffer {
        *unit = u16::from_le(*unit);
    }
    to_utf8(until_zero(&buffer))
}

fn single_line(text: &[u16]) -> String {
    const SPACE: u16 = b' ' as u16;
    let mut result: Vec<u16> = Vec::with_capacity(text.len());
    for &c in text {
        let space = c <= SPACE || c == 0x00a0 || c == 0xfffe || c == 0xffff;
        if !space {
            result.push(c);
        } else if result.last() != Some(&SPACE) {
            result.push(SPACE);
        }
    }
    to_utf8(&result)
}

fn is_word_character(c: u32) -> bool {
    if c < 0x80 {
        return matches!(c as u8, b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'\'');
    }
    // General punctuation, CJK punctuation and full width punctuation end a word.
    !(c == 0xa0
        || ((0x2000..=0x206f).contains(&c) && c != 0x2019)
        || (0x3000..=0x303f).contains(&c)
        || (0xff00..=0xff0f).contains(&c)
        || (0xff1a..=0xff20).contains(&c)
        || c >= 0xfffe)
}

/// A loaded page, closed when it is dropped. It lives no longer than the lock and its document.
struct Page<'a> {
    handle: NonNull<sys::Page>,
    _held: PhantomData<(&'a Pdfium, &'a Document)>,
}

impl<'a> Page<'a> {
    /// The page, or none where the document has no such page.
    fn load(pdfium: &'a Pdfium, document: &'a Document, index: i32) -> Option<Self> {
        if index < 0 || index >= document.count(pdfium) {
            return None;
        }
        Self::load_any(pdfium, document, index)
    }

    fn load_any(_pdfium: &'a Pdfium, document: &'a Document, index: i32) -> Option<Self> {
        // SAFETY: the lock is held and the document is open.
        let handle = NonNull::new(unsafe { sys::FPDF_LoadPage(document.handle.as_ptr(), index) })?;
        Some(Self { handle, _held: PhantomData })
    }

    fn get(&self) -> *mut sys::Page {
        self.handle.as_ptr()
    }

    fn rect(&self, left: f64, top: f64, right: f64, bottom: f64) -> PageRect {
        let (mut x0, mut y0, mut x1, mut y1) = (0, 0, 0, 0);
        // SAFETY: the page is loaded, and the results are written to the integers given.
        unsafe {
            sys::FPDF_PageToDevice(self.get(), 0, 0, PAGE_UNITS, PAGE_UNITS, 0, left, top, &mut x0, &mut y0);
            sys::FPDF_PageToDevice(self.get(), 0, 0, PAGE_UNITS, PAGE_UNITS, 0, right, bottom, &mut x1, &mut y1);
        }
        const UNIT: f32 = 1.0 / PAGE_UNITS as f32;
        PageRect {
            x: x0.min(x1) as f32 * UNIT,
            y: y0.min(y1) as f32 * UNIT,
            width: x1.wrapping_sub(x0).wrapping_abs() as f32 * UNIT,
            height: y1.wrapping_sub(y0).wrapping_abs() as f32 * UNIT,
        }
    }

    /// A point of the shown page in the page's own measure.
    fn position(&self, point: PagePoint) -> (f64, f64) {
        let (mut x, mut y) = (0.0, 0.0);
        // SAFETY: the page is loaded, and the results are written to the numbers given.
        unsafe {
            sys::FPDF_DeviceToPage(self.get(), 0, 0, PAGE_UNITS, PAGE_UNITS, 0,
                                   (point.x * PAGE_UNITS as f32) as c_int,
                                   (point.y * PAGE_UNITS as f32) as c_int, &mut x, &mut y);
        }
        (x, y)
    }
}

impl Drop for Page<'_> {
    fn drop(&mut self) {
        // SAFETY: the page was loaded and is closed once; the lock is held for as long as it lives.
        unsafe { sys::FPDF_ClosePage(self.get()) };
    }
}

/// The text of a loaded page.
struct PageText<'a> {
    page: &'a Page<'a>,
    handle: NonNull<sys::TextPage>,
}

impl<'a> PageText<'a> {
    fn load(page: &'a Page<'a>) -> Option<Self> {
        // SAFETY: the page is loaded.
        let handle = NonNull::new(unsafe { sys::FPDFText_LoadPage(page.get()) })?;
        Some(Self { page, handle })
    }

    fn get(&self) -> *mut sys::TextPage {
        self.handle.as_ptr()
    }

    fn count(&self) -> i32 {
        // SAFETY: the text is loaded.
        unsafe { sys::FPDFText_CountChars(self.get()) }.max(0)
    }

    fn unicode(&self, index: i32) -> u32 {
        // SAFETY: the text is loaded; PDFium answers 0 for an index out of range.
        unsafe { sys::FPDFText_GetUnicode(self.get(), index) }
    }

    fn text(&self, start: i32, length: i32) -> Vec<u16> {
        let start = start.max(0);
        let length = length.min(self.count() - start);
        if length <= 0 {
            return Vec::new();
        }
        let mut buffer = vec![0u16; length as usize + 1];
        // SAFETY: the buffer has room for `length` characters and the final zero.
        let written = unsafe { sys::FPDFText_GetText(self.get(), start, length, buffer.as_mut_ptr()) };
        // Without the final zero, which is counted.
        buffer.truncate((written.max(1) as usize - 1).min(length as usize + 1));
        buffer
    }

    fn rects(&self, start: i32, length: i32) -> Vec<PageRect> {
        let mut result = Vec::new();
        // SAFETY: the text is loaded.
        let count = unsafe { sys::FPDFText_CountRects(self.get(), start, length) };
        for index in 0..count {
            let (mut left, mut top, mut right, mut bottom) = (0.0, 0.0, 0.0, 0.0);
            // SAFETY: the text is loaded, and the results are written to the numbers given.
            if unsafe { sys::FPDFText_GetRect(self.get(), index, &mut left, &mut top, &mut right, &mut bottom) } != 0 {
                result.push(self.page.rect(left, top, right, bottom));
            }
        }
        result
    }

    /// The character at a point, or the nearest one on the page.
    fn character_at(&self, point: PagePoint) -> i32 {
        let (x, y) = self.page.position(point);
        // SAFETY: the text is loaded.
        let exact = unsafe { sys::FPDFText_GetCharIndexAtPos(self.get(), x, y, 2.0, 2.0) };
        if exact >= 0 {
            return exact;
        }
        let mut nearest = -1;
        let mut nearest_distance = 0.0;
        for index in 0..self.count() {
            // As high as the line, so that no letter with a descender is nearer than its neighbors.
            let mut area = sys::RectF::default();
            // SAFETY: the text is loaded, and the result is written to the rectangle given.
            let found = unsafe { sys::FPDFText_GetLooseCharBox(self.get(), index, &mut area) } != 0;
            if !found || area.right <= area.left || area.top <= area.bottom {
                continue;
            }
            let (left, right) = (f64::from(area.left), f64::from(area.right));
            let (bottom, top) = (f64::from(area.bottom), f64::from(area.top));
            let dx = greater(greater(left - x, 0.0), x - right);
            // Lines count more than columns: beside a line, its end is meant.
            let dy = greater(greater(bottom - y, 0.0), y - top) * 4.0;
            let distance = dx * dx + dy * dy;
            if nearest < 0 || distance < nearest_distance {
                nearest = index;
                nearest_distance = distance;
            }
        }
        nearest
    }
}

impl Drop for PageText<'_> {
    fn drop(&mut self) {
        // SAFETY: the text was loaded and is closed once, before its page.
        unsafe { sys::FPDFText_ClosePage(self.get()) };
    }
}

/// A search in the text of a page, closed when it is dropped.
struct Search<'a> {
    handle: NonNull<sys::SchHandle>,
    _text: PhantomData<&'a PageText<'a>>,
}

impl Drop for Search<'_> {
    fn drop(&mut self) {
        // SAFETY: the search was started and is closed once, before its text.
        unsafe { sys::FPDFText_FindClose(self.handle.as_ptr()) };
    }
}

/// The addresses written in the text of a page, closed when dropped.
struct WebLinks<'a> {
    handle: NonNull<sys::PageLink>,
    _text: PhantomData<&'a PageText<'a>>,
}

impl Drop for WebLinks<'_> {
    fn drop(&mut self) {
        // SAFETY: the links were loaded and are closed once, before their text.
        unsafe { sys::FPDFLink_CloseWebLinks(self.handle.as_ptr()) };
    }
}

/// A bitmap of PDFium, destroyed when dropped. It draws into memory that is not its own.
struct Bitmap<'a> {
    handle: NonNull<sys::Bitmap>,
    _held: PhantomData<&'a Pdfium>,
}

impl Drop for Bitmap<'_> {
    fn drop(&mut self) {
        // SAFETY: the bitmap was created and is destroyed once.
        unsafe { sys::FPDFBitmap_Destroy(self.handle.as_ptr()) };
    }
}

/// A PDF without text of its own to show: a page with a line in each of the standard fonts, none
/// of which it carries.
fn warm_up_pdf() -> String {
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    let mut object = |pdf: &mut String, body: &str| {
        offsets.push(pdf.len());
        *pdf += &format!("{} 0 obj\n{body}\nendobj\n", offsets.len());
    };
    let content = "BT /F1 9 Tf 4 44 Td (Warm) Tj /F2 9 Tf 0 -14 Td (up) Tj /F3 9 Tf 0 -14 Td (now) Tj ET";
    object(&mut pdf, "<< /Type /Catalog /Pages 2 0 R >>");
    object(&mut pdf, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    object(&mut pdf, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 64 64] /Contents 4 0 R \
                      /Resources << /Font << /F1 5 0 R /F2 6 0 R /F3 7 0 R >> >> >>");
    object(&mut pdf, &format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    object(&mut pdf, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    object(&mut pdf, "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>");
    object(&mut pdf, "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>");
    let table = pdf.len();
    pdf += &format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1);
    for offset in &offsets {
        pdf += &format!("{offset:010} 00000 n \n");
    }
    pdf += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", offsets.len() + 1);
    pdf
}

/// Draws a small page of text once, so that the first page of a document does not wait for what
/// PDFium sets up on first use: the system's fonts above all.
pub fn warm_up_renderer() {
    let _pdfium = pdfium();
    let pdf = warm_up_pdf();
    // SAFETY: the lock is held. The document is read from `pdf`, which outlives it, and every
    // handle is closed before the one it came from.
    unsafe {
        let document = sys::FPDF_LoadMemDocument(pdf.as_ptr().cast(), pdf.len() as c_int, null());
        if document.is_null() {
            return;
        }
        let page = sys::FPDF_LoadPage(document, 0);
        if !page.is_null() {
            let bitmap = sys::FPDFBitmap_CreateEx(64, 64, sys::FPDFBitmap_BGRx, null_mut(), 0);
            if !bitmap.is_null() {
                sys::FPDFBitmap_FillRect(bitmap, 0, 0, 64, 64, 0xffff_ffff);
                sys::FPDF_RenderPageBitmap(bitmap, page, 0, 0, 64, 64, 0, sys::FPDF_ANNOT);
                sys::FPDFBitmap_Destroy(bitmap);
            }
            sys::FPDF_ClosePage(page);
        }
        sys::FPDF_CloseDocument(document);
    }
}

/// Why a document was not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OpenFailure {
    /// The file is missing, damaged, empty or not a PDF.
    Failed,
    /// The document is locked and no password was given.
    PasswordMissing,
    /// The document is locked and the password given does not open it.
    PasswordWrong,
}

/// A document that was not opened. `message` is for the reader, `failure` is what to go by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenError {
    pub failure: OpenFailure,
    pub message: String,
}

impl OpenError {
    /// 1 failed, 2 the document needs a password, 3 the password is wrong.
    pub fn code(&self) -> i32 {
        match self.failure {
            OpenFailure::Failed => 1,
            OpenFailure::PasswordMissing => 2,
            OpenFailure::PasswordWrong => 3,
        }
    }

    /// Whether the document would open with the right password.
    pub fn password_needed(&self) -> bool {
        self.failure != OpenFailure::Failed
    }
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for OpenError {}

// The fields of a form are no part of the page's content: PDFium draws them apart, and needs
// this to do so. Nothing is filled in here, so no callback is set.
struct Forms {
    handle: NonNull<sys::FormHandle>,
    // PDFium keeps the address of this for as long as the handle lives.
    _info: Box<sys::FormFillInfo>,
}

/// An open PDF. Dropping it closes the file.
pub struct Document {
    handle: NonNull<sys::Document>,
    // What draws the fields of a form. None for a document without one.
    forms: Option<Forms>,
    path: PathBuf,
}

// SAFETY: the handles are only ever passed to PDFium while the process-wide lock is held, by
// whichever thread, and nothing else of a document changes once it is open.
unsafe impl Send for Document {}
unsafe impl Sync for Document {}

impl Drop for Document {
    fn drop(&mut self) {
        let _pdfium = pdfium();
        // SAFETY: the lock is held, and both handles are closed once: the form before the
        // document it belongs to.
        unsafe {
            if let Some(forms) = self.forms.take() {
                sys::FPDFDOC_ExitFormFillEnvironment(forms.handle.as_ptr());
            }
            sys::FPDF_CloseDocument(self.handle.as_ptr());
        }
    }
}

impl std::fmt::Debug for Document {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Document").field("path", &self.path).finish_non_exhaustive()
    }
}

impl Document {
    /// Opens the PDF at `path`. An empty password is none.
    pub fn open(path: impl AsRef<Path>, password: &str) -> Result<Self, OpenError> {
        let path = path.as_ref();
        #[cfg(unix)]
        let file = c_text(std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()));
        #[cfg(not(unix))]
        let file = c_text(path.to_string_lossy().as_bytes());
        let secret = c_text(password.as_bytes());

        let pdfium = pdfium();
        // SAFETY: the lock is held, and both texts end with a zero.
        let opened = unsafe {
            sys::FPDF_LoadDocument(file.as_ptr(), if password.is_empty() { null() } else { secret.as_ptr() })
        };
        let Some(handle) = NonNull::new(opened) else {
            let code = last_error(&pdfium);
            let failure = match (code == sys::FPDF_ERR_PASSWORD, password.is_empty()) {
                (false, _) => OpenFailure::Failed,
                (true, true) => OpenFailure::PasswordMissing,
                (true, false) => OpenFailure::PasswordWrong,
            };
            let message = if failure == OpenFailure::PasswordWrong { "密码不正确，请重新输入" } else { error_text(code) };
            return Err(OpenError { failure, message: message.to_owned() });
        };
        // From here on the document is closed when it is dropped, which waits for the lock.
        let mut document = Self { handle, forms: None, path: path.to_owned() };
        if document.count(&pdfium) <= 0 {
            drop(pdfium);
            return Err(OpenError { failure: OpenFailure::Failed, message: "PDF 没有可以显示的页面".to_owned() });
        }
        // SAFETY: the lock is held and the document is open. The information lives in a box
        // that the document keeps for as long as the handle.
        unsafe {
            if sys::FPDF_GetFormType(handle.as_ptr()) != sys::FORMTYPE_NONE {
                let mut info = Box::new(sys::FormFillInfo::new(1));
                let forms = sys::FPDFDOC_InitFormFillEnvironment(handle.as_ptr(), &mut *info);
                document.forms = NonNull::new(forms).map(|handle| Forms { handle, _info: info });
            }
        }
        drop(pdfium);
        Ok(document)
    }

    fn count(&self, _pdfium: &Pdfium) -> i32 {
        // SAFETY: the lock is held and the document is open.
        unsafe { sys::FPDF_GetPageCount(self.handle.as_ptr()) }
    }

    /// The number of pages.
    pub fn page_count(&self) -> i32 {
        self.count(&pdfium())
    }

    /// The title the document gives itself, or else the name of its file.
    pub fn title(&self) -> String {
        let _pdfium = pdfium();
        // SAFETY: the lock is held, the document is open, and `read_utf16` gives a buffer of the
        // size it names.
        let title = read_utf16(|buffer, size| unsafe {
            sys::FPDF_GetMetaText(self.handle.as_ptr(), c"Title".as_ptr(), buffer, size)
        });
        if title.is_empty() {
            self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
        } else {
            title
        }
    }

    /// The file the document was opened from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The size of every page in points.
    pub fn page_sizes(&self) -> Vec<PageSize> {
        let pdfium = pdfium();
        let count = self.count(&pdfium);
        let mut sizes = Vec::with_capacity(count.max(0) as usize);
        for index in 0..count {
            // Reads the size only. Loading every page would take seconds for a long book.
            let mut size = sys::SizeF::default();
            // SAFETY: the lock is held, the document is open, and the result is written to `size`.
            let known = unsafe { sys::FPDF_GetPageSizeByIndexF(self.handle.as_ptr(), index, &mut size) } != 0;
            if !known || size.width <= 0.0 || size.height <= 0.0 {
                size = sys::SizeF { width: 612.0, height: 792.0 };
            }
            sizes.push(PageSize { width: size.width, height: size.height });
        }
        sizes
    }

    /// The page on white paper, opaque, as large as fits into the viewport, times `zoom` (0.5 to
    /// 4) and `pixel_ratio`, within [`MAXIMUM_IMAGE_SIDE`] and [`MAXIMUM_IMAGE_PIXELS`]. PDFium
    /// writes the bytes in the order asked for: turning them over afterwards would pass over a
    /// large page once more. `rotation` is in degrees clockwise.
    #[allow(clippy::too_many_arguments)]
    pub fn render(&self, page: i32, viewport_width: i32, viewport_height: i32, rotation: i32, zoom: f32,
                  pixel_ratio: f32, order: PixelOrder) -> Result<Image, String> {
        self.render_locked(&pdfium(), page, viewport_width, viewport_height, rotation, zoom, pixel_ratio, order)
    }

    /// The page as the interface shows it: red first, at the size that fits, in the page colors
    /// of that number (see [`PageColors::from_index`]).
    pub fn render_page(&self, page: i32, viewport_width: i32, viewport_height: i32, rotation: i32,
                       pixel_ratio: f32, colors: i32) -> Result<Image, String> {
        let mut image =
            self.render(page, viewport_width, viewport_height, rotation, 1.0, pixel_ratio, PixelOrder::Rgba)?;
        // Not under the lock: the colors are no work of PDFium's.
        apply_page_colors(&mut image, PageColors::from_index(colors));
        Ok(image)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_locked(&self, pdfium: &Pdfium, page_number: i32, viewport_width: i32, viewport_height: i32,
                     rotation: i32, zoom: f32, pixel_ratio: f32, order: PixelOrder) -> Result<Image, String> {
        if page_number < 0 || page_number >= self.count(pdfium) {
            return Err("没有可渲染的 PDF 页面".to_owned());
        }
        let Some(page) = Page::load_any(pdfium, self, page_number) else {
            return Err(error_text(last_error(pdfium)).to_owned());
        };

        let normalized_rotation = rotation.rem_euclid(360);
        let sideways = normalized_rotation == 90 || normalized_rotation == 270;
        // SAFETY: the page is loaded.
        let (page_width, page_height) =
            unsafe { (sys::FPDF_GetPageWidth(page.get()) as f32, sys::FPDF_GetPageHeight(page.get()) as f32) };
        let oriented_width = if sideways { page_height } else { page_width };
        let oriented_height = if sideways { page_width } else { page_height };
        let fit = lesser(viewport_width as f32 / oriented_width, viewport_height as f32 / oriented_height);
        let mut scale = clamped(fit * clamped(zoom, 0.5, 4.0) * pixel_ratio, 0.1, 16.0);
        // A page larger than the limits is drawn with fewer pixels instead of not at all.
        scale = lesser(scale, MAXIMUM_IMAGE_SIDE as f32 / oriented_width);
        scale = lesser(scale, MAXIMUM_IMAGE_SIDE as f32 / oriented_height);
        scale = lesser(scale, (MAXIMUM_IMAGE_PIXELS as f32 / (oriented_width * oriented_height)).sqrt());

        let width = ((oriented_width * scale).ceil() as i32).clamp(1, MAXIMUM_IMAGE_SIDE);
        let height = ((oriented_height * scale).ceil() as i32).clamp(1, MAXIMUM_IMAGE_SIDE);
        // PDFium draws into the image itself: a page is tens of megabytes, too many to copy.
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        // The paper is opaque, so nothing needs blending with what is behind the page: PDFium
        // draws into a bitmap without alpha several times as fast where a page is mostly text.
        // The fourth byte stays as the white paper set it, 255.
        // SAFETY: the lock is held. `pixels` has `height` rows of `width * 4` bytes, and it is
        // neither moved nor read before the bitmap that writes to it is destroyed.
        let created =
            unsafe { sys::FPDFBitmap_CreateEx(width, height, sys::FPDFBitmap_BGRx, pixels.as_mut_ptr().cast(), width * 4) };
        let Some(handle) = NonNull::new(created) else {
            return Err("无法分配页面图像".to_owned());
        };
        let bitmap = Bitmap { handle, _held: PhantomData::<&Pdfium> };
        // No text smoothed for the stripes of an LCD: its colored edges are wrong on a screen that
        // is turned, and on one with pixels too small to see, and the page colors would tint them.
        let flags = sys::FPDF_ANNOT | if order == PixelOrder::Rgba { sys::FPDF_REVERSE_BYTE_ORDER } else { 0 };
        // SAFETY: the lock is held; the bitmap, the page and the form belong to this document
        // and are alive.
        unsafe {
            sys::FPDFBitmap_FillRect(bitmap.handle.as_ptr(), 0, 0, width, height, 0xffff_ffff);
            sys::FPDF_RenderPageBitmap(bitmap.handle.as_ptr(), page.get(), 0, 0, width, height,
                                       normalized_rotation / 90, flags);
            if let Some(forms) = &self.forms {
                sys::FORM_OnAfterLoadPage(page.get(), forms.handle.as_ptr());
                sys::FPDF_FFLDraw(forms.handle.as_ptr(), bitmap.handle.as_ptr(), page.get(), 0, 0, width, height,
                                  normalized_rotation / 90, flags);
                sys::FORM_OnBeforeClosePage(page.get(), forms.handle.as_ptr());
            }
        }
        drop(bitmap);
        drop(page);
        Ok(Image { width: width as u32, height: height as u32, pixels, order })
    }

    /// The headings of the document in reading order.
    pub fn outline(&self) -> Vec<OutlineItem> {
        let _pdfium = pdfium();
        let document = self.handle.as_ptr();
        let mut items = Vec::new();
        // A damaged outline can lead back to itself.
        let mut seen = HashSet::new();
        // SAFETY (for the whole function): the lock is held and the document is open; a
        // bookmark, action or destination belongs to the document and is not null where used.
        let mut pending = vec![(unsafe { sys::FPDFBookmark_GetFirstChild(document, null_mut()) }, 0)];
        while items.len() < MAXIMUM_OUTLINE_ITEMS {
            let Some((bookmark, depth)) = pending.pop() else {
                break;
            };
            if bookmark.is_null() || !seen.insert(bookmark) {
                continue;
            }
            pending.push((unsafe { sys::FPDFBookmark_GetNextSibling(document, bookmark) }, depth));
            if depth < MAXIMUM_OUTLINE_DEPTH {
                pending.push((unsafe { sys::FPDFBookmark_GetFirstChild(document, bookmark) }, depth + 1));
            }

            let mut destination = unsafe { sys::FPDFBookmark_GetDest(document, bookmark) };
            if destination.is_null() {
                let action = unsafe { sys::FPDFBookmark_GetAction(bookmark) };
                if !action.is_null() {
                    destination = unsafe { sys::FPDFAction_GetDest(document, action) };
                }
            }
            let title = read_utf16(|buffer, size| unsafe { sys::FPDFBookmark_GetTitle(bookmark, buffer, size) });
            let page = if destination.is_null() {
                -1
            } else {
                unsafe { sys::FPDFDest_GetDestPageIndex(document, destination) }
            };
            items.push(OutlineItem { title, page, depth });
        }
        items
    }

    /// Where `query` is on a page, whatever its case.
    pub fn search(&self, page: i32, query: &str) -> Vec<TextMatch> {
        self.search_locked(&pdfium(), page, &to_utf16(query.as_bytes()))
    }

    /// Searches from `page` on for as long as `time` allows, and one page at the least.
    pub fn search_from(&self, query: &str, page: i32, time: Duration) -> SearchResults {
        let pdfium = pdfium();
        let end = Instant::now() + time;
        let wanted = to_utf16(query.as_bytes());
        let count = self.count(&pdfium);
        let mut matches = Vec::new();
        let mut page = page.max(0);
        loop {
            matches.extend(self.search_locked(&pdfium, page, &wanted).into_iter().map(|found| (page, found)));
            page = page.saturating_add(1);
            if page >= count || Instant::now() >= end {
                break;
            }
        }
        SearchResults { matches, next: page }
    }

    fn search_locked(&self, pdfium: &Pdfium, page_number: i32, wanted: &[u16]) -> Vec<TextMatch> {
        let mut matches = Vec::new();
        if wanted.is_empty() {
            return matches;
        }
        let Some(page) = Page::load(pdfium, self, page_number) else {
            return matches;
        };
        let Some(text) = PageText::load(&page) else {
            return matches;
        };
        // What PDFium reads ends with a zero, and at the first one.
        let mut ended: Vec<u16> = wanted.to_vec();
        ended.push(0);
        // SAFETY: the text is loaded, and `ended` ends with a zero.
        let Some(handle) = NonNull::new(unsafe { sys::FPDFText_FindStart(text.get(), ended.as_ptr(), 0, 0) }) else {
            return matches;
        };
        let search = Search { handle, _text: PhantomData };
        // SAFETY: the search is open.
        while unsafe { sys::FPDFText_FindNext(search.handle.as_ptr()) } != 0 {
            let (start, length) = unsafe {
                (sys::FPDFText_GetSchResultIndex(search.handle.as_ptr()), sys::FPDFText_GetSchCount(search.handle.as_ptr()))
            };
            if length <= 0 {
                break;
            }
            let before = (start - SNIPPET_LENGTH).max(0);
            matches.push(TextMatch {
                rects: text.rects(start, length),
                before: single_line(&text.text(before, start - before)),
                text: single_line(&text.text(start, length)),
                after: single_line(&text.text(start + length, SNIPPET_LENGTH * 2)),
            });
        }
        matches
    }

    /// The text between two points in reading order, or the word at the first one. A point with
    /// x below 0 stands for the start of the page, one with x above 1 for its end.
    pub fn select(&self, page: i32, from: PagePoint, to: PagePoint, word: bool) -> TextSelection {
        let pdfium = pdfium();
        let Some(page) = Page::load(&pdfium, self, page) else {
            return TextSelection::default();
        };
        let Some(text) = PageText::load(&page) else {
            return TextSelection::default();
        };
        // A point left of the page is the page's first character and one right of it the last: a
        // selection that goes on over several pages takes the pages between whole.
        let character_at = |point: PagePoint| {
            if point.x < 0.0 {
                0
            } else if point.x > 1.0 {
                text.count() - 1
            } else {
                text.character_at(point)
            }
        };
        let mut first = character_at(from);
        let mut last = if word { first } else { character_at(to) };
        if first < 0 || last < 0 {
            return TextSelection::default();
        }
        if first > last {
            std::mem::swap(&mut first, &mut last);
        }
        if word {
            let in_word = |index: i32| is_word_character(text.unicode(index));
            if in_word(first) {
                while first > 0 && in_word(first - 1) {
                    first -= 1;
                }
                while last + 1 < text.count() && in_word(last + 1) {
                    last += 1;
                }
            }
        }
        let length = last - first + 1;
        TextSelection { text: to_utf8(&text.text(first, length)), rects: text.rects(first, length) }
    }

    /// The part of a page that is not empty paper, with a little room around it. None for an
    /// empty page.
    pub fn content_box(&self, page: i32) -> Option<PageRect> {
        // A small image is enough to tell the margins, and quick.
        let image = self.render_locked(&pdfium(), page, 240, 240, 0, 1.0, 1.0, PixelOrder::Bgra).ok()?;
        let (width, height) = (image.width as usize, image.height as usize);
        // The paper is the color of the corners, where nothing is printed as a rule.
        let paper = [i32::from(image.pixels[0]), i32::from(image.pixels[1]), i32::from(image.pixels[2])];
        let printed = |pixel: &[u8; 4]| {
            (i32::from(pixel[0]) - paper[0]).abs() + (i32::from(pixel[1]) - paper[1]).abs()
                + (i32::from(pixel[2]) - paper[2]).abs() > 48
        };
        let (mut left, mut top, mut right, mut bottom) = (width, height, None, 0);
        for (y, row) in image.pixels.chunks_exact(width * 4).enumerate() {
            for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
                if !printed(pixel) {
                    continue;
                }
                left = left.min(x);
                right = Some(right.map_or(x, |right: usize| right.max(x)));
                top = top.min(y);
                bottom = y;
            }
        }
        let right = right?;
        let room = 0.015f32;
        let x = greater(0.0, left as f32 / width as f32 - room);
        let y = greater(0.0, top as f32 / height as f32 - room);
        Some(PageRect {
            x,
            y,
            width: lesser(1.0, (right + 1) as f32 / width as f32 + room) - x,
            height: lesser(1.0, (bottom + 1) as f32 / height as f32 + room) - y,
        })
    }

    /// The link at a point of a page: one of the document's own, or else an address written in
    /// the text.
    pub fn link_at(&self, page: i32, point: PagePoint) -> Option<PageLink> {
        let pdfium = pdfium();
        let document = self.handle.as_ptr();
        let page = Page::load(&pdfium, self, page)?;
        let (x, y) = page.position(point);
        // SAFETY: the lock is held, the document is open and the page loaded; a link, action or
        // destination belongs to them and is not null where used.
        let link = unsafe { sys::FPDFLink_GetLinkAtPoint(page.get(), x, y) };
        if !link.is_null() {
            let (mut destination, action) =
                unsafe { (sys::FPDFLink_GetDest(document, link), sys::FPDFLink_GetAction(link)) };
            if destination.is_null() && !action.is_null() {
                destination = unsafe { sys::FPDFAction_GetDest(document, action) };
            }
            if !destination.is_null() {
                let target = unsafe { sys::FPDFDest_GetDestPageIndex(document, destination) };
                if target >= 0 {
                    return Some(PageLink { page: target, address: String::new() });
                }
            }
            if !action.is_null() && unsafe { sys::FPDFAction_GetType(action) } == sys::PDFACTION_URI {
                let bytes = unsafe { sys::FPDFAction_GetURIPath(document, action, null_mut(), 0) };
                let mut address = vec![0u8; bytes as usize];
                // SAFETY: the buffer is as large as PDFium is told.
                unsafe { sys::FPDFAction_GetURIPath(document, action, address.as_mut_ptr().cast(), bytes) };
                address.truncate(address.iter().position(|byte| *byte == 0).unwrap_or(address.len()));
                if !address.is_empty() {
                    return Some(PageLink { page: -1, address: String::from_utf8_lossy(&address).into_owned() });
                }
            }
        }

        // An address written in the text, without a link of its own.
        let text = PageText::load(&page)?;
        // SAFETY: the text is loaded.
        let links = WebLinks { handle: NonNull::new(unsafe { sys::FPDFLink_LoadWebLinks(text.get()) })?, _text: PhantomData };
        let links_handle = links.handle.as_ptr();
        let mut index = 0;
        // SAFETY: the links are loaded; an index out of range is answered with nothing.
        while index < unsafe { sys::FPDFLink_CountWebLinks(links_handle) } {
            let mut part = 0;
            while part < unsafe { sys::FPDFLink_CountRects(links_handle, index) } {
                let (mut left, mut top, mut right, mut bottom) = (0.0, 0.0, 0.0, 0.0);
                // SAFETY: the results are written to the numbers given.
                let found = unsafe {
                    sys::FPDFLink_GetRect(links_handle, index, part, &mut left, &mut top, &mut right, &mut bottom)
                } != 0;
                part += 1;
                if !found || x < left || x > right || y < bottom || y > top {
                    continue;
                }
                let length = unsafe { sys::FPDFLink_GetURL(links_handle, index, null_mut(), 0) };
                let mut buffer = vec![0u16; length.max(1) as usize];
                // SAFETY: the buffer has room for `length` characters, or PDFium is told that
                // there is none.
                unsafe { sys::FPDFLink_GetURL(links_handle, index, buffer.as_mut_ptr(), length.max(0)) };
                return Some(PageLink { page: -1, address: to_utf8(until_zero(&buffer)) });
            }
            index += 1;
        }
        None
    }

    /// [`Document::outline`] as JSON: `[{"title","page","depth"}]`.
    pub fn outline_json(&self) -> String {
        json::outline(&self.outline())
    }

    /// Searches from `page` on for [`SEARCH_TIME`]. The answer as JSON:
    /// `{"matches": [{"page","before","text","after","rects"}], "next": the page to go on with}`.
    pub fn search_json(&self, query: &str, page: i32) -> String {
        json::search(&self.search_from(query, page, SEARCH_TIME))
    }

    /// [`Document::select`] as JSON: `{"text","rects"}`.
    pub fn select_json(&self, page: i32, from_x: f32, from_y: f32, to_x: f32, to_y: f32, word: bool) -> String {
        json::selection(&self.select(page, PagePoint::new(from_x, from_y), PagePoint::new(to_x, to_y), word))
    }

    /// [`Document::link_at`] as JSON: `{"page","address"}`, or `null` where there is no link.
    pub fn link_json(&self, page: i32, x: f32, y: f32) -> String {
        json::link(self.link_at(page, PagePoint::new(x, y)).as_ref())
    }

    /// [`Document::content_box`] as JSON: `{"x","y","width","height"}`, or `null` for an empty page.
    pub fn content_box_json(&self, page: i32) -> String {
        json::content_box(self.content_box(page).as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warm_up_page_is_a_pdf_that_pdfium_reads() {
        let pdf = warm_up_pdf();
        // The table at the end says where each object begins.
        let table = pdf.find("xref\n").unwrap();
        assert!(pdf.ends_with(&format!("startxref\n{table}\n%%EOF\n")));
        let offsets: Vec<usize> =
            pdf[table..].lines().filter(|line| line.ends_with(" 00000 n ")).map(|line| line[..10].parse().unwrap()).collect();
        assert_eq!(offsets.len(), 7);
        for (index, offset) in offsets.iter().enumerate() {
            assert!(pdf[*offset..].starts_with(&format!("{} 0 obj\n", index + 1)));
        }
        let content = &pdf[pdf.find("stream\n").unwrap() + 7..pdf.find("\nendstream").unwrap()];
        assert!(content.starts_with("BT /F1 9 Tf") && pdf.contains(&format!("<< /Length {} >>\nstream\n", content.len())));

        let _pdfium = pdfium();
        // SAFETY: the lock is held; the document is read from `pdf` and closed before it ends.
        unsafe {
            let document = sys::FPDF_LoadMemDocument(pdf.as_ptr().cast(), pdf.len() as c_int, null());
            assert!(!document.is_null());
            assert_eq!(sys::FPDF_GetPageCount(document), 1);
            sys::FPDF_CloseDocument(document);
        }
    }

    #[test]
    fn words_end_at_punctuation() {
        for c in "aZ09_'é几\u{2019}".chars() {
            assert!(is_word_character(c as u32), "{c}");
        }
        for c in " .,-\u{a0}\u{2014}\u{3002}\u{ff0c}\u{ff1a}\u{fffe}".chars() {
            assert!(!is_word_character(c as u32), "{c}");
        }
    }

    #[test]
    fn a_snippet_is_one_line() {
        let text: Vec<u16> = "  a\r\n b\u{a0}\u{fffe}c \u{ffff}".encode_utf16().collect();
        assert_eq!(single_line(&text), " a b c ");
    }

    #[test]
    fn sizes_are_compared_as_in_cpp() {
        assert_eq!(lesser(1.0, f32::NAN), 1.0);
        assert!(lesser(f32::NAN, 1.0).is_nan());
        assert_eq!(greater(0.0, -1.0), 0.0);
        assert_eq!(clamped(5.0, 0.5, 4.0), 4.0);
        assert!(clamped(f32::NAN, 0.5, 4.0).is_nan());
    }
}
