//! An open PDF and what PDFium tells about it.

use std::collections::HashSet;
use std::ffi::{CStr, CString, c_char, c_int, c_ulong, c_void};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard, Once, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::rust_engine::RustDocument;
use crate::unicode::{to_utf8, to_utf16};
use crate::words::{Cut, LineBox, TOLERANCE, Words};
use crate::{
    Engine, Image, MAXIMUM_IMAGE_PIXELS, MAXIMUM_IMAGE_SIDE, OutlineItem, PageColors, PageLink, PagePoint, PageRect,
    PageSize, PixelOrder, PlacedLink, SearchResults, TextMatch, TextSelection, apply_page_colors, darken, json, sys,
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
pub(crate) const PAGE_UNITS: c_int = 100_000;
const MAXIMUM_OUTLINE_ITEMS: usize = 10_000;
const MAXIMUM_OUTLINE_DEPTH: i32 = 32;

/// How long [`Document::search_from`] goes on to further pages, so that pages can be drawn in
/// between.
pub const SEARCH_TIME: Duration = Duration::from_millis(30);

// The smaller and the larger of two as C++ tells them, so that every size comes out as it did
// there: the first of two that are equal or cannot be compared.
pub(crate) fn lesser<T: PartialOrd>(a: T, b: T) -> T {
    if b < a { b } else { a }
}

pub(crate) fn greater<T: PartialOrd>(a: T, b: T) -> T {
    if a < b { b } else { a }
}

pub(crate) fn clamped<T: PartialOrd>(value: T, low: T, high: T) -> T {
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
pub(crate) fn until_zero(text: &[u16]) -> &[u16] {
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

/// A loaded page, closed when it is dropped. It lives no longer than the lock and its document.
pub(crate) struct Page<'a> {
    handle: NonNull<sys::Page>,
    _held: PhantomData<(&'a Pdfium, &'a Document)>,
}

impl<'a> Page<'a> {
    /// The page, or none where the document has no such page.
    pub(crate) fn load(pdfium: &'a Pdfium, document: &'a Document, index: i32) -> Option<Self> {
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

    pub(crate) fn get(&self) -> *mut sys::Page {
        self.handle.as_ptr()
    }

    pub(crate) fn rect(&self, left: f64, top: f64, right: f64, bottom: f64) -> PageRect {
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
    pub(crate) fn position(&self, point: PagePoint) -> (f64, f64) {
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

/// More links than this on one page are not listed.
pub(crate) const MAX_LINKS: usize = 2000;

/// The text of a loaded page.
pub(crate) struct PageText<'a> {
    page: &'a Page<'a>,
    handle: NonNull<sys::TextPage>,
}

impl<'a> PageText<'a> {
    pub(crate) fn load(page: &'a Page<'a>) -> Option<Self> {
        // SAFETY: the page is loaded.
        let handle = NonNull::new(unsafe { sys::FPDFText_LoadPage(page.get()) })?;
        Some(Self { page, handle })
    }

    pub(crate) fn get(&self) -> *mut sys::TextPage {
        self.handle.as_ptr()
    }
}

/// Left, top, right and bottom in the page's own measure.
type Area = (f64, f64, f64, f64);

/// Hands over every address written in a text, with its rectangles, until `each` answers false.
/// The address itself is only read where it is asked for.
fn web_links(text: &PageText<'_>, mut each: impl FnMut(&[Area], &dyn Fn() -> String) -> bool) {
    // SAFETY: the text is loaded.
    let Some(handle) = NonNull::new(unsafe { sys::FPDFLink_LoadWebLinks(text.get()) }) else { return };
    let links = WebLinks { handle, _text: PhantomData };
    let handle = links.handle.as_ptr();
    // SAFETY: the links are loaded; an index out of range is answered with nothing.
    for index in 0..unsafe { sys::FPDFLink_CountWebLinks(handle) } {
        let rects: Vec<Area> = (0..unsafe { sys::FPDFLink_CountRects(handle, index) })
            .filter_map(|part| {
                let (mut left, mut top, mut right, mut bottom) = (0.0, 0.0, 0.0, 0.0);
                // SAFETY: the results are written to the numbers given.
                let found = unsafe { sys::FPDFLink_GetRect(handle, index, part, &mut left, &mut top, &mut right, &mut bottom) };
                (found != 0).then_some((left, top, right, bottom))
            })
            .collect();
        let address = || {
            let length = unsafe { sys::FPDFLink_GetURL(handle, index, null_mut(), 0) };
            let mut buffer = vec![0u16; length.max(1) as usize];
            // SAFETY: the buffer has room for `length` characters, or PDFium is told that there is none.
            unsafe { sys::FPDFLink_GetURL(handle, index, buffer.as_mut_ptr(), length.max(0)) };
            to_utf8(until_zero(&buffer))
        };
        if !each(&rects, &address) {
            return;
        }
    }
}

impl Words for PageText<'_> {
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

    fn position(&self, point: PagePoint) -> (f64, f64) {
        self.page.position(point)
    }

    fn index_at(&self, x: f64, y: f64) -> i32 {
        // SAFETY: the text is loaded.
        unsafe { sys::FPDFText_GetCharIndexAtPos(self.get(), x, y, TOLERANCE, TOLERANCE) }
    }

    fn line_box(&self, index: i32) -> Option<LineBox> {
        let mut area = sys::RectF::default();
        // SAFETY: the text is loaded, and the result is written to the rectangle given.
        let found = unsafe { sys::FPDFText_GetLooseCharBox(self.get(), index, &mut area) } != 0;
        found.then_some(LineBox { left: area.left, bottom: area.bottom, right: area.right, top: area.top })
    }

    fn find(&self, wanted: &[u16]) -> Vec<(i32, i32)> {
        // What PDFium reads ends with a zero, and at the first one.
        let mut ended: Vec<u16> = wanted.to_vec();
        ended.push(0);
        let mut found = Vec::new();
        // SAFETY: the text is loaded, and `ended` ends with a zero.
        let Some(handle) = NonNull::new(unsafe { sys::FPDFText_FindStart(self.get(), ended.as_ptr(), 0, 0) }) else {
            return found;
        };
        let search = Search { handle, _text: PhantomData };
        // SAFETY: the search is open.
        while unsafe { sys::FPDFText_FindNext(search.handle.as_ptr()) } != 0 {
            found.push(unsafe {
                (sys::FPDFText_GetSchResultIndex(search.handle.as_ptr()), sys::FPDFText_GetSchCount(search.handle.as_ptr()))
            });
        }
        found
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

/// The part of an image that is not empty paper, with a little room around it.
fn printed_area(image: &Image) -> Option<PageRect> {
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

/// What a page is drawn for.
pub(crate) struct Viewport {
    pub width: i32,
    pub height: i32,
    pub zoom: f32,
    pub pixel_ratio: f32,
}

/// The side of an image in pixels: that of its `place` on the screen where `drawn` is all but
/// that. A place is whole points wide and high, so the shape of the page is not quite its shape,
/// and an image a pixel or two smaller is stretched to it: every letter on the page is blurred.
pub fn whole_place(drawn: u32, place: u32, pixel_ratio: f32) -> u32 {
    if place > 0 && drawn.abs_diff(place) as f32 <= 2.0 * pixel_ratio.max(1.0) { place } else { drawn }
}

/// The pixels of a page of that size in points, `sideways` when it is turned by a quarter.
pub(crate) fn image_size((page_width, page_height): (f32, f32), sideways: bool, viewport: &Viewport) -> (i32, i32) {
    let oriented_width = if sideways { page_height } else { page_width };
    let oriented_height = if sideways { page_width } else { page_height };
    let fit = lesser(viewport.width as f32 / oriented_width, viewport.height as f32 / oriented_height);
    let mut scale = clamped(fit * clamped(viewport.zoom, 0.5, 4.0) * viewport.pixel_ratio, 0.1, 16.0);
    // A page larger than the limits is drawn with fewer pixels instead of not at all.
    scale = lesser(scale, MAXIMUM_IMAGE_SIDE as f32 / oriented_width);
    scale = lesser(scale, MAXIMUM_IMAGE_SIDE as f32 / oriented_height);
    scale = lesser(scale, (MAXIMUM_IMAGE_PIXELS as f32 / (oriented_width * oriented_height)).sqrt());
    let side = |length: f32, place: i32| {
        let place = (place as f32 * clamped(viewport.zoom, 0.5, 4.0) * viewport.pixel_ratio).round() as i32;
        let drawn = ((length * scale).ceil() as i32).clamp(1, MAXIMUM_IMAGE_SIDE);
        whole_place(drawn as u32, place.clamp(0, MAXIMUM_IMAGE_SIDE) as u32, viewport.pixel_ratio) as i32
    };
    (side(oriented_width, viewport.width), side(oriented_height, viewport.height))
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
pub(crate) fn warm_up_pdf() -> String {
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
// this to do so. A page is drawn anew after it was filled in, so no callback is set.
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
    // What the second engine opens the file with, when it is asked for.
    password: String,
    engine: AtomicU8,
    // Opened when it is first used. None inside for a file it does not open.
    second: OnceLock<Option<RustDocument>>,
    // Where what the text names is. Read when it is first asked for.
    pub(crate) places: OnceLock<crate::refs::Places>,
    // What was filled into the form, by page and field.
    pub(crate) filled: Mutex<Vec<(i32, i32, crate::forms::Answer)>>,
    pub(crate) changed: AtomicBool,
}

// SAFETY: the handles are only ever passed to PDFium while the process-wide lock is held, by
// whichever thread. The second engine keeps its document on a thread of its own.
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
        let mut document = Self {
            handle,
            forms: None,
            path: path.to_owned(),
            password: password.to_owned(),
            engine: AtomicU8::new(Engine::default() as u8),
            second: OnceLock::new(),
            places: OnceLock::new(),
            filled: Mutex::new(Vec::new()),
            changed: AtomicBool::new(false),
        };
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

    pub(crate) fn forms_handle(&self) -> Option<*mut sys::FormHandle> {
        self.forms.as_ref().map(|forms| forms.handle.as_ptr())
    }

    /// The engine that is asked first.
    pub fn engine(&self) -> Engine {
        Engine::from_index(self.engine.load(Ordering::Relaxed).into())
    }

    /// Chooses the engine that draws the pages and reads their text from now on. PDFium does what
    /// the other one cannot do, and always reads the page sizes, the title and the outline.
    pub fn set_engine(&self, engine: Engine) {
        self.engine.store(engine as u8, Ordering::Relaxed);
    }

    /// The second engine for a page, where it is chosen and able to do it.
    fn second(&self, page: i32) -> Option<&RustDocument> {
        // It reads the file, which knows nothing of what was filled in.
        if self.engine() != Engine::PdfiumRs || self.changed.load(Ordering::Relaxed) {
            return None;
        }
        self.second
            .get_or_init(|| {
                let document = RustDocument::open(&self.path, &self.password)?;
                // The file may have become another one since it was opened.
                (document.page_count() == self.page_count()).then_some(document)
            })
            .as_ref()
            .filter(|document| document.can_read(page))
    }

    /// The engine that draws a page: PDFium also where the other one is chosen but leaves the page
    /// to it.
    pub fn engine_of_page(&self, page: i32) -> Engine {
        match self.second(page) {
            Some(second) if second.can_draw(page) => Engine::PdfiumRs,
            _ => Engine::Pdfium,
        }
    }

    pub(crate) fn handle(&self) -> *mut sys::Document {
        self.handle.as_ptr()
    }

    /// Writes a copy of this PDF with `marks` as annotations to `target`, which must be another
    /// file. The copy holds the file as it is, and after it what was added.
    pub fn save_with_marks(&self, marks: &[crate::Mark], target: &Path) -> Result<(), String> {
        crate::annotate::save_with_marks(&self.path, &self.password, marks, &self.answers(), target)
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

    /// What the document says of itself under a name such as `Author`, or an empty text.
    pub fn meta(&self, name: &CStr) -> String {
        let _pdfium = pdfium();
        // SAFETY: the lock is held, the document is open, the name ends with a zero, and
        // `read_utf16` gives a buffer of the size it names.
        read_utf16(|buffer, size| unsafe { sys::FPDF_GetMetaText(self.handle.as_ptr(), name.as_ptr(), buffer, size) })
    }

    /// The version of the format, such as 1.7.
    pub fn version(&self) -> Option<String> {
        let _pdfium = pdfium();
        let mut version = 0;
        // SAFETY: the lock is held, the document is open, and the result is written to `version`.
        let known = unsafe { sys::FPDF_GetFileVersion(self.handle.as_ptr(), &mut version) } != 0;
        (known && version >= 10).then(|| format!("{}.{}", version / 10, version % 10))
    }

    /// Whether the document asks for its pages to follow each other from right to left.
    pub fn right_to_left(&self) -> bool {
        let _pdfium = pdfium();
        let mut name = [0 as c_char; 16];
        // SAFETY: the lock is held, the document is open, and the buffer is as long as is said.
        let length = unsafe {
            sys::FPDF_VIEWERREF_GetName(self.handle.as_ptr(), c"Direction".as_ptr(), name.as_mut_ptr(), name.len() as c_ulong)
        } as usize;
        length > 0 && length <= name.len() && name[..length - 1].iter().map(|byte| *byte as u8).eq(*b"R2L")
    }

    /// What the pages are called in the document (`iv`, `A-3`), or nothing where that is only
    /// their number.
    pub fn labels(&self) -> Vec<String> {
        let pdfium = pdfium();
        let count = self.count(&pdfium);
        let mut labels = Vec::with_capacity(count.max(0) as usize);
        for page in 0..count {
            // SAFETY: the lock is held, the document is open, and `read_utf16` gives a buffer of
            // the size it names.
            labels.push(read_utf16(|buffer, size| unsafe { sys::FPDF_GetPageLabel(self.handle.as_ptr(), page, buffer, size) }));
        }
        let plain = labels.iter().enumerate().all(|(page, label)| label.is_empty() || *label == (page + 1).to_string());
        if plain { Vec::new() } else { labels }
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
        if let Some(second) = self.second(page) {
            let viewport = Viewport { width: viewport_width, height: viewport_height, zoom, pixel_ratio };
            if let Some(mut image) = second.render(page, viewport, rotation.rem_euclid(360) / 90) {
                if order == PixelOrder::Bgra {
                    image.pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
                    image.order = order;
                }
                return Ok(image);
            }
        }
        self.render_locked(&pdfium(), page, viewport_width, viewport_height, rotation, zoom, pixel_ratio, order, 0)
    }

    /// The page as the interface shows it: red first, at the size that fits, in the page colors
    /// of that number (see [`PageColors::from_index`]), to which 256 is added for each step its text is
    /// made darker (see [`crate::darken`]), up to 3. What is above that is not looked at: it tells
    /// apart pictures drawn in different colors of the reader's own.
    pub fn render_page(&self, page: i32, viewport_width: i32, viewport_height: i32, rotation: i32,
                       pixel_ratio: f32, colors: i32) -> Result<Image, String> {
        let mut image =
            self.render(page, viewport_width, viewport_height, rotation, 1.0, pixel_ratio, PixelOrder::Rgba)?;
        // Not under the lock: the colors are no work of PDFium's.
        darken(&mut image.pixels, (colors.max(0) >> 8 & 3) as u32);
        apply_page_colors(&mut image, PageColors::from_index(colors.max(0) & 0xff));
        Ok(image)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_locked(&self, pdfium: &Pdfium, page_number: i32, viewport_width: i32, viewport_height: i32,
                     rotation: i32, zoom: f32, pixel_ratio: f32, order: PixelOrder, more_flags: c_int) -> Result<Image, String> {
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
        let (width, height) = image_size((page_width, page_height), sideways,
                                         &Viewport { width: viewport_width, height: viewport_height, zoom, pixel_ratio });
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
        let flags = sys::FPDF_ANNOT | more_flags | if order == PixelOrder::Rgba { sys::FPDF_REVERSE_BYTE_ORDER } else { 0 };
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

            let action = unsafe { sys::FPDFBookmark_GetAction(bookmark) };
            let elsewhere = !action.is_null() && unsafe { sys::FPDFAction_GetType(action) } != sys::PDFACTION_GOTO;
            let destination = if elsewhere { null_mut() } else { unsafe { sys::FPDFBookmark_GetDest(document, bookmark) } };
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
        self.search_page(page, &to_utf16(query.as_bytes()))
    }

    /// Searches from `page` on for as long as `time` allows, and one page at the least.
    pub fn search_from(&self, query: &str, page: i32, time: Duration) -> SearchResults {
        let end = Instant::now() + time;
        let wanted = to_utf16(query.as_bytes());
        let count = self.page_count();
        let mut matches = Vec::new();
        let mut page = page.max(0);
        loop {
            matches.extend(self.search_page(page, &wanted).into_iter().map(|found| (page, found)));
            page = page.saturating_add(1);
            if page >= count || Instant::now() >= end {
                break;
            }
        }
        SearchResults { matches, next: page }
    }

    fn search_page(&self, page: i32, wanted: &[u16]) -> Vec<TextMatch> {
        if let Some(found) = self.second(page).and_then(|second| second.search(page, wanted)) {
            return found;
        }
        self.search_locked(&pdfium(), page, wanted)
    }

    fn search_locked(&self, pdfium: &Pdfium, page_number: i32, wanted: &[u16]) -> Vec<TextMatch> {
        let matches = Vec::new();
        if wanted.is_empty() {
            return matches;
        }
        let Some(page) = Page::load(pdfium, self, page_number) else {
            return matches;
        };
        PageText::load(&page).map_or(matches, |text| text.search(wanted))
    }

    /// The text between two points in reading order, or the word at the first one. A point with
    /// x below 0 stands for the start of the page, one with x above 1 for its end.
    pub fn select(&self, page: i32, from: PagePoint, to: PagePoint, word: bool) -> TextSelection {
        if let Some(selected) = self.second(page).and_then(|second| second.select(page, from, to, word)) {
            return selected;
        }
        let pdfium = pdfium();
        let Some(page) = Page::load(&pdfium, self, page) else {
            return TextSelection::default();
        };
        PageText::load(&page).map(|text| text.select(from, to, word)).unwrap_or_default()
    }

    /// The parts that `cut` divides the text of a page into, in reading order.
    pub fn parts(&self, page: i32, cut: Cut) -> Vec<TextSelection> {
        if let Some(parts) = self.second(page).and_then(|second| second.parts(page, cut)) {
            return parts;
        }
        let pdfium = pdfium();
        let Some(page) = Page::load(&pdfium, self, page) else {
            return Vec::new();
        };
        PageText::load(&page).map(|text| text.parts(cut)).unwrap_or_default()
    }

    /// The part of a page that is not empty paper, with a little room around it. None for an
    /// empty page.
    pub fn content_box(&self, page: i32) -> Option<PageRect> {
        // A small image is enough to tell the margins, and quick.
        let image = self.render(page, 240, 240, 0, 1.0, 1.0, PixelOrder::Bgra).ok()?;
        printed_area(&image)
    }

    /// A point of the shown page on the sheet it was set on, in points from that one's top left corner:
    /// as it lies before the page is turned or cut to what is shown.
    pub fn on_sheet(&self, page: i32, point: PagePoint) -> Option<(f64, f64)> {
        let pdfium = pdfium();
        let page = Page::load(&pdfium, self, page)?;
        let (x, y) = page.position(point);
        let mut sheet = sys::RectF::default();
        // SAFETY: the page is loaded, and the results are written to the numbers given.
        let known = unsafe {
            sys::FPDFPage_GetMediaBox(page.get(), &mut sheet.left, &mut sheet.bottom, &mut sheet.right, &mut sheet.top) != 0
                || sys::FPDF_GetPageBoundingBox(page.get(), &mut sheet) != 0
        };
        known.then(|| (x - f64::from(sheet.left.min(sheet.right)), f64::from(sheet.top.max(sheet.bottom)) - y))
    }

    /// The link at a point of a page: one of the document's own, or else an address written in
    /// the text.
    pub fn link_at(&self, page: i32, point: PagePoint) -> Option<PageLink> {
        if let Some(link) = self.second(page).and_then(|second| second.link_at(page, point)) {
            return link;
        }
        let pdfium = pdfium();
        let document = self.handle.as_ptr();
        let page = Page::load(&pdfium, self, page)?;
        let (x, y) = page.position(point);
        // SAFETY: the lock is held, the document is open and the page loaded; a link, action or
        // destination belongs to them and is not null where used.
        let link = unsafe { sys::FPDFLink_GetLinkAtPoint(page.get(), x, y) };
        if !link.is_null() {
            let action = unsafe { sys::FPDFLink_GetAction(link) };
            // Not a page of another file, whose number means nothing here. PDFium answers with
            // the destination of the action where the link has none of its own.
            let elsewhere = !action.is_null() && unsafe { sys::FPDFAction_GetType(action) } != sys::PDFACTION_GOTO;
            let destination = if elsewhere { null_mut() } else { unsafe { sys::FPDFLink_GetDest(document, link) } };
            if !destination.is_null() {
                let target = unsafe { sys::FPDFDest_GetDestPageIndex(document, destination) };
                if target >= 0 {
                    return Some(PageLink::page(target, self.destination_place(&pdfium, target, destination)));
                }
            }
            if let Some(address) = self.action_address(&pdfium, action) {
                return Some(PageLink::address(address));
            }
        }

        // An address written in the text, without a link of its own.
        let text = PageText::load(&page)?;
        let mut found = None;
        web_links(&text, |rects, address| {
            let hit = rects.iter().any(|(left, top, right, bottom)| !(x < *left || x > *right || y < *bottom || y > *top));
            if hit {
                found = Some(PageLink::address(address()));
            }
            !hit
        });
        found
    }

    /// The links of a page and where they are, those over others last. What leads nowhere is left out.
    pub fn links(&self, page: i32) -> Vec<PlacedLink> {
        if let Some(links) = self.second(page).and_then(|second| second.links(page)) {
            return links;
        }
        let pdfium = pdfium();
        let document = self.handle.as_ptr();
        let Some(page) = Page::load(&pdfium, self, page) else { return Vec::new() };
        let mut links = Vec::new();
        let (mut position, mut link) = (0, null_mut());
        // SAFETY: the lock is held, the document is open and the page loaded; `link` is set where
        // PDFium answers with one.
        while links.len() < MAX_LINKS && unsafe { sys::FPDFLink_Enumerate(page.get(), &mut position, &mut link) } != 0 {
            if link.is_null() {
                continue;
            }
            let mut area = sys::RectF { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };
            if unsafe { sys::FPDFLink_GetAnnotRect(link, &mut area) } == 0 {
                continue;
            }
            let action = unsafe { sys::FPDFLink_GetAction(link) };
            let elsewhere = !action.is_null() && unsafe { sys::FPDFAction_GetType(action) } != sys::PDFACTION_GOTO;
            let destination = if elsewhere { null_mut() } else { unsafe { sys::FPDFLink_GetDest(document, link) } };
            let target = if destination.is_null() { -1 } else { unsafe { sys::FPDFDest_GetDestPageIndex(document, destination) } };
            let leads = if target >= 0 {
                PageLink::page(target, (0.0, 0.0))
            } else if let Some(address) = self.action_address(&pdfium, action) {
                PageLink::address(address)
            } else {
                continue;
            };
            let rect = page.rect(area.left.into(), area.top.into(), area.right.into(), area.bottom.into());
            links.push(PlacedLink { rects: vec![rect], link: leads });
        }
        if let Some(text) = PageText::load(&page) {
            web_links(&text, |rects, address| {
                let rects: Vec<_> = rects.iter().map(|(left, top, right, bottom)| page.rect(*left, *top, *right, *bottom)).collect();
                // An address is often written on a link that leads to it.
                if links.len() < MAX_LINKS && !rects.is_empty() && !rects.iter().any(|rect| links.iter().any(|other| other.covers(rect))) {
                    links.push(PlacedLink { rects, link: PageLink::address(address()) });
                }
                links.len() < MAX_LINKS
            });
        }
        links
    }

    /// The address an action opens, if it opens one.
    fn action_address(&self, _: &Pdfium, action: *mut sys::Action) -> Option<String> {
        // SAFETY: the lock is held, and the action is one of the open document or null.
        if action.is_null() || unsafe { sys::FPDFAction_GetType(action) } != sys::PDFACTION_URI {
            return None;
        }
        let document = self.handle.as_ptr();
        let bytes = unsafe { sys::FPDFAction_GetURIPath(document, action, null_mut(), 0) };
        let mut address = vec![0u8; bytes as usize];
        // SAFETY: the buffer is as large as PDFium is told.
        unsafe { sys::FPDFAction_GetURIPath(document, action, address.as_mut_ptr().cast(), bytes) };
        address.truncate(address.iter().position(|byte| *byte == 0).unwrap_or(address.len()));
        (!address.is_empty()).then(|| String::from_utf8_lossy(&address).into_owned())
    }

    /// How far across and down its page a destination is, 0..1.
    fn destination_place(&self, pdfium: &Pdfium, page: i32, destination: *mut sys::Dest) -> (f32, f32) {
        let (mut has_x, mut has_y, mut has_zoom, mut x, mut y, mut zoom) = (0, 0, 0, 0.0, 0.0, 0.0);
        // SAFETY: the lock is held, the destination is one of the open document, and the results
        // are written to the numbers given.
        let known = unsafe {
            sys::FPDFDest_GetLocationInPage(destination, &mut has_x, &mut has_y, &mut has_zoom, &mut x, &mut y, &mut zoom)
        } != 0;
        if !known || has_y == 0 {
            return (0.0, 0.0);
        }
        let Some(page) = Page::load(pdfium, self, page) else { return (0.0, 0.0) };
        let x = if has_x == 0 { 0.0 } else { f64::from(x) };
        let place = page.rect(x, y.into(), x, y.into());
        (place.x.clamp(0.0, 1.0), place.y.clamp(0.0, 1.0))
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

    /// [`Document::links`] as JSON: `[{"rects","page","address"}]`.
    pub fn links_json(&self, page: i32) -> String {
        json::links(&self.links(page))
    }

    /// [`Document::link_at`] as JSON: `{"page","address","y"}`, or `null` where there is no link.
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
    fn an_image_has_the_pixels_of_its_place() {
        let view = |width, height, pixel_ratio| Viewport { width, height, zoom: 1.0, pixel_ratio };
        // A page of A4 in a place of whole points, which is not quite its shape.
        for (width, height) in [(670, 948), (671, 949), (595, 842), (333, 471)] {
            for ratio in [1.0, 1.5, 2.0, 3.0] {
                let wanted = ((width as f32 * ratio).round() as i32, (height as f32 * ratio).round() as i32);
                assert_eq!(image_size((595.276, 841.89), false, &view(width, height, ratio)), wanted);
                assert_eq!(image_size((841.89, 595.276), true, &view(width, height, ratio)), wanted);
            }
        }
        // In a place of another shape the page keeps its own.
        assert_eq!(image_size((600.0, 800.0), false, &view(600, 600, 2.0)), (900, 1200));
    }

    #[test]
    fn sizes_are_compared_as_in_cpp() {
        assert_eq!(lesser(1.0, f32::NAN), 1.0);
        assert!(lesser(f32::NAN, 1.0).is_nan());
        assert_eq!(greater(0.0, -1.0), 0.0);
        assert_eq!(clamped(5.0, 0.5, 4.0), 4.0);
        assert!(clamped(f32::NAN, 0.5, 4.0).is_nan());
    }

    /// Both engines on every page of a file, as different as they may be: not at all. macOS draws
    /// the text itself for PDFium unless told not to, and pdfium-rs draws it as on other systems.
    /// Returns how many pages the second engine drew and how many it left to PDFium.
    fn compare_engines(path: &Path) -> (usize, usize) {
        let pdfium_first = Document::open(path, "").unwrap();
        let rust_first = Document::open(path, "").unwrap();
        rust_first.set_engine(Engine::PdfiumRs);
        let (mut drawn, mut left) = (0, 0);
        for page in 0..pdfium_first.page_count() {
            let name = format!("{} page {page}", path.display());
            if rust_first.engine_of_page(page) == Engine::PdfiumRs {
                for (rotation, zoom, order) in [(0, 1.0, PixelOrder::Rgba), (90, 2.0, PixelOrder::Bgra), (180, 0.7, PixelOrder::Rgba)] {
                    let one = pdfium_first
                        .render_locked(&pdfium(), page, 400, 500, rotation, zoom, 1.0, order, sys::FPDF_NO_NATIVETEXT)
                        .unwrap();
                    let other = rust_first.render(page, 400, 500, rotation, zoom, 1.0, order).unwrap();
                    assert_eq!((one.width, one.height, one.order), (other.width, other.height, other.order), "{name}");
                    assert!(one.pixels == other.pixels, "{name}, turned by {rotation}");
                }
                assert_eq!(rust_first.engine_of_page(page), Engine::PdfiumRs, "{name} was drawn by PDFium after all");
                drawn += 1;
            } else {
                left += 1;
            }
            for query in ["a", "golden", "HELLO", "几何", "e t"] {
                assert_eq!(pdfium_first.search(page, query), rust_first.search(page, query), "{name}: {query}");
            }
            for step in 0..60 {
                let from = PagePoint::new((step % 10) as f32 / 9.0, (step / 10) as f32 / 5.0);
                let to = PagePoint::new((step * 7 % 11) as f32 / 9.0 - 0.1, (step * 3 % 7) as f32 / 6.0);
                for word in [false, true] {
                    assert_eq!(pdfium_first.select(page, from, to, word), rust_first.select(page, from, to, word), "{name}: {from:?} {to:?}");
                }
                assert_eq!(pdfium_first.link_at(page, from), rust_first.link_at(page, from), "{name}: {from:?}");
            }
        }
        (drawn, left)
    }

    #[test]
    fn both_engines_give_the_same() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data");
        assert_eq!(compare_engines(&data.join("book.pdf")), (6, 0));
        assert_eq!(compare_engines(&data.join("two-pages.pdf")), (2, 0));
        // The fields of a form are PDFium's to draw.
        assert_eq!(compare_engines(&data.join("form.pdf")).0, 0);
        compare_engines(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/extras.pdf"));
    }

    /// Highlights, notes, shapes and the like that a file only describes: the program that shows
    /// them makes what they look like.
    #[test]
    fn both_engines_make_the_same_of_annotations_without_an_appearance() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
        for name in ["annotations.pdf", "annotations-2.pdf"] {
            let (drawn, left) = compare_engines(&data.join(name));
            assert!(drawn > 0 && left == 0, "{name}: {drawn} pages drawn, {left} left to PDFium");
        }
    }

    /// Two samples of PDFium's own tests: a JPEG 2000 image as a mask, and one with fewer channels
    /// than its color space. PDFium before build 8230 ended the whole program over each of them.
    #[test]
    fn odd_jpeg_2000_images_do_not_end_the_program() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
        for name in ["jpx-mask.pdf", "jpx-few-channels.pdf"] {
            assert_eq!(compare_engines(&data.join(name)), (1, 0), "{name}");
        }
    }

    /// `ULTRA_PDF_COMPARE=<folder> cargo test --release -- --ignored every_file`
    #[test]
    #[ignore = "for a folder of PDFs of one's own"]
    fn every_file_of_a_folder_gives_the_same() {
        let folder = std::env::var("ULTRA_PDF_COMPARE").expect("ULTRA_PDF_COMPARE names a folder");
        let mut files: Vec<PathBuf> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
        files.sort();
        let (mut opened, mut drawn, mut left, mut different) = (0, 0, 0, Vec::new());
        for file in files.iter().filter(|file| file.extension().is_some_and(|kind| kind == "pdf")) {
            // The last one named is the one that ended the program, if one does.
            println!("{}", file.display());
            if Document::open(file, "").is_err() {
                continue;
            }
            opened += 1;
            match std::panic::catch_unwind(|| compare_engines(file)) {
                Ok(pages) => {
                    drawn += pages.0;
                    left += pages.1;
                }
                Err(_) => different.push(file),
            }
        }
        println!("{opened} files: {drawn} pages drawn by pdfium-rs, {left} left to PDFium");
        assert!(different.is_empty(), "different: {different:#?}");
    }
}
