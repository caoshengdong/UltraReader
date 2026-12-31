//! What can be filled into a form, and what the reader marks.

use crate::{PagePoint, PageRect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Check,
    /// One of several, of which one is chosen.
    Radio,
    /// A list that drops down. With `editable` it takes other text too.
    Choice,
    List,
}

/// A field where it lies on its page. One that is on several pages is several of these.
#[derive(Clone, Debug)]
pub struct Field {
    /// Names it on its page, for as long as the file stays the same.
    pub index: i32,
    pub kind: FieldKind,
    /// In 0..1 of the page as it is shown.
    pub rect: PageRect,
    /// What the form says that it is for, else its name.
    pub label: String,
    pub value: String,
    pub options: Vec<String>,
    /// The places of the chosen ones in `options`.
    pub chosen: Vec<usize>,
    pub checked: bool,
    pub multiline: bool,
    pub secret: bool,
    pub editable: bool,
    /// Several of `options` may be chosen.
    pub several: bool,
    /// The most letters it takes, or 0.
    pub most: u32,
}

/// What is filled into a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Text(String),
    Checked(bool),
    Chosen(Vec<usize>),
}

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
