//! What a page holds once the book is laid out: everything in points from the page's top
//! left corner.

use crate::Place;
use crate::fonts::Font;

pub(crate) struct Glyph {
    pub id: u16,
    /// Where the pen is on the page.
    pub x: f32,
    /// Above the base line of its line.
    pub rise: f32,
}

/// Glyphs of one face, size and color.
pub(crate) struct GlyphRun {
    pub font: Font,
    pub size: f32,
    pub link: bool,
    pub glyphs: Vec<Glyph>,
}

/// A piece of the text that is not divided further: a letter with its accents, a ligature.
#[derive(Clone, Copy)]
pub(crate) struct Cluster {
    /// Bytes of the block's text.
    pub start: u32,
    pub end: u32,
    pub x0: f32,
    pub x1: f32,
}

pub(crate) struct LinkSpan {
    pub x0: f32,
    pub x1: f32,
    /// The span of the block that names where the link leads.
    pub span: u32,
}

/// A line under or through the text.
pub(crate) struct Stroke {
    pub x0: f32,
    pub x1: f32,
    /// Its top, below the base line.
    pub below: f32,
    pub thickness: f32,
    pub link: bool,
}

pub(crate) struct InlinePicture {
    pub picture: usize,
    pub x: f32,
    /// Its top, above the base line.
    pub above: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Default)]
pub(crate) struct Line {
    pub section: u32,
    pub block: u32,
    /// The bytes of the block's text the line stands for, the white space it ends at included.
    pub start: u32,
    pub end: u32,
    pub top: f32,
    pub height: f32,
    /// On the page once the line is placed; from the line's top before.
    pub baseline: f32,
    pub runs: Vec<GlyphRun>,
    /// In the order of the text.
    pub clusters: Vec<Cluster>,
    pub links: Vec<LinkSpan>,
    pub strokes: Vec<Stroke>,
    pub pictures: Vec<InlinePicture>,
}

pub(crate) struct PlacedPicture {
    pub picture: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Where it is in the book, and the bytes of its block's text it stands for.
    pub section: u32,
    pub block: u32,
    pub end: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    /// A rule across the page.
    Rule,
    /// The bar beside a quotation.
    Bar,
    /// The ground of a block of code.
    Shade,
}

pub(crate) struct Fill {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub tone: Tone,
}

pub(crate) struct Page {
    pub first: Place,
    pub lines: Vec<Line>,
    pub pictures: Vec<PlacedPicture>,
    pub fills: Vec<Fill>,
}
