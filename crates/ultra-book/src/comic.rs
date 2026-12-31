//! Comics: a ZIP or a tape archive of pictures, one a page, in the order of their names.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::Error;
use crate::encoding::decode_markup;
use crate::markup::Doc;
use crate::model::{Block, BlockKind, Book, Kind, OutlineEntry, Section};
use crate::pictures::{Item, Store};
use crate::source::{MAX_ENTRY, Source};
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

/// The files of a comic, whatever kind of archive holds them.
struct Files {
    names: Vec<String>,
    kind: Archived,
}

enum Archived {
    Zip(Arc<Archive>),
    /// Where each file starts, and how long it is.
    Tar(Arc<Source>, Vec<(u64, u64)>),
}

impl Files {
    fn open(source: Arc<Source>) -> Result<Self, Error> {
        if is_tar(&source.head(512)) {
            let entries = tar_entries(&source);
            let (names, places) = entries.into_iter().map(|(name, start, len)| (name, (start, len))).unzip();
            return Ok(Self { names, kind: Archived::Tar(source, places) });
        }
        let archive = Arc::new(Archive::open(source)?);
        Ok(Self { names: archive.entries().iter().map(|entry| entry.name.clone()).collect(), kind: Archived::Zip(archive) })
    }

    fn read(&self, index: usize) -> Option<Vec<u8>> {
        match &self.kind {
            Archived::Zip(archive) => archive.read(index, false).ok(),
            Archived::Tar(source, places) => places.get(index).filter(|(_, len)| *len <= MAX_ENTRY).and_then(|(start, len)| source.read_at(*start, *len as usize).ok()),
        }
    }

    fn store(&self) -> Store {
        match &self.kind {
            Archived::Zip(archive) => Store::of_archive(archive.clone()),
            Archived::Tar(source, _) => Store::of_source(source.clone()),
        }
    }

    fn picture(&self, index: usize, store: &mut Store) -> usize {
        match &self.kind {
            Archived::Zip(_) => store.entry(index),
            Archived::Tar(_, places) => store.add(self.names[index].clone(), Item::Range { offset: places[index].0, len: places[index].1 }),
        }
    }

    fn is_locked(&self, index: usize) -> bool {
        matches!(&self.kind, Archived::Zip(archive) if archive.entries()[index].encrypted)
    }
}

/// Whether a file starts with the header of a tape archive.
pub(crate) fn is_tar(head: &[u8]) -> bool {
    head.get(257..262) == Some(b"ustar")
}

/// The files of a tape archive: their names, where they start and how long they are.
fn tar_entries(source: &Source) -> Vec<(String, u64, u64)> {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes.split(|byte| *byte == 0).next().unwrap_or(&[])).into_owned();
    let mut found = Vec::new();
    let mut at = 0u64;
    // A name that is too long for its header stands in an entry before it.
    let mut long_name: Option<String> = None;
    while let Ok(header) = source.read_at(at, 512) {
        if header.iter().all(|byte| *byte == 0) || found.len() > 100_000 {
            break;
        }
        let size = if header[124] & 0x80 != 0 {
            header[128..136].iter().fold(0u64, |size, byte| size << 8 | u64::from(*byte))
        } else {
            u64::from_str_radix(text(&header[124..136]).trim(), 8).unwrap_or(0)
        };
        let start = at + 512;
        let Some(next) = size.checked_next_multiple_of(512).and_then(|size| start.checked_add(size)) else { break };
        let about = |most: u64| source.read_at(start, size.min(most) as usize).unwrap_or_default();
        match header[156] {
            b'L' => long_name = Some(text(&about(4096))),
            b'x' => {
                let records = String::from_utf8_lossy(&about(1 << 16)).into_owned();
                long_name = records.lines().find_map(|line| line.split_once(' ')?.1.strip_prefix("path=")).map(str::to_owned);
            }
            b'0' | 0 => {
                let prefix = if &header[257..263] == b"ustar\0" { text(&header[345..500]) } else { String::new() };
                let short = text(&header[..100]);
                let name = long_name.take().unwrap_or_else(|| if prefix.is_empty() { short } else { format!("{prefix}/{short}") });
                found.push((name.trim_start_matches("./").to_owned(), start, size));
            }
            _ => long_name = None,
        }
        at = next;
    }
    found
}

/// Whether an archive of this kind holds a comic.
pub(crate) fn is_tar_comic(source: &Source) -> bool {
    is_tar(&source.head(512)) && tar_entries(source).iter().any(|(name, ..)| is_picture(&name.to_lowercase()))
}

pub(crate) fn open(source: Arc<Source>, stem: &str) -> Result<Book, Error> {
    let files = Files::open(source)?;
    let mut pages: Vec<usize> = (0..files.names.len()).filter(|index| is_picture(&files.names[*index].to_lowercase())).collect();
    if pages.is_empty() {
        return Err(Error::Damaged("the comic holds no pictures".into()));
    }
    if pages.iter().any(|index| files.is_locked(*index)) {
        return Err(Error::Protected);
    }
    pages.sort_by(|a, b| natural(&files.names[*a], &files.names[*b]));

    let mut title = stem.to_string();
    let mut author = String::new();
    let mut language = String::new();
    let mut right_to_left = false;
    let info = files.names.iter().position(|name| name.eq_ignore_ascii_case("ComicInfo.xml"));
    if let Some(data) = info.and_then(|index| files.read(index)) {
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
            right_to_left = field("manga").eq_ignore_ascii_case("YesAndRightToLeft");
        }
    }

    let mut store = files.store();
    let mut sections = Vec::with_capacity(pages.len());
    let mut outline = Vec::new();
    let mut folder_before = None;
    for entry in pages {
        let folder = folder_of(&files.names[entry]).trim_end_matches('/').to_string();
        if folder_before.as_ref() != Some(&folder) {
            if !folder.is_empty() {
                outline.push(OutlineEntry { title: folder.rsplit('/').next().unwrap_or("").to_string(), depth: 0, section: sections.len(), anchor: String::new() });
            }
            folder_before = Some(folder);
        }
        let picture = files.picture(entry, &mut store);
        sections.push(Section { name: String::new(), blocks: vec![Block { kind: BlockKind::Picture(picture), ..Block::default() }] });
    }
    // One folder for all the pages is no table of contents.
    if outline.len() < 2 {
        outline.clear();
    }
    Ok(Book { title, author, language, kind: Kind::Pictures, sections, outline, pictures: Arc::new(store), cover: Some(0), right_to_left })
}
