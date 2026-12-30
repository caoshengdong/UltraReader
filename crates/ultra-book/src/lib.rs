//! Opens e-books and hands each out as the one model the typesetter lays out on pages: EPUB 2
//! and 3, FictionBook (FB2), Mobipocket and KF8 (MOBI, AZW3) without DRM, HTML, Markdown, Word (DOCX) and
//! OpenDocument (ODT) texts, plain text, and
//! comics in ZIP and tape archives (CBZ, CBT).
//!
//! Everything is read from the published descriptions of the formats. A file that is broken,
//! cut short or made to mislead gives an [`Error`], never a panic.

pub use catalog::{Catalog, Entry, read_catalog, search_address};
pub use ultra_book_model as model;

mod catalog;
pub mod chinese;
mod comic;
mod css;
pub mod dictionary;
mod encoding;
mod epub;
mod fb2;
mod finish;
mod html;
mod inline;
mod markup;
mod mobi;
mod office;
mod page;
mod pictures;
mod source;
mod txt;
mod zip;

#[cfg(test)]
#[path = "../examples/support/mod.rs"]
mod testkit;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::Arc;

use source::Source;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Epub,
    Fb2,
    Mobi,
    Text,
    Comic,
    Html,
    Markdown,
    /// A document of Word.
    Docx,
    /// A text of OpenDocument, as LibreOffice writes it.
    Odt,
}

/// The lower-case file extensions of the books this crate opens, for file dialogs. FB2 in a
/// ZIP archive (`.fb2.zip`) is known by what is in it.
pub const EXTENSIONS: &[&str] = &["epub", "fb2", "fbz", "mobi", "azw", "azw3", "prc", "txt", "cbz", "cbt", "html", "htm", "xhtml", "md", "markdown", "docx", "docm", "odt"];

#[derive(Debug)]
pub enum Error {
    /// The file cannot be read.
    Io(String),
    /// Not a format this crate reads (say which, e.g. a RAR comic).
    Unsupported(String),
    /// The file is broken; what is wrong.
    Damaged(String),
    /// The book is protected by DRM.
    Protected,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(what) => write!(f, "The file cannot be read: {what}."),
            Error::Unsupported(what) => write!(f, "This book cannot be opened: {what}."),
            Error::Damaged(what) => write!(f, "The book is damaged: {what}."),
            Error::Protected => write!(f, "The book is protected by DRM and cannot be opened."),
        }
    }
}

impl std::error::Error for Error {}

/// What kind of book a file is: by its content first (its first bytes, what a ZIP archive
/// holds), then by its name. `None` for what this crate does not open.
pub fn format_of(path: &Path) -> Option<Format> {
    let source = Arc::new(Source::open(path).ok()?);
    sniff(&source, &file_name(path))
}

/// Opens a book.
pub fn open(path: &Path) -> Result<model::Book, Error> {
    open_source(Source::open(path)?, &file_name(path), path.parent())
}

/// Opens a book that is held in memory. `name` is its file name: it tells the format where the
/// content does not, and gives a text or a comic its title.
pub fn open_bytes(name: &str, data: Vec<u8>) -> Result<model::Book, Error> {
    open_source(Source::memory(data), name, None)
}

/// As [`format_of`], for a book that is held in memory.
pub fn format_of_bytes(name: &str, data: &[u8]) -> Option<Format> {
    sniff(&Arc::new(Source::memory(data.to_vec())), name)
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The name of a file without its extension.
fn stem(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    for double in [".fb2.zip", ".txt.zip"] {
        if lower.ends_with(double) {
            return name[..name.len() - double.len()].to_string();
        }
    }
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[..dot].to_string(),
        _ => name.to_string(),
    }
}

fn by_name(name: &str) -> Option<Format> {
    let lower = name.to_ascii_lowercase();
    let ends = |extensions: &[&str]| extensions.iter().any(|extension| lower.ends_with(extension));
    if ends(&[".epub"]) {
        Some(Format::Epub)
    } else if ends(&[".fb2", ".fbz", ".fb2.zip"]) {
        Some(Format::Fb2)
    } else if ends(&[".mobi", ".azw", ".azw3", ".prc"]) {
        Some(Format::Mobi)
    } else if ends(&[".txt"]) {
        Some(Format::Text)
    } else if ends(&[".cbz", ".cbt"]) {
        Some(Format::Comic)
    } else if ends(&[".html", ".htm", ".xhtml"]) {
        Some(Format::Html)
    } else if ends(&[".md", ".markdown"]) {
        Some(Format::Markdown)
    } else if ends(&[".docx", ".docm"]) {
        Some(Format::Docx)
    } else if ends(&[".odt"]) {
        Some(Format::Odt)
    } else {
        None
    }
}

fn sniff(source: &Arc<Source>, name: &str) -> Option<Format> {
    let head = source.head(4096);
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        if let Ok(archive) = zip::Archive::open(source.clone()) {
            let names: Vec<String> = archive.entries().iter().map(|entry| entry.name.to_lowercase()).collect();
            if office::is_docx(&names) {
                return Some(Format::Docx);
            }
            if archive.find("mimetype").and_then(|entry| archive.read(entry, false).ok()).is_some_and(|kind| office::is_odt(&kind)) {
                return Some(Format::Odt);
            }
            if names.iter().any(|name| name == "mimetype" || name == "meta-inf/container.xml" || name.ends_with(".opf")) {
                return Some(Format::Epub);
            }
            if names.iter().any(|name| name.ends_with(".fb2")) {
                return Some(Format::Fb2);
            }
            if names.iter().any(|name| comic::is_picture(name)) {
                return Some(Format::Comic);
            }
        }
        return by_name(name);
    }
    if head.len() >= 68 && (head[60..68] == *b"BOOKMOBI" || head[60..68] == *b"TEXtREAd") {
        return Some(Format::Mobi);
    }
    if comic::is_tar_comic(source) {
        return Some(Format::Comic);
    }
    let text: String = head.iter().filter(|byte| **byte != 0).map(|byte| *byte as char).collect();
    if text.contains("<FictionBook") {
        return Some(Format::Fb2);
    }
    by_name(name)
}

/// What a file is, where it is of a kind that is known and not opened.
fn foreign(head: &[u8], name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    if head.starts_with(b"Rar!\x1A\x07") {
        return Some(if lower.ends_with(".cbr") { "RAR comics (CBR) are not supported; repack the comic as CBZ" } else { "RAR archives are not supported" }.into());
    }
    if head.starts_with(b"7z\xBC\xAF\x27\x1C") {
        return Some("7z archives (CB7) are not supported; repack the comic as CBZ".into());
    }
    if head.starts_with(b"%PDF-") {
        return Some("this is a PDF, not an e-book of the kinds read here".into());
    }
    if head.starts_with(b"\xEADRMION") || head.starts_with(b"CONT\x02\x00") || lower.ends_with(".kfx") {
        return Some("Kindle KFX books are not supported".into());
    }
    if head.starts_with(b"TPZ") {
        return Some("Kindle Topaz books are not supported".into());
    }
    None
}

/// `folder` is where the file lies, and with it the pictures that a page of HTML names.
fn open_source(source: Source, name: &str, folder: Option<&Path>) -> Result<model::Book, Error> {
    let source = Arc::new(source);
    let head = source.head(4096);
    if let Some(what) = foreign(&head, name) {
        return Err(Error::Unsupported(what));
    }
    let book = match sniff(&source, name) {
        Some(Format::Epub) => epub::open(source)?,
        Some(Format::Fb2) => fb2::open(source)?,
        Some(Format::Mobi) => mobi::open(source, &stem(name))?,
        Some(Format::Text) => txt::open(&source.read_all()?, &stem(name))?,
        Some(Format::Comic) => comic::open(source, &stem(name))?,
        Some(Format::Html) => page::open_html(&source.read_all()?, &stem(name), folder),
        Some(Format::Markdown) => page::open_markdown(&source.read_all()?, &stem(name), folder)?,
        Some(Format::Docx) => office::open_docx(source, &stem(name))?,
        Some(Format::Odt) => office::open_odt(source, &stem(name))?,
        None => {
            let name = if name.is_empty() { "the file" } else { name };
            return Err(Error::Unsupported(format!("{name} is not a book of a kind read here (EPUB, FB2, MOBI, AZW3, HTML, Markdown, DOCX, ODT, TXT, CBZ, CBT)")));
        }
    };
    finish::finish(book)
}
