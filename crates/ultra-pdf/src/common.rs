//! What both engines measure and answer with.

use std::ffi::c_int;
use std::time::Duration;

use crate::{Image, MAXIMUM_IMAGE_PIXELS, MAXIMUM_IMAGE_SIDE, PageRect};

// Page positions are measured on a square this wide, which hides the page's own box and rotation.
pub(crate) const PAGE_UNITS: c_int = 100_000;
pub(crate) const MAXIMUM_OUTLINE_ITEMS: usize = 10_000;
pub(crate) const MAXIMUM_OUTLINE_DEPTH: i32 = 32;

/// How long `Document::search_from` goes on to further pages, so that pages can be drawn in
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

/// UTF-16 up to its first zero.
pub(crate) fn until_zero(text: &[u16]) -> &[u16] {
    &text[..text.iter().position(|unit| *unit == 0).unwrap_or(text.len())]
}

/// More links than this on one page are not listed.
pub(crate) const MAX_LINKS: usize = 2000;

/// The part of an image that is not empty paper, with a little room around it.
pub(crate) fn printed_area(image: &Image) -> Option<PageRect> {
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
