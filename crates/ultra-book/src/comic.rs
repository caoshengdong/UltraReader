//! Comics: a ZIP archive of pictures, one a page, in the order of their names.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::Error;
use crate::encoding::decode_markup;
use crate::markup::Doc;
use crate::model::{Block, BlockKind, Book, Kind, OutlineEntry, Section};
use crate::pictures::Store;
use crate::source::Source;
use crate::zip::{Archive, folder_of};

/// Whether an entry of this name (in lower case) is a page of a comic: a picture that is not
/// one of the files a Mac or a file manager leaves behind.
pub(crate) fn is_picture(name: &str) -> bool {
    let file = name.rsplit('/').next().unwrap_or(name);
    if file.starts_with('.') || name.starts_with("__macosx/") || name.contains("/__macosx/") || name.split('/').any(|part| part.starts_with('.')) {
        return false;
    }
    [".jpg", ".jpeg", ".jpe", ".jfif", ".png", ".gif", ".webp", ".bmp", ".avif"].iter().any(|extension| file.ends_with(extension))
}

/// The order of names as people read them: numbers by their value (`page2` before `page10`),
/// letters without regard to case, a folder's own files before the folders in it.
pub(crate) fn natural(a: &str, b: &str) -> Ordering {
    let mut left = a.split('/').peekable();
    let mut right = b.split('/').peekable();
    loop {
        match (left.next(), right.next()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                // The loose pages of a folder come before the folders in it.
                let order = left.peek().is_some().cmp(&right.peek().is_some()).then_with(|| natural_part(x, y));
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

fn natural_part(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let run = |text: &[u8], from: usize| text[from..].iter().position(|byte| !byte.is_ascii_digit()).map_or(text.len(), |step| from + step);
            let (end_a, end_b) = (run(a, i), run(b, j));
            let strip = |digits: &[u8]| digits.iter().position(|byte| *byte != b'0').unwrap_or(digits.len());
            let (x, y) = (&a[i..end_a], &b[j..end_b]);
            let (x, y) = (&x[strip(x)..], &y[strip(y)..]);
            let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if order != Ordering::Equal {
                return order;
            }
            i = end_a;
            j = end_b;
        } else {
            let order = a[i].to_ascii_lowercase().cmp(&b[j].to_ascii_lowercase());
            if order != Ordering::Equal {
                return order;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

pub(crate) fn open(source: Arc<Source>, stem: &str) -> Result<Book, Error> {
    let archive = Arc::new(Archive::open(source)?);
    let mut pages: Vec<usize> = (0..archive.entries().len()).filter(|index| is_picture(&archive.entries()[*index].name.to_lowercase())).collect();
    if pages.is_empty() {
        return Err(Error::Damaged("the comic holds no pictures".into()));
    }
    if pages.iter().any(|index| archive.entries()[*index].encrypted) {
        return Err(Error::Protected);
    }
    pages.sort_by(|a, b| natural(&archive.entries()[*a].name, &archive.entries()[*b].name));

    let mut title = stem.to_string();
    let mut author = String::new();
    let mut language = String::new();
    let info = archive.entries().iter().position(|entry| entry.name.eq_ignore_ascii_case("ComicInfo.xml"));
    if let Some(data) = info.and_then(|index| archive.read(index, false).ok()) {
        let text = decode_markup(&data);
        let doc = Doc::parse(&text);
        if let Some(root) = doc.root().find("comicinfo") {
            let field = |name: &str| root.child(name).map(|el| el.text()).unwrap_or_default();
            let (named, series, number) = (field("title"), field("series"), field("number"));
            if !named.is_empty() {
                title = named;
            } else if !series.is_empty() {
                title = if number.is_empty() { series } else { format!("{series} #{number}") };
            }
            author = field("writer");
            language = field("languageiso");
        }
    }

    let mut store = Store::of_archive(archive.clone());
    let mut sections = Vec::with_capacity(pages.len());
    let mut outline = Vec::new();
    let mut folder_before = None;
    for entry in pages {
        let folder = folder_of(&archive.entries()[entry].name).trim_end_matches('/').to_string();
        if folder_before.as_ref() != Some(&folder) {
            if !folder.is_empty() {
                outline.push(OutlineEntry { title: folder.rsplit('/').next().unwrap_or("").to_string(), depth: 0, section: sections.len(), anchor: String::new() });
            }
            folder_before = Some(folder);
        }
        let picture = store.entry(entry);
        sections.push(Section { name: String::new(), blocks: vec![Block { kind: BlockKind::Picture(picture), ..Block::default() }] });
    }
    // One folder for all the pages is no table of contents.
    if outline.len() < 2 {
        outline.clear();
    }
    Ok(Book { title, author, language, kind: Kind::Pictures, sections, outline, pictures: Arc::new(store), cover: Some(0) })
}
