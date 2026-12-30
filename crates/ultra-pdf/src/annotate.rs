//! Marks written into a copy of a PDF as annotations, which every other reader shows.

use std::ffi::{CStr, c_int, c_ulong, c_void};
use std::io::Write;
use std::path::Path;

use crate::document::{Document, Page, pdfium};
use crate::forms::Answer;
use crate::sys;
use crate::{PagePoint, PageRect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Highlight,
    Underline,
    Strikeout,
    /// A note at the place where its first rectangle begins.
    Note,
    /// The `lines` as they were drawn.
    Ink,
}

/// Marked text on a page, or a note or a drawing there, from 0, and what was written about it.
#[derive(Clone, Debug)]
pub struct Mark {
    pub page: i32,
    /// Of the lines of the text, in 0..1 of the page as it is shown.
    pub rects: Vec<PageRect>,
    pub kind: MarkKind,
    /// Red, green and blue.
    pub color: [u8; 3],
    pub note: String,
    /// What was drawn, in 0..1 of the page as it is shown.
    pub lines: Vec<Vec<PagePoint>>,
    /// How broad it was drawn, in shares of the width of the page.
    pub width: f32,
}

/// The side of a note on the page, in points.
const NOTE: f32 = 20.0;

/// `FPDF_FILEWRITE`, and what is written goes to `bytes`.
#[repr(C)]
struct Writer {
    base: sys::FileWrite,
    bytes: Vec<u8>,
}

unsafe extern "C" fn write_block(writer: *mut sys::FileWrite, data: *const c_void, size: c_ulong) -> c_int {
    if size > 0 {
        // SAFETY: PDFium passes back the writer it was given, whose first member `base` is, and as
        // many bytes as it says.
        unsafe { (*writer.cast::<Writer>()).bytes.extend_from_slice(std::slice::from_raw_parts(data.cast::<u8>(), size as usize)) };
    }
    1
}

/// Writes a copy of the PDF at `source` with `marks`, and with the `answers` in its form, to `target`,
/// which must be another file. The copy holds the source as it is, and after it what was added.
pub fn save_with_marks(source: &Path, password: &str, marks: &[Mark], answers: &[(i32, i32, Answer)], target: &Path) -> Result<(), String> {
    if let (Ok(source), Ok(target)) = (source.canonicalize(), target.canonicalize()) && source == target {
        return Err("请换一个文件名，原文件保持不变".to_owned());
    }
    // Opened by itself, so that the document on the screen stays without these.
    let document = Document::open(source, password).map_err(|error| error.message)?;
    let failed = || "无法把批注写入 PDF".to_owned();
    let mut writer = Writer { base: sys::FileWrite { version: 1, write_block: Some(write_block) }, bytes: Vec::new() };
    {
        let pdfium = pdfium();
        for mark in marks.iter().filter(|mark| !mark.rects.is_empty()) {
            let page = Page::load(&pdfium, &document, mark.page).ok_or_else(failed)?;
            add(&page, mark).ok_or_else(failed)?;
        }
        for (page, index, answer) in answers {
            document.fill_locked(&pdfium, *page, *index, answer)?;
        }
        // A form with a second one beside it is written as a whole, so that the second can be taken away.
        // SAFETY: the lock is held and the document is open.
        let whole = !answers.is_empty() && unsafe { sys::FPDF_GetFormType(document.handle()) } > sys::FORMTYPE_ACRO_FORM;
        // SAFETY: the lock is held and the document is open. The writer outlives the call.
        let saved = unsafe {
            sys::FPDF_SaveAsCopy(document.handle(), (&raw mut writer).cast(), if whole { sys::FPDF_NO_INCREMENTAL } else { sys::FPDF_INCREMENTAL })
        };
        if saved == 0 {
            return Err(failed());
        }
        if whole {
            crate::forms::hide_xfa(&mut writer.bytes);
        }
    }
    // Written beside the target first: a disk that is full leaves no half file under its name.
    let folder = target.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let beside = folder.join(format!(".ultrareader-{}.part", std::process::id()));
    std::fs::File::create(&beside)
        .and_then(|mut file| file.write_all(&writer.bytes).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&beside, target))
        .map_err(|error| {
            let _ = std::fs::remove_file(&beside);
            error.to_string()
        })
}

/// None where PDFium does not do it.
fn add(page: &Page, mark: &Mark) -> Option<()> {
    /// Closes the annotation, which stays on its page.
    struct Annotation(*mut sys::Annotation);
    impl Drop for Annotation {
        fn drop(&mut self) {
            // SAFETY: the lock is held for as long as the page is, and the handle is closed once.
            unsafe { sys::FPDFPage_CloseAnnot(self.0) };
        }
    }

    let subtype = match mark.kind {
        MarkKind::Highlight => sys::FPDF_ANNOT_HIGHLIGHT,
        MarkKind::Underline => sys::FPDF_ANNOT_UNDERLINE,
        MarkKind::Strikeout => sys::FPDF_ANNOT_STRIKEOUT,
        MarkKind::Note => sys::FPDF_ANNOT_TEXT,
        MarkKind::Ink => sys::FPDF_ANNOT_INK,
    };
    // SAFETY: the lock is held and the page loaded.
    let annotation = Annotation(unsafe { sys::FPDFPage_CreateAnnot(page.get(), subtype) });
    if annotation.0.is_null() {
        return None;
    }
    let mut bounds: Option<sys::RectF> = None;
    let mut reach = |x: f32, y: f32| {
        let all = bounds.get_or_insert(sys::RectF { left: x, top: y, right: x, bottom: y });
        *all = sys::RectF { left: all.left.min(x), top: all.top.max(y), right: all.right.max(x), bottom: all.bottom.min(y) };
    };
    if mark.kind == MarkKind::Note {
        let (x, y) = page.position(PagePoint::new(mark.rects[0].x, mark.rects[0].y));
        for side in [-NOTE / 2.0, NOTE / 2.0] {
            reach(x as f32 + side, y as f32 + side);
        }
    }
    if mark.kind == MarkKind::Ink {
        let (left, right) = (page.position(PagePoint::new(0.0, 0.0)), page.position(PagePoint::new(1.0, 0.0)));
        let width = ((right.0 - left.0).hypot(right.1 - left.1) as f32 * mark.width).max(0.5);
        for line in mark.lines.iter().filter(|line| !line.is_empty()) {
            let mut points: Vec<sys::PointF> = line.iter().map(|point| page.position(*point)).map(|(x, y)| sys::PointF { x: x as f32, y: y as f32 }).collect();
            // A dot is a line as long as it is broad.
            if let [dot] = points[..] {
                points = vec![sys::PointF { x: dot.x - width / 2.0, y: dot.y }, sys::PointF { x: dot.x + width / 2.0, y: dot.y }];
            }
            for point in &points {
                reach(point.x - width, point.y - width);
                reach(point.x + width, point.y + width);
            }
            // SAFETY: the annotation is open, and the points are read during the call.
            if unsafe { sys::FPDFAnnot_AddInkStroke(annotation.0, points.as_ptr(), points.len()) } < 0 {
                return None;
            }
        }
        // SAFETY: the annotation is open.
        if unsafe { sys::FPDFAnnot_SetBorder(annotation.0, 0.0, 0.0, width) } == 0 {
            return None;
        }
    }
    let on_text = !matches!(mark.kind, MarkKind::Note | MarkKind::Ink);
    for rect in mark.rects.iter().filter(|_| on_text) {
        // The corners as they are read: on a turned page these are no upright box of the page's own.
        let corner = |x: f32, y: f32| {
            let (x, y) = page.position(PagePoint::new(x, y));
            (x as f32, y as f32)
        };
        let (left, top, right, bottom) = (rect.x, rect.y, rect.x + rect.width, rect.y + rect.height);
        let corners = [corner(left, top), corner(right, top), corner(left, bottom), corner(right, bottom)];
        let quad = sys::QuadPoints {
            x1: corners[0].0, y1: corners[0].1, x2: corners[1].0, y2: corners[1].1,
            x3: corners[2].0, y3: corners[2].1, x4: corners[3].0, y4: corners[3].1,
        };
        // SAFETY: the annotation is open, and the points are read during the call.
        if unsafe { sys::FPDFAnnot_AppendAttachmentPoints(annotation.0, &quad) } == 0 {
            return None;
        }
        for (x, y) in corners {
            reach(x, y);
        }
    }
    let [red, green, blue] = mark.color.map(u32::from);
    // What is drawn broad is a marker.
    let see_through = mark.kind == MarkKind::Highlight || mark.kind == MarkKind::Ink && mark.width > 0.008;
    let alpha = if see_through { 128 } else { 255 };
    let note: Vec<u16> = mark.note.encode_utf16().filter(|unit| *unit != 0).chain([0]).map(u16::to_le).collect();
    let text = |key: &CStr, value: &[u16]| unsafe { sys::FPDFAnnot_SetStringValue(annotation.0, key.as_ptr(), value.as_ptr()) != 0 };
    // SAFETY: the annotation is open, and what the calls read is alive during them. The text ends
    // with a zero.
    let done = unsafe {
        sys::FPDFAnnot_SetRect(annotation.0, &bounds?) != 0
            && sys::FPDFAnnot_SetColor(annotation.0, sys::FPDFANNOT_COLORTYPE_COLOR, red, green, blue, alpha) != 0
            // Printed too.
            && sys::FPDFAnnot_SetFlags(annotation.0, 4) != 0
            && (note.len() == 1 || text(c"Contents", &note))
    };
    done.then_some(())
}
