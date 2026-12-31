//! Reads PDFs through PDFium: pages as pixels, their text, links and the outline.
//!
//! A [`Document`] is an open PDF. PDFium is not safe to use from several threads, so every call
//! into it, from any document, waits for one lock that the whole process shares: documents can
//! be used from any thread, one call at a time.
//!
//! A document can be told to use [`Engine::PdfiumRs`] instead. That engine is young, so PDFium has
//! the document open as well and does what the other one leaves out.
//!
//! Without the feature `pdfium`, as on phones, nothing of it is linked: pdfium-rs alone reads the
//! documents, and what it cannot do yet (fill in forms, write marks into a copy) is refused.
//!
//! [`shared`] holds one document for the whole process, as an application with one open
//! document wants it, and [`json`] writes the answers as the text the interface reads.

#[cfg(feature = "pdfium")]
mod annotate;
mod colors;
mod columns;
mod common;
#[cfg(feature = "pdfium")]
mod document;
#[cfg(not(feature = "pdfium"))]
#[path = "document_alone.rs"]
mod document;
mod flow;
#[cfg(feature = "pdfium")]
mod forms;
mod kinds;
mod reflow;
mod refs;
mod rust_engine;
mod words;
pub mod json;
pub mod shared;
#[cfg(feature = "pdfium")]
mod sys;
pub mod unicode;

pub use reflow::{FlowKind, FlowPart};
pub use kinds::{Answer, Field, FieldKind, Mark, MarkKind};
pub use flow::{PageLines, TextLine, headings};
pub use colors::{PageColors, Tone, apply_page_colors, darken, recolor, set_own_tone};
pub use words::Cut;
pub use common::{OpenError, OpenFailure, SEARCH_TIME, whole_place};
pub use document::{Document, warm_up_renderer};

/// What draws the pages of a PDF and reads their text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Engine {
    #[default]
    Pdfium = 0,
    /// PDFium rewritten in Rust: <https://github.com/caoshengdong/pdfium-rs>.
    PdfiumRs = 1,
}

impl Engine {
    /// The engine of a number, PDFium for one that is unknown.
    pub fn from_index(index: i32) -> Self {
        if index == 1 { Self::PdfiumRs } else { Self::Pdfium }
    }
}

/// The order of the four bytes of a pixel: blue or red first, alpha last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PixelOrder {
    #[default]
    Bgra,
    Rgba,
}

/// A rendered page: rows of pixels of four bytes from the top, opaque.
///
/// The pixels are the memory that PDFium drew into. Nothing copies them: a page on a large
/// screen is tens of megabytes, and every copy of it takes longer than drawing it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub order: PixelOrder,
}

impl Image {
    /// The pixels alone, without a copy.
    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }
}

impl std::ops::Deref for Image {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.pixels
    }
}

impl AsRef<[u8]> for Image {
    fn as_ref(&self) -> &[u8] {
        &self.pixels
    }
}

/// The most pixels of one side of a rendered page. A page that would be larger is rendered with
/// fewer pixels and shown enlarged.
pub const MAXIMUM_IMAGE_SIDE: i32 = 8192;
/// The most pixels of a rendered page.
pub const MAXIMUM_IMAGE_PIXELS: usize = 32_000_000;

/// The size of a page in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

/// 0..1 of the page as it is shown without extra rotation, from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PagePoint {
    pub x: f32,
    pub y: f32,
}

impl PagePoint {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A part of a page, in the measure of [`PagePoint`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PageRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A heading of the outline. `page` is -1 for a heading that leads nowhere.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OutlineItem {
    pub title: String,
    pub page: i32,
    pub depth: i32,
}

/// A place where the text searched for was found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextMatch {
    pub rects: Vec<PageRect>,
    /// The words around the match, to recognize it in a list.
    pub before: String,
    pub text: String,
    pub after: String,
}

/// What a search found in a short time.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SearchResults {
    /// The matches and the pages they are on, in reading order.
    pub matches: Vec<(i32, TextMatch)>,
    /// The page to go on with.
    pub next: i32,
}

/// Selected text and where it is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextSelection {
    pub text: String,
    pub rects: Vec<PageRect>,
}

/// A link leads to a page of the document, or to an address outside it and then `page` is -1.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageLink {
    pub page: i32,
    pub address: String,
    /// How far down that page it leads, 0..1. 0 where the document does not say.
    pub y: f32,
    /// How far across it, in the same way.
    pub x: f32,
}

impl PageLink {
    fn page(page: i32, (x, y): (f32, f32)) -> Self {
        Self { page, address: String::new(), y, x }
    }

    fn address(address: String) -> Self {
        Self { page: -1, address, y: 0.0, x: 0.0 }
    }
}

/// A link with its place on the page. `y` of the link is left at 0: [`Document::link_at`] tells it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedLink {
    pub rects: Vec<PageRect>,
    pub link: PageLink,
}

impl PlacedLink {
    /// Whether the middle of `rect` is on the link.
    fn covers(&self, rect: &PageRect) -> bool {
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        self.rects.iter().any(|own| x >= own.x && x <= own.x + own.width && y >= own.y && y <= own.y + own.height)
    }
}
