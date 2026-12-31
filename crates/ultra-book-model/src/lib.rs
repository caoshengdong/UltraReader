//! What a book is made of, whatever file it came from: the readers of the file formats build
//! it, and the typesetter lays it out on pages. Nothing here knows a file format or a font.

use std::sync::Arc;

/// A book: its sections in reading order, and what they refer to.
#[derive(Clone)]
pub struct Book {
    /// Empty where the file names none.
    pub title: String,
    pub author: String,
    /// A BCP 47 tag such as `zh` or `en-GB`, or empty.
    pub language: String,
    pub kind: Kind,
    /// Chapters, or whatever parts the file is made of, in reading order. Each starts a page.
    pub sections: Vec<Section>,
    /// The table of contents, in reading order.
    pub outline: Vec<OutlineEntry>,
    /// The pictures that blocks and spans name by their index.
    pub pictures: Arc<dyn Pictures>,
    /// The picture of the cover, where the file names one.
    pub cover: Option<usize>,
    /// The pages follow each other from right to left, as in a manga or a Hebrew book.
    pub right_to_left: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Text that is laid out anew for every page size and type size.
    Text,
    /// Pictures only, one a page, each as large as its page: a comic.
    Pictures,
}

/// The pictures of a book, read when they are asked for: a comic has hundreds of them.
pub trait Pictures: Send + Sync {
    fn len(&self) -> usize;
    /// The file of a picture as it is in the book (PNG, JPEG, GIF, WebP, SVG...), or `None`
    /// where it cannot be read.
    fn bytes(&self, index: usize) -> Option<Vec<u8>>;
    /// Its name in the book, for messages.
    fn name(&self, index: usize) -> String;
}

/// A book without pictures.
pub struct NoPictures;

impl Pictures for NoPictures {
    fn len(&self) -> usize {
        0
    }
    fn bytes(&self, _: usize) -> Option<Vec<u8>> {
        None
    }
    fn name(&self, _: usize) -> String {
        String::new()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    /// What links name this section by: the path of its file in an EPUB, or empty.
    pub name: String,
    pub blocks: Vec<Block>,
}

/// A paragraph, a heading, a picture: what stands below one another on a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    /// The text, in runs of one style. Empty for a picture, a rule and a page break.
    pub spans: Vec<Span>,
    pub align: Align,
    /// Steps from the margin: one for each list or quotation the block is in.
    pub indent: u8,
    /// What stands before a list item (`•`, `3.`), or empty.
    pub marker: String,
    /// The block is part of a quotation.
    pub quote: bool,
    /// The names this place answers to: the targets of links and of the outline (`id`s).
    pub anchors: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlockKind {
    #[default]
    Paragraph,
    /// 1 is the largest, 6 the smallest.
    Heading(u8),
    /// A picture on lines of its own, by its index in the book's pictures.
    Picture(usize),
    /// Text whose spaces and line breaks are kept, in a typewriter face.
    Preformatted,
    /// A line across the page.
    Rule,
    /// What follows starts a new page.
    PageBreak,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// As the reader's settings say: justified or ragged, with the language's direction.
    #[default]
    Auto,
    Start,
    Center,
    End,
}

/// Text of one style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    /// Without line breaks, except in preformatted blocks. Spaces are already collapsed.
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    /// A typewriter face.
    pub code: bool,
    pub underline: bool,
    pub strike: bool,
    pub script: Script,
    /// Where a press on the text leads.
    pub link: Option<Target>,
    /// A picture in the line, by its index: `text` is then what to show without it.
    pub picture: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Script {
    #[default]
    Normal,
    Superscript,
    Subscript,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A page of the web, or a `mailto:` address.
    Url(String),
    /// A place in the book: a section, and an anchor in it (empty for its start).
    Place { section: usize, anchor: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineEntry {
    pub title: String,
    /// 0 for the top level.
    pub depth: u8,
    pub section: usize,
    /// An anchor in the section, or empty for its start.
    pub anchor: String,
}

impl Span {
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }
}

impl Block {
    pub fn paragraph(text: impl Into<String>) -> Self {
        Self { spans: vec![Span::text(text)], ..Self::default() }
    }

    pub fn heading(level: u8, text: impl Into<String>) -> Self {
        Self { kind: BlockKind::Heading(level), spans: vec![Span::text(text)], ..Self::default() }
    }

    /// The text of the block, without its styles.
    pub fn plain_text(&self) -> String {
        self.spans.iter().map(|span| span.text.as_str()).collect()
    }
}

impl Book {
    /// A book of text without pictures: what tests and plain formats start from.
    pub fn of_text(title: impl Into<String>, sections: Vec<Section>) -> Self {
        Self {
            title: title.into(),
            author: String::new(),
            language: String::new(),
            kind: Kind::Text,
            sections,
            outline: Vec::new(),
            pictures: Arc::new(NoPictures),
            cover: None,
            right_to_left: false,
        }
    }
}
