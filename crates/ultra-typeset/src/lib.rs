//! Lays a book out on pages and draws the pages.
//!
//! A [`Typeset`] is made from a [`model::Book`] and [`Settings`]. It then answers what a
//! reader of pages asks: how many pages there are, what a page looks like, where a phrase
//! is, what text lies between two points, where a link leads, and where a place of the text
//! is once the type size has changed.
//!
//! Fonts are those of the system. Every length of [`Settings`] is in points; every
//! [`Rect`] and every point is a fraction of the page from its top left corner.

pub use ultra_book_model as model;

#[cfg(target_vendor = "apple")]
mod system_font;
mod chars;
mod fonts;
mod hyphens;
mod layout;
mod page;
mod para;
mod pictures;
mod query;
mod render;

use std::collections::HashMap;
use std::sync::Arc;

pub use fonts::{Family, InstalledFont};
pub use query::{search_book, search_book_as};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The page, in points (1/72 inch). Default 420 × 595.
    pub page_width: f32,
    pub page_height: f32,
    /// White around the text, in points. Default 42.
    pub margin: f32,
    /// Body type size in points. Default 11.5.
    pub font_size: f32,
    /// Line height as a multiple of the type size. Default 1.55.
    pub line_height: f32,
    pub family: Family,
    /// A family installed on this system, for every writing it has letters of; `family` sets the
    /// rest. Default empty: `family` sets everything. [`installed_fonts`] tells the names.
    pub font: String,
    /// Lines end flush on both sides. Default true.
    pub justify: bool,
    /// Room between paragraphs, as a multiple of the line height. Default: as the language has it.
    pub paragraph_gap: Option<f32>,
    /// How far the first line of a paragraph stands in, in ems. Default: as the language has it.
    pub indent: Option<f32>,
    /// Added after every letter, in ems. Default 0.
    pub letter_spacing: f32,
    /// How much thicker the strokes are drawn, in ems. The lines stay as they are. Default 0.
    pub weight: f32,
    /// Long words are parted at the end of a line, where patterns for the book's language are
    /// installed. Default false.
    pub hyphenate: bool,
}

/// Whether long words of a language, such as `en` or `de-AT`, can be parted: patterns for it are installed.
pub fn hyphenates(language: &str) -> bool {
    hyphens::patterns(language).is_some()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            page_width: 420.0,
            page_height: 595.0,
            margin: 42.0,
            font_size: 11.5,
            line_height: 1.55,
            family: Family::Serif,
            font: String::new(),
            justify: true,
            paragraph_gap: None,
            indent: None,
            letter_spacing: 0.0,
            weight: 0.0,
            hyphenate: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub paper: [u8; 3],
    pub ink: [u8; 3],
    pub link: [u8; 3],
    /// Draw pictures darker, for a dark page.
    pub dim_pictures: bool,
}

impl Colors {
    /// Black on white.
    pub const LIGHT: Colors = Colors { paper: [255, 255, 255], ink: [28, 28, 30], link: [0, 96, 200], dim_pictures: false };
    /// Light grey on near black.
    pub const DARK: Colors = Colors { paper: [24, 24, 26], ink: [214, 214, 218], link: [110, 170, 255], dim_pictures: true };
}

impl Default for Colors {
    fn default() -> Self {
        Self::LIGHT
    }
}

/// 0..1 of the page from its top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A place in the text that survives a new layout: a block of a section and a byte offset
/// into the block's plain text (`Block::plain_text()`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub section: u32,
    pub block: u32,
    pub offset: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutlinePage {
    pub title: String,
    pub depth: u8,
    /// From 0; -1 where the entry leads nowhere.
    pub page: i32,
}

/// A match in a book that is not laid out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookMatch {
    /// Its first character.
    pub place: Place,
    pub before: String,
    pub text: String,
    pub after: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub page: usize,
    /// The text around the match, for showing it in a list.
    pub before: String,
    pub text: String,
    pub after: String,
    /// On `page`; a match that goes on to the next page has only its first part here.
    pub rects: Vec<Rect>,
    /// The first character of the match, and the place just after its last one.
    pub from: Place,
    pub to: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub text: String,
    pub rects: Vec<Rect>,
    /// The first selected character, and the place just after the last one.
    pub from: Place,
    pub to: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    Url(String),
    Page {
        page: usize,
        /// 0..1 down the page.
        y: f32,
    },
}

/// A book laid out on pages.
pub struct Typeset {
    book: Arc<model::Book>,
    settings: Settings,
    geometry: layout::Geometry,
    pictures: pictures::Pictures,
    content: Content,
    /// The block every name of every section stands at.
    anchors: HashMap<(u32, String), u32>,
}

enum Content {
    Text(layout::Laid),
    /// A picture a page: the picture, the size of its page in points, and its place.
    Pictures(Vec<(usize, (f32, f32), Place)>),
}

/// The families a setting leads to on this system, by what they are used for: `latin`,
/// `simplified chinese`, `traditional chinese`, `japanese`, `korean` and `mono`.
pub fn font_families(family: Family) -> Vec<(&'static str, String)> {
    fonts::fonts().report(family)
}

/// The families of this system that text can be set in, by name. It reads every font: ask from a
/// thread that may wait. The answer is kept.
pub fn installed_fonts() -> &'static [InstalledFont] {
    fonts::fonts().installed()
}

impl Typeset {
    /// Lays the whole book out.
    pub fn new(book: Arc<model::Book>, settings: Settings) -> Typeset {
        let geometry = layout::Geometry::new(&settings);
        let pictures = pictures::Pictures::new(book.pictures.clone());
        let mut anchors = HashMap::new();
        for (section_index, section) in book.sections.iter().enumerate() {
            for (block_index, block) in section.blocks.iter().enumerate() {
                for anchor in &block.anchors {
                    anchors.entry((section_index as u32, anchor.clone())).or_insert(block_index as u32);
                }
            }
        }
        let content = match book.kind {
            model::Kind::Text => Content::Text(layout::lay_out(&book, &geometry, &pictures)),
            model::Kind::Pictures => {
                use rayon::prelude::*;
                let longer = geometry.page_width.max(geometry.page_height);
                let pages = layout::comic(&book)
                    .par_iter()
                    .map(|(picture, place)| {
                        let size = match pictures.size(*picture) {
                            Some((width, height)) => {
                                let (width, height) = (width as f32, height as f32);
                                let scale = longer / width.max(height);
                                ((width * scale).max(1.0), (height * scale).max(1.0))
                            }
                            None => (geometry.page_width, geometry.page_height),
                        };
                        (*picture, size, *place)
                    })
                    .collect();
                Content::Pictures(pages)
            }
        };
        Typeset { book, settings, geometry, pictures, content, anchors }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The book the pages are made of.
    pub fn book(&self) -> &Arc<model::Book> {
        &self.book
    }

    /// At least 1.
    pub fn page_count(&self) -> usize {
        match &self.content {
            Content::Text(laid) => laid.pages.len().max(1),
            Content::Pictures(pages) => pages.len().max(1),
        }
    }

    /// In points.
    pub fn page_size(&self, page: usize) -> (f32, f32) {
        match &self.content {
            Content::Pictures(pages) if !pages.is_empty() => pages[page.min(pages.len() - 1)].1,
            _ => (self.geometry.page_width, self.geometry.page_height),
        }
    }

    /// RGBA8, opaque, exactly width × height × 4 bytes: the page scaled to fill the bitmap.
    pub fn render(&self, page: usize, width: u32, height: u32, colors: &Colors) -> Vec<u8> {
        render::render(self, page, width, height, colors)
    }
}

const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<Typeset>();
};
