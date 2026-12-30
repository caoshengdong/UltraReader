//! EPUB 2 and 3: a ZIP archive whose package file names the pages and their order.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::Error;
use crate::css::Sheet;
use crate::encoding::decode_markup;
use crate::finish::outline_from_headings;
use crate::html::{self, Host};
use crate::markup::{Doc, El, Tag};
use crate::model::{Block, BlockKind, Book, Kind, OutlineEntry, Section, Target};
use crate::pictures::{Item, Store, base64};
use crate::source::Source;
use crate::zip::{Archive, folder_of, join_path, percent_decode};

struct ManifestItem {
    path: String,
    media: String,
    /// The item to show where this one cannot be.
    fallback: Option<String>,
}

/// The algorithms that only scramble fonts; a book that names another one is locked.
const FONT_ONLY: [&str; 2] = ["http://www.idpf.org/2008/embedding", "http://ns.adobe.com/pdf/enc#RC"];

pub(crate) fn open(source: Arc<Source>) -> Result<Book, Error> {
    let archive = Arc::new(Archive::open(source)?);
    if let Some(index) = archive.find("META-INF/encryption.xml") {
        let text = decode_markup(&archive.read(index, true)?);
        let doc = Doc::parse(&text);
        for data in doc.root().find_all("encrypteddata") {
            let algorithm = data.find("encryptionmethod").and_then(|method| method.attr("algorithm")).unwrap_or("");
            if !FONT_ONLY.contains(&algorithm) {
                return Err(Error::Protected);
            }
        }
    }

    let package_path = package_path(&archive)?;
    let package_text = decode_markup(&archive.read_named(&package_path)?);
    let doc = Doc::parse(&package_text);
    let package = doc.root().find("package").ok_or_else(|| Error::Damaged("the EPUB's package file has no package in it".into()))?;
    let folder = folder_of(&package_path);

    let mut title = String::new();
    let mut authors: Vec<String> = Vec::new();
    let mut language = String::new();
    let mut cover_id = String::new();
    if let Some(metadata) = package.child("metadata") {
        for el in metadata.find_all("title").into_iter().take(1) {
            title = el.text();
        }
        for el in metadata.find_all("creator") {
            let name = el.text();
            if !name.is_empty() && !authors.contains(&name) {
                authors.push(name);
            }
        }
        if let Some(el) = metadata.find("language") {
            language = el.text();
        }
        for meta in metadata.find_all("meta") {
            if meta.attr("name") == Some("cover") {
                cover_id = meta.attr("content").unwrap_or("").to_string();
            }
        }
    }

    let mut manifest: HashMap<String, ManifestItem> = HashMap::new();
    let mut by_path: HashMap<String, String> = HashMap::new();
    let mut cover_path = None;
    let mut nav_path = None;
    if let Some(list) = package.child("manifest") {
        for item in list.children_named("item") {
            let (Some(id), Some(href)) = (item.attr("id"), item.attr("href")) else {
                continue;
            };
            let path = join_path(folder, href);
            let media = item.attr("media-type").unwrap_or("").to_ascii_lowercase();
            let properties = item.attr("properties").unwrap_or("").to_string();
            if properties.split_ascii_whitespace().any(|word| word == "cover-image") {
                cover_path = Some(path.clone());
            }
            if properties.split_ascii_whitespace().any(|word| word == "nav") {
                nav_path = Some(path.clone());
            }
            by_path.insert(path.clone(), id.to_string());
            let fallback = item.attr("fallback").map(str::to_string);
            manifest.insert(id.to_string(), ManifestItem { path, media, fallback });
        }
    }
    if cover_path.is_none() && !cover_id.is_empty() {
        cover_path = manifest.get(&cover_id).map(|item| item.path.clone()).or_else(|| Some(join_path(folder, &cover_id)));
    }

    // The pages in the order of reading: those out of the line of reading come last.
    let mut pages: Vec<String> = Vec::new();
    let mut aside: Vec<String> = Vec::new();
    let mut ncx_path = None;
    let mut right_to_left = false;
    if let Some(spine) = package.child("spine") {
        right_to_left = spine.attr("page-progression-direction") == Some("rtl");
        ncx_path = spine.attr("toc").and_then(|id| manifest.get(id)).map(|item| item.path.clone());
        for itemref in spine.children_named("itemref") {
            let Some(item) = itemref.attr("idref").and_then(|id| manifest.get(id)).and_then(|item| shown_for(item, &manifest)) else {
                continue;
            };
            if pages.contains(&item.path) || aside.contains(&item.path) {
                continue;
            }
            if itemref.attr("linear") == Some("no") { aside.push(item.path.clone()) } else { pages.push(item.path.clone()) }
        }
    }
    pages.append(&mut aside);
    if pages.is_empty() {
        return Err(Error::Damaged("the EPUB names no pages to read".into()));
    }
    if ncx_path.is_none() {
        ncx_path = manifest.values().find(|item| item.media == "application/x-dtbncx+xml").map(|item| item.path.clone());
    }
    let section_of: HashMap<String, usize> = pages.iter().enumerate().map(|(index, path)| (path.clone(), index)).collect();

    let store = RefCell::new(Store::of_archive(archive.clone()));
    let sheets: RefCell<HashMap<String, Option<Rc<Sheet>>>> = RefCell::new(HashMap::new());
    let mut sections = Vec::with_capacity(pages.len());
    for (index, path) in pages.iter().enumerate() {
        let mut blocks = Vec::new();
        if let Some(entry) = archive.find(path) {
            let media = by_path.get(path).and_then(|id| manifest.get(id)).map_or("", |item| item.media.as_str());
            let is_picture = media.starts_with("image/") && media != "image/svg+xml" || [".jpg", ".jpeg", ".png", ".gif", ".webp"].iter().any(|end| path.to_ascii_lowercase().ends_with(end));
            if is_picture {
                blocks.push(Block { kind: BlockKind::Picture(store.borrow_mut().entry(entry)), ..Block::default() });
            } else {
                let text = decode_markup(&archive.read(entry, true)?);
                let mut host = Pages { archive: &archive, folder: folder_of(path), section: index, section_of: &section_of, store: &store, sheets: &sheets };
                blocks = html::convert(&text, &mut host, &[]);
            }
        }
        sections.push(Section { name: path.clone(), blocks });
    }

    let mut outline = Vec::new();
    if let Some(path) = nav_path.as_ref().filter(|path| archive.find(path).is_some()) {
        let text = decode_markup(&archive.read_named(path)?);
        let doc = Doc::parse(&text);
        let navs = doc.root().find_all("nav");
        let toc = navs.iter().find(|nav| nav.attr("epub:type").is_some_and(|kind| kind.split_ascii_whitespace().any(|word| word == "toc"))).or(navs.first());
        if let Some(list) = toc.and_then(|nav| nav.find("ol")) {
            nav_entries(list, 0, folder_of(path), &section_of, &mut outline);
        }
    }
    if outline.is_empty()
        && let Some(path) = ncx_path.as_ref().filter(|path| archive.find(path).is_some())
    {
        let text = decode_markup(&archive.read_named(path)?);
        let doc = Doc::parse(&text);
        if let Some(map) = doc.root().find("navmap") {
            ncx_entries(map, 0, folder_of(path), &section_of, &mut outline);
        }
    }
    if outline.is_empty() {
        outline = outline_from_headings(&mut sections, 3);
    }

    let mut store = store.into_inner();
    let cover = cover_path
        .and_then(|path| archive.find(&path))
        .filter(|entry| {
            let name = archive.entries()[*entry].name.to_ascii_lowercase();
            !(name.ends_with(".xhtml") || name.ends_with(".html") || name.ends_with(".htm"))
        })
        .map(|entry| store.entry(entry));
    Ok(Book { title, author: authors.join(", "), language, kind: Kind::Text, sections, outline, pictures: Arc::new(store), cover, right_to_left })
}

/// What is shown for an item of the reading order: itself, or the first of its fallbacks that is a page or a picture.
/// A book may name a film or a program there, whose bytes are no text.
fn shown_for<'a>(item: &'a ManifestItem, manifest: &'a HashMap<String, ManifestItem>) -> Option<&'a ManifestItem> {
    const PAGES: [&str; 5] = ["html", "htm", "xhtml", "xml", "svg"];
    const PICTURES: [&str; 5] = ["jpg", "jpeg", "png", "gif", "webp"];
    let shown = |item: &ManifestItem| {
        let end = item.path.rsplit_once('.').map(|(_, end)| end.to_ascii_lowercase()).unwrap_or_default();
        // Many books name a wrong type, so either of the two will do.
        item.media.is_empty() || item.media.contains("html") || item.media.contains("xml") || item.media.starts_with("text/")
            || PAGES.contains(&end.as_str()) || PICTURES.contains(&end.as_str())
            || PICTURES.iter().any(|kind| item.media.strip_prefix("image/") == Some(kind))
    };
    let mut item = item;
    // Fallbacks may lead round in a circle.
    for _ in 0..=manifest.len().min(16) {
        if shown(item) {
            return Some(item);
        }
        item = manifest.get(item.fallback.as_ref()?)?;
    }
    None
}

/// The path of the package file: what the container names, or the first `.opf` there is.
fn package_path(archive: &Archive) -> Result<String, Error> {
    if let Some(index) = archive.find("META-INF/container.xml") {
        let text = decode_markup(&archive.read(index, true)?);
        let doc = Doc::parse(&text);
        for rootfile in doc.root().find_all("rootfile") {
            if let Some(path) = rootfile.attr("full-path").map(|path| join_path("", path))
                && archive.find(&path).is_some()
            {
                return Ok(path);
            }
        }
    }
    archive
        .entries()
        .iter()
        .find(|entry| entry.name.to_ascii_lowercase().ends_with(".opf"))
        .map(|entry| entry.name.clone())
        .ok_or_else(|| Error::Damaged("the EPUB has no package file".into()))
}

/// Where a reference in the book leads: the section of its file and the anchor in it.
fn place_of(href: &str, folder: &str, section_of: &HashMap<String, usize>) -> Option<(usize, String)> {
    let (path, anchor) = href.split_once('#').unwrap_or((href, ""));
    let path = path.split('?').next().unwrap_or("");
    let section = *section_of.get(&join_path(folder, path))?;
    Some((section, percent_decode(anchor)))
}

fn nav_entries(list: El<'_, '_>, depth: usize, folder: &str, section_of: &HashMap<String, usize>, outline: &mut Vec<OutlineEntry>) {
    for item in list.children_named("li") {
        if outline.len() >= 100_000 {
            return;
        }
        let label = item.children().find(|child| matches!(child.name(), "a" | "span"));
        let place = label.and_then(|label| label.attr("href")).and_then(|href| place_of(href.trim(), folder, section_of));
        if let (Some(label), Some((section, anchor))) = (label, place) {
            outline.push(OutlineEntry { title: label.text(), depth: depth.min(250) as u8, section, anchor });
        } else if let Some(label) = label {
            // A heading of the outline that leads nowhere itself: it leads where its first
            // entry does.
            let first = item.find("a").and_then(|a| a.attr("href")).and_then(|href| place_of(href.trim(), folder, section_of));
            if let Some((section, anchor)) = first {
                outline.push(OutlineEntry { title: label.text(), depth: depth.min(250) as u8, section, anchor });
            }
        }
        if let Some(inner) = item.child("ol") {
            nav_entries(inner, depth + 1, folder, section_of, outline);
        }
    }
}

fn ncx_entries(parent: El<'_, '_>, depth: usize, folder: &str, section_of: &HashMap<String, usize>, outline: &mut Vec<OutlineEntry>) {
    for point in parent.children_named("navpoint") {
        if outline.len() >= 100_000 {
            return;
        }
        let title = point.child("navlabel").map(|label| label.text()).unwrap_or_default();
        let place = point.child("content").and_then(|content| content.attr("src")).and_then(|src| place_of(src.trim(), folder, section_of));
        if let Some((section, anchor)) = place {
            outline.push(OutlineEntry { title, depth: depth.min(250) as u8, section, anchor });
        }
        ncx_entries(point, depth + 1, folder, section_of, outline);
    }
}

struct Pages<'a> {
    archive: &'a Arc<Archive>,
    /// The folder of the page that is read, for what it names relative to itself.
    folder: &'a str,
    section: usize,
    section_of: &'a HashMap<String, usize>,
    store: &'a RefCell<Store>,
    sheets: &'a RefCell<HashMap<String, Option<Rc<Sheet>>>>,
}

pub(crate) fn has_scheme(href: &str) -> bool {
    let name_end = href.find(':').unwrap_or(0);
    name_end > 1 && href[..name_end].chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// A link out of the book, where it is one a reader may follow.
pub(crate) fn outside_link(href: &str) -> Option<Target> {
    let lower = href.to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|scheme| lower.starts_with(scheme)).then(|| Target::Url(href.to_string()))
}

/// The picture a `data:` address holds.
pub(crate) fn data_picture(src: &str, store: &mut Store) -> Option<usize> {
    let rest = src.strip_prefix("data:")?;
    let (kind, data) = rest.split_once(',')?;
    if !kind.starts_with("image/") || data.len() > 64 << 20 {
        return None;
    }
    let bytes = if kind.ends_with(";base64") { base64(data.as_bytes()) } else { percent_decode(data).into_bytes() };
    Some(store.add("picture in the page", Item::Memory(bytes)))
}

impl Pages<'_> {
    /// The style sheet at `path`, read once for all the pages that name it.
    fn sheet(&self, path: &str) -> Option<Rc<Sheet>> {
        if let Some(known) = self.sheets.borrow().get(path) {
            return known.clone();
        }
        self.sheets.borrow_mut().insert(path.to_string(), None);
        let text = self.archive.find(path).and_then(|entry| self.archive.read(entry, false).ok()).map(|data| decode_markup(&data))?;
        let folder = folder_of(path);
        let sheet = Rc::new(Sheet::parse(&text, &mut |name| {
            if has_scheme(name) {
                return None;
            }
            let entry = self.archive.find(&join_path(folder, name))?;
            self.archive.read(entry, false).ok().map(|data| decode_markup(&data))
        }));
        self.sheets.borrow_mut().insert(path.to_string(), Some(sheet.clone()));
        Some(sheet)
    }
}

impl Host for Pages<'_> {
    fn link(&mut self, tag: &Tag<'_>) -> Option<Target> {
        let href = tag.attr_local("href")?.trim();
        if let Some(anchor) = href.strip_prefix('#') {
            return Some(Target::Place { section: self.section, anchor: percent_decode(anchor) });
        }
        if has_scheme(href) {
            return outside_link(href);
        }
        let (section, anchor) = place_of(href, self.folder, self.section_of)?;
        Some(Target::Place { section, anchor })
    }

    fn picture(&mut self, tag: &Tag<'_>) -> Option<usize> {
        let src = tag.attr("src").or_else(|| tag.attr_local("href"))?.trim();
        if src.starts_with("data:") {
            return data_picture(src, &mut self.store.borrow_mut());
        }
        if has_scheme(src) {
            return None;
        }
        let path = src.split(['#', '?']).next().unwrap_or("");
        let entry = self.archive.find(&join_path(self.folder, path))?;
        Some(self.store.borrow_mut().entry(entry))
    }

    fn stylesheet(&mut self, href: &str) -> Option<Rc<Sheet>> {
        if has_scheme(href) {
            return None;
        }
        self.sheet(&join_path(self.folder, href.split(['#', '?']).next().unwrap_or("")))
    }

    fn drawing(&mut self, svg: &str) -> Option<usize> {
        Some(self.store.borrow_mut().add("drawing in the page", Item::Memory(svg.as_bytes().to_vec())))
    }
}
