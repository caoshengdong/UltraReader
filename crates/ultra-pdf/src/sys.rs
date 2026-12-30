//! PDFium's C API, as far as it is used here: `third_party/pdfium/include` has the headers these
//! declarations are written after. Nothing of it is safe to call without the lock in `pdfium`.

#![allow(non_snake_case)]

use std::ffi::{c_char, c_double, c_int, c_uint, c_ulong, c_ushort, c_void};

macro_rules! handles {
    ($($name:ident)*) => {$(
        #[repr(C)]
        pub struct $name {
            _private: [u8; 0],
        }
    )*};
}

// What the handles of the header point to.
handles!(Action Annotation Bitmap Bookmark Dest Document FormHandle Link Page PageLink SchHandle TextPage);

/// `FS_POINTF`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PointF {
    pub x: f32,
    pub y: f32,
}

pub const FPDF_ERR_SUCCESS: c_ulong = 0;
pub const FPDF_ERR_FILE: c_ulong = 2;
pub const FPDF_ERR_FORMAT: c_ulong = 3;
pub const FPDF_ERR_PASSWORD: c_ulong = 4;
pub const FPDF_ERR_SECURITY: c_ulong = 5;
pub const FPDF_ERR_PAGE: c_ulong = 6;

pub const FPDF_ANNOT: c_int = 0x01;
#[cfg(test)]
pub const FPDF_NO_NATIVETEXT: c_int = 0x04;
pub const FPDF_REVERSE_BYTE_ORDER: c_int = 0x10;
#[allow(non_upper_case_globals)]
pub const FPDFBitmap_BGRx: c_int = 3;
pub const PDFACTION_GOTO: c_ulong = 1;
pub const PDFACTION_URI: c_ulong = 3;
pub const FORMTYPE_NONE: c_int = 0;
pub const FORMTYPE_ACRO_FORM: c_int = 1;

/// `FPDF_LIBRARY_CONFIG`
#[repr(C)]
pub struct LibraryConfig {
    pub version: c_int,
    pub user_font_paths: *const *const c_char,
    pub isolate: *mut c_void,
    pub v8_embedder_slot: c_uint,
    pub platform: *mut c_void,
    pub renderer_type: c_int,
    pub font_library_type: c_int,
    pub brotli_enabled: c_int,
    pub isolate_per_document: c_int,
}

/// `FS_SIZEF`
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct SizeF {
    pub width: f32,
    pub height: f32,
}

/// `FS_RECTF`
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// `FS_QUADPOINTSF`: the upper left, upper right, lower left and lower right corner.
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct QuadPoints {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub x3: f32,
    pub y3: f32,
    pub x4: f32,
    pub y4: f32,
}

/// `FPDF_FILEWRITE`
#[repr(C)]
pub struct FileWrite {
    pub version: c_int,
    pub write_block: Option<unsafe extern "C" fn(*mut FileWrite, *const c_void, c_ulong) -> c_int>,
}

pub const FPDF_ANNOT_HIGHLIGHT: c_int = 9;
pub const FPDF_ANNOT_UNDERLINE: c_int = 10;
pub const FPDF_ANNOT_STRIKEOUT: c_int = 12;
/// A note that lies on the page.
pub const FPDF_ANNOT_TEXT: c_int = 1;
pub const FPDF_ANNOT_INK: c_int = 15;
pub const FPDF_ANNOT_WIDGET: c_int = 20;
pub const FPDFANNOT_COLORTYPE_COLOR: c_int = 0;
pub const FPDF_INCREMENTAL: c_ulong = 1;
pub const FPDF_NO_INCREMENTAL: c_ulong = 2;

type Callback = Option<unsafe extern "C" fn()>;

/// `FPDF_FORMFILLINFO`. Its members are callbacks but for three, and none of the callbacks is
/// set: they are kept by their count.
#[repr(C)]
pub struct FormFillInfo {
    pub version: c_int,
    /// `Release` to `FFI_DoGoToAction`.
    pub callbacks: [Callback; 15],
    pub js_platform: *mut c_void,
    pub xfa_disabled: c_int,
    /// `FFI_DisplayCaret` to `FFI_DoURIActionWithKeyboardModifier`.
    pub more_callbacks: [Callback; 17],
}

impl FormFillInfo {
    pub fn new(version: c_int) -> Self {
        Self {
            version,
            callbacks: [None; 15],
            js_platform: std::ptr::null_mut(),
            xfa_disabled: 0,
            more_callbacks: [None; 17],
        }
    }
}

unsafe extern "C" {
    // fpdfview.h
    pub fn FPDF_InitLibraryWithConfig(config: *const LibraryConfig);
    pub fn FPDF_GetLastError() -> c_ulong;
    pub fn FPDF_LoadDocument(file_path: *const c_char, password: *const c_char) -> *mut Document;
    pub fn FPDF_LoadMemDocument(data: *const c_void, size: c_int, password: *const c_char) -> *mut Document;
    pub fn FPDF_CloseDocument(document: *mut Document);
    pub fn FPDF_GetPageCount(document: *mut Document) -> c_int;
    pub fn FPDF_LoadPage(document: *mut Document, page_index: c_int) -> *mut Page;
    pub fn FPDF_ClosePage(page: *mut Page);
    pub fn FPDF_GetPageWidth(page: *mut Page) -> c_double;
    pub fn FPDF_GetPageHeight(page: *mut Page) -> c_double;
    pub fn FPDF_GetPageSizeByIndexF(document: *mut Document, page_index: c_int, size: *mut SizeF) -> c_int;
    pub fn FPDF_PageToDevice(page: *mut Page, start_x: c_int, start_y: c_int, size_x: c_int, size_y: c_int,
                             rotate: c_int, page_x: c_double, page_y: c_double,
                             device_x: *mut c_int, device_y: *mut c_int) -> c_int;
    pub fn FPDF_DeviceToPage(page: *mut Page, start_x: c_int, start_y: c_int, size_x: c_int, size_y: c_int,
                             rotate: c_int, device_x: c_int, device_y: c_int,
                             page_x: *mut c_double, page_y: *mut c_double) -> c_int;
    pub fn FPDFPage_GetMediaBox(page: *mut Page, left: *mut f32, bottom: *mut f32, right: *mut f32, top: *mut f32) -> c_int;
    pub fn FPDF_GetPageBoundingBox(page: *mut Page, rect: *mut RectF) -> c_int;
    pub fn FPDFBitmap_CreateEx(width: c_int, height: c_int, format: c_int, first_scan: *mut c_void,
                               stride: c_int) -> *mut Bitmap;
    pub fn FPDFBitmap_FillRect(bitmap: *mut Bitmap, left: c_int, top: c_int, width: c_int, height: c_int,
                               color: c_ulong) -> c_int;
    pub fn FPDFBitmap_Destroy(bitmap: *mut Bitmap);
    pub fn FPDF_RenderPageBitmap(bitmap: *mut Bitmap, page: *mut Page, start_x: c_int, start_y: c_int,
                                 size_x: c_int, size_y: c_int, rotate: c_int, flags: c_int);

    pub fn FPDFPage_CreateAnnot(page: *mut Page, subtype: c_int) -> *mut Annotation;
    pub fn FPDFPage_CloseAnnot(annotation: *mut Annotation);
    pub fn FPDFAnnot_AppendAttachmentPoints(annotation: *mut Annotation, points: *const QuadPoints) -> c_int;
    pub fn FPDFAnnot_AddInkStroke(annotation: *mut Annotation, points: *const PointF, count: usize) -> c_int;
    pub fn FPDFAnnot_SetBorder(annotation: *mut Annotation, across: f32, down: f32, width: f32) -> c_int;
    pub fn FPDFAnnot_SetColor(annotation: *mut Annotation, kind: c_int, red: c_uint, green: c_uint, blue: c_uint,
                              alpha: c_uint) -> c_int;
    pub fn FPDFAnnot_SetRect(annotation: *mut Annotation, rect: *const RectF) -> c_int;
    pub fn FPDFAnnot_SetFlags(annotation: *mut Annotation, flags: c_int) -> c_int;
    pub fn FPDFAnnot_SetStringValue(annotation: *mut Annotation, key: *const c_char, value: *const u16) -> c_int;
    pub fn FPDF_SaveAsCopy(document: *mut Document, writer: *mut FileWrite, flags: c_ulong) -> c_int;
    pub fn FPDF_GetFileVersion(document: *mut Document, version: *mut c_int) -> c_int;
    pub fn FPDF_VIEWERREF_GetName(document: *mut Document, key: *const c_char, buffer: *mut c_char,
                                  length: c_ulong) -> c_ulong;

    // fpdf_doc.h
    pub fn FPDF_GetMetaText(document: *mut Document, tag: *const c_char, buffer: *mut c_void,
                            buflen: c_ulong) -> c_ulong;
    pub fn FPDF_GetPageLabel(document: *mut Document, page_index: c_int, buffer: *mut c_void,
                             buflen: c_ulong) -> c_ulong;
    pub fn FPDFBookmark_GetFirstChild(document: *mut Document, bookmark: *mut Bookmark) -> *mut Bookmark;
    pub fn FPDFBookmark_GetNextSibling(document: *mut Document, bookmark: *mut Bookmark) -> *mut Bookmark;
    pub fn FPDFBookmark_GetDest(document: *mut Document, bookmark: *mut Bookmark) -> *mut Dest;
    pub fn FPDFBookmark_GetAction(bookmark: *mut Bookmark) -> *mut Action;
    pub fn FPDFBookmark_GetTitle(bookmark: *mut Bookmark, buffer: *mut c_void, buflen: c_ulong) -> c_ulong;
    pub fn FPDFAction_GetType(action: *mut Action) -> c_ulong;
    pub fn FPDFAction_GetURIPath(document: *mut Document, action: *mut Action, buffer: *mut c_void,
                                 buflen: c_ulong) -> c_ulong;
    pub fn FPDFDest_GetDestPageIndex(document: *mut Document, dest: *mut Dest) -> c_int;
    pub fn FPDFDest_GetLocationInPage(dest: *mut Dest, has_x: *mut c_int, has_y: *mut c_int, has_zoom: *mut c_int,
                                      x: *mut f32, y: *mut f32, zoom: *mut f32) -> c_int;
    pub fn FPDFLink_Enumerate(page: *mut Page, position: *mut c_int, link: *mut *mut Link) -> c_int;
    pub fn FPDFLink_GetAnnotRect(link: *mut Link, rect: *mut RectF) -> c_int;
    pub fn FPDFLink_GetLinkAtPoint(page: *mut Page, x: c_double, y: c_double) -> *mut Link;
    pub fn FPDFLink_GetDest(document: *mut Document, link: *mut Link) -> *mut Dest;
    pub fn FPDFLink_GetAction(link: *mut Link) -> *mut Action;

    // fpdf_text.h
    pub fn FPDFText_LoadPage(page: *mut Page) -> *mut TextPage;
    pub fn FPDFText_ClosePage(text_page: *mut TextPage);
    pub fn FPDFText_CountChars(text_page: *mut TextPage) -> c_int;
    pub fn FPDFText_GetText(text_page: *mut TextPage, start_index: c_int, count: c_int,
                            result: *mut c_ushort) -> c_int;
    pub fn FPDFText_CountRects(text_page: *mut TextPage, start_index: c_int, count: c_int) -> c_int;
    pub fn FPDFText_GetRect(text_page: *mut TextPage, rect_index: c_int, left: *mut c_double,
                            top: *mut c_double, right: *mut c_double, bottom: *mut c_double) -> c_int;
    pub fn FPDFText_GetCharIndexAtPos(text_page: *mut TextPage, x: c_double, y: c_double,
                                      x_tolerance: c_double, y_tolerance: c_double) -> c_int;
    pub fn FPDFText_GetLooseCharBox(text_page: *mut TextPage, index: c_int, rect: *mut RectF) -> c_int;
    pub fn FPDFText_GetFontInfo(text_page: *mut TextPage, index: c_int, buffer: *mut c_void, length: c_ulong,
                                flags: *mut c_int) -> c_ulong;
    pub fn FPDFText_GetUnicode(text_page: *mut TextPage, index: c_int) -> c_uint;
    pub fn FPDFText_FindStart(text_page: *mut TextPage, findwhat: *const c_ushort, flags: c_ulong,
                              start_index: c_int) -> *mut SchHandle;
    pub fn FPDFText_FindNext(handle: *mut SchHandle) -> c_int;
    pub fn FPDFText_GetSchResultIndex(handle: *mut SchHandle) -> c_int;
    pub fn FPDFText_GetSchCount(handle: *mut SchHandle) -> c_int;
    pub fn FPDFText_FindClose(handle: *mut SchHandle);
    pub fn FPDFLink_LoadWebLinks(text_page: *mut TextPage) -> *mut PageLink;
    pub fn FPDFLink_CountWebLinks(link_page: *mut PageLink) -> c_int;
    pub fn FPDFLink_CountRects(link_page: *mut PageLink, link_index: c_int) -> c_int;
    pub fn FPDFLink_GetRect(link_page: *mut PageLink, link_index: c_int, rect_index: c_int,
                            left: *mut c_double, top: *mut c_double, right: *mut c_double,
                            bottom: *mut c_double) -> c_int;
    pub fn FPDFLink_GetURL(link_page: *mut PageLink, link_index: c_int, buffer: *mut c_ushort,
                           buflen: c_int) -> c_int;
    pub fn FPDFLink_CloseWebLinks(link_page: *mut PageLink);

    // fpdf_formfill.h
    pub fn FPDF_GetFormType(document: *mut Document) -> c_int;
    pub fn FPDFDOC_InitFormFillEnvironment(document: *mut Document, form_info: *mut FormFillInfo) -> *mut FormHandle;
    pub fn FPDFDOC_ExitFormFillEnvironment(handle: *mut FormHandle);
    pub fn FORM_OnAfterLoadPage(page: *mut Page, handle: *mut FormHandle);
    pub fn FORM_OnBeforeClosePage(page: *mut Page, handle: *mut FormHandle);
    pub fn FPDFPage_GetAnnotCount(page: *mut Page) -> c_int;
    pub fn FPDFPage_GetAnnot(page: *mut Page, index: c_int) -> *mut Annotation;
    pub fn FPDFAnnot_GetSubtype(annotation: *mut Annotation) -> c_int;
    pub fn FPDFAnnot_GetRect(annotation: *mut Annotation, rect: *mut RectF) -> c_int;
    pub fn FPDFAnnot_GetFlags(annotation: *mut Annotation) -> c_int;
    pub fn FPDFAnnot_GetNumberValue(annotation: *mut Annotation, key: *const c_char, value: *mut f32) -> c_int;
    pub fn FPDFAnnot_GetFormFieldType(handle: *mut FormHandle, annotation: *mut Annotation) -> c_int;
    pub fn FPDFAnnot_GetFormFieldFlags(handle: *mut FormHandle, annotation: *mut Annotation) -> c_int;
    pub fn FPDFAnnot_GetFormFieldName(handle: *mut FormHandle, annotation: *mut Annotation, buffer: *mut c_ushort,
                                      length: c_ulong) -> c_ulong;
    pub fn FPDFAnnot_GetFormFieldAlternateName(handle: *mut FormHandle, annotation: *mut Annotation,
                                               buffer: *mut c_ushort, length: c_ulong) -> c_ulong;
    pub fn FPDFAnnot_GetFormFieldValue(handle: *mut FormHandle, annotation: *mut Annotation, buffer: *mut c_ushort,
                                       length: c_ulong) -> c_ulong;
    pub fn FPDFAnnot_GetOptionCount(handle: *mut FormHandle, annotation: *mut Annotation) -> c_int;
    pub fn FPDFAnnot_GetOptionLabel(handle: *mut FormHandle, annotation: *mut Annotation, index: c_int,
                                    buffer: *mut c_ushort, length: c_ulong) -> c_ulong;
    pub fn FPDFAnnot_IsOptionSelected(handle: *mut FormHandle, annotation: *mut Annotation, index: c_int) -> c_int;
    pub fn FPDFAnnot_IsChecked(handle: *mut FormHandle, annotation: *mut Annotation) -> c_int;
    pub fn FORM_SetFocusedAnnot(handle: *mut FormHandle, annotation: *mut Annotation) -> c_int;
    pub fn FORM_ForceToKillFocus(handle: *mut FormHandle) -> c_int;
    pub fn FORM_SelectAllText(handle: *mut FormHandle, page: *mut Page) -> c_int;
    pub fn FORM_ReplaceSelection(handle: *mut FormHandle, page: *mut Page, text: *const c_ushort);
    pub fn FORM_OnChar(handle: *mut FormHandle, page: *mut Page, letter: c_int, modifier: c_int) -> c_int;
    pub fn FORM_SetIndexSelected(handle: *mut FormHandle, page: *mut Page, index: c_int, selected: c_int) -> c_int;
    pub fn FPDF_FFLDraw(handle: *mut FormHandle, bitmap: *mut Bitmap, page: *mut Page, start_x: c_int,
                        start_y: c_int, size_x: c_int, size_y: c_int, rotate: c_int, flags: c_int);
}

#[cfg(test)]
mod tests {
    use super::*;

    // As `sizeof` says for the header on a system with pointers and `long` of 64 bits, which
    // Linux and macOS are.
    #[cfg(all(target_pointer_width = "64", not(windows)))]
    #[test]
    fn the_mirrored_structs_are_as_large_as_the_header_ones() {
        assert_eq!(std::mem::size_of::<LibraryConfig>(), 56);
        assert_eq!(std::mem::size_of::<FormFillInfo>(), 280);
        assert_eq!(std::mem::offset_of!(FormFillInfo, js_platform), 128);
        assert_eq!(std::mem::offset_of!(FormFillInfo, xfa_disabled), 136);
        assert_eq!(std::mem::size_of::<SizeF>(), 8);
        assert_eq!(std::mem::size_of::<RectF>(), 16);
    }
}
