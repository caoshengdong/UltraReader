//! KF8, the newer form of Kindle books (AZW3): the text is cut into skeletons (the frame of
//! each page) and the fragments that go into them; links name a fragment and an offset in it.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use encoding_rs::Encoding;

use crate::Error;
use crate::css::Sheet;
use crate::encoding::{decode, decode_with_places};
use crate::epub::{data_picture, outside_link};
use crate::finish::{ANYWHERE, outline_from_headings};
use crate::html::{self, Host};
use crate::markup::Tag;
use crate::model::{Book, Kind, OutlineEntry, Section, Target};
use crate::pictures::{Item, picture_kind};
use crate::source::u32be;

use super::index::Index;
use super::{Header, Images, NONE, Palm, damaged, find_all, index_outline};

/// A number in the digits 0-9 and A-V, as the links of KF8 write them.
fn base32(text: &str) -> Option<usize> {
    if text.is_empty() || text.len() > 10 {
        return None;
    }
    usize::from_str_radix(text, 32).ok()
}

/// The fragment and the offset in it that `kindle:pos:fid:XXXX:off:YYYYYYYYYY` names.
fn position(link: &str) -> Option<(usize, usize)> {
    let rest = link.strip_prefix("kindle:pos:fid:")?;
    let (fragment, rest) = rest.split_once(":off:")?;
    let digits = rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len());
    Some((base32(fragment)?, base32(&rest[..digits])?))
}

/// The number in `kindle:embed:XXXX?mime=…` or `kindle:flow:XXXX?mime=…`.
fn numbered(link: &str, kind: &str) -> Option<usize> {
    let rest = link.strip_prefix(kind)?;
    let digits = rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len());
    base32(&rest[..digits])
}

fn place_name(fragment: usize, offset: usize) -> String {
    format!("pos-{fragment}-{offset}")
}

pub(super) fn book(palm: &Palm, header: &Header, older: Option<&Header>) -> Result<Book, Error> {
    let raw = header.text(palm)?;

    // The flows: the first is the pages, the others style sheets and drawings.
    let mut flows: Vec<(usize, usize)> = Vec::new();
    if header.flows != NONE {
        let record = palm.record(header.base + header.flows as usize)?;
        if record.len() >= 12 && record[..4] == *b"FDST" {
            let table = u32be(&record, 4) as usize;
            let count = u32be(&record, 8) as usize;
            for number in 0..count.min(1 << 16) {
                let at = table + number * 8;
                if at + 8 > record.len() {
                    return Err(damaged("its list of flows is cut short"));
                }
                let (start, end) = (u32be(&record, at) as usize, u32be(&record, at + 4) as usize);
                if start > end || end > raw.len() {
                    return Err(damaged("a flow lies outside its text"));
                }
                flows.push((start, end));
            }
        }
    }
    if flows.is_empty() {
        flows.push((0, raw.len()));
    }
    let pages = &raw[..flows[0].1];

    if header.skeletons == NONE || header.fragments == NONE {
        return Err(damaged("its tables of pages are missing"));
    }
    let skeletons = Index::read(palm, header.base + header.skeletons as usize)?;
    let fragments = Index::read(palm, header.base + header.fragments as usize)?;
    // Of each fragment: where it goes, and how long it is.
    let mut pieces: Vec<(usize, usize)> = Vec::with_capacity(fragments.entries.len());
    for entry in &fragments.entries {
        let insert = std::str::from_utf8(&entry.label).ok().and_then(|digits| digits.trim().parse::<usize>().ok());
        let size = entry.tag(6).and_then(|values| values.get(1)).copied();
        match (insert, size) {
            (Some(insert), Some(size)) => pieces.push((insert, size as usize)),
            _ => return Err(damaged("an entry of its table of fragments is wrong")),
        }
    }

    // Each skeleton with its fragments put in is one page of the book. A fragment's place is
    // counted in the page as it stands with the fragments before it in.
    let mut parts: Vec<Vec<u8>> = Vec::new();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut placed: Vec<(usize, usize)> = Vec::with_capacity(pieces.len());
    let mut next_piece = 0usize;
    let mut moved = 0usize;
    for entry in &skeletons.entries {
        let count = entry.first(1).unwrap_or(0) as usize;
        let Some(&[start, size]) = entry.tag(6).and_then(|values| values.get(..2)) else {
            return Err(damaged("an entry of its table of skeletons is wrong"));
        };
        let (start, size) = (start as usize, size as usize);
        let skeleton = start.checked_add(size).and_then(|end| pages.get(start..end)).ok_or_else(|| damaged("a skeleton lies outside its text"))?;
        let mut part: Vec<u8> = Vec::with_capacity(size);
        let mut used = 0usize;
        let mut from = start + size;
        for _ in 0..count {
            let &(insert, len) = pieces.get(next_piece).ok_or_else(|| damaged("fragments of a page are missing"))?;
            let piece = from.checked_add(len).and_then(|end| pages.get(from..end)).ok_or_else(|| damaged("a fragment lies outside its text"))?;
            let at = insert.checked_sub(start).ok_or_else(|| damaged("a fragment goes before its page"))?;
            if at >= part.len() && at - part.len() <= skeleton.len() - used {
                let take = at - part.len();
                part.extend_from_slice(&skeleton[used..used + take]);
                used += take;
                part.extend_from_slice(piece);
            } else {
                // Out of order: the rest of the skeleton first, then this one into its place.
                part.extend_from_slice(&skeleton[used..]);
                used = skeleton.len();
                moved += 1;
                if moved > 4096 || at > part.len() {
                    return Err(damaged("its fragments do not fit its pages"));
                }
                part.splice(at..at, piece.iter().copied());
            }
            placed.push((parts.len(), at));
            from += len;
            next_piece += 1;
        }
        part.extend_from_slice(&skeleton[used..]);
        ranges.push((start, start + part.len()));
        parts.push(part);
    }
    if parts.is_empty() {
        return Err(damaged("it has no pages"));
    }

    // The places that links and the table of contents name, page by page.
    let mut places: Vec<Vec<(usize, String)>> = vec![Vec::new(); parts.len()];
    let mut name = |fragment: usize, offset: usize| -> Option<String> {
        let (part, at) = *placed.get(fragment)?;
        let name = place_name(fragment, offset);
        places[part].push((at.saturating_add(offset), name.clone()));
        Some(name)
    };
    for part in &parts {
        for at in find_all(part, b"kindle:pos:fid:") {
            let len = part[at..].iter().take(48).take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b':').count();
            if let Some((fragment, offset)) = std::str::from_utf8(&part[at..at + len]).ok().and_then(position) {
                name(fragment, offset);
            }
        }
    }
    let mut outline = Vec::new();
    if header.ncx != NONE
        && let Ok(index) = Index::read(palm, header.base + header.ncx as usize)
    {
        for (title, at, depth) in index_outline(&index, header.encoding) {
            let entry = &index.entries[at];
            let anchor = match entry.tag(6) {
                Some(&[fragment, offset, ..]) => name(fragment as usize, offset as usize),
                _ => None,
            };
            if let Some(anchor) = anchor {
                outline.push(OutlineEntry { title, depth, section: ANYWHERE, anchor });
            } else if let Some(offset) = entry.first(1).map(|offset| offset as usize)
                && let Some(part) = ranges.iter().position(|(start, end)| (*start..*end).contains(&offset))
            {
                // An entry that names its place by its offset in the text: the start of its page.
                outline.push(OutlineEntry { title, depth, section: part, anchor: String::new() });
            }
        }
    }
    for list in &mut places {
        list.sort_by_key(|(at, _)| *at);
        list.dedup_by(|a, b| a.1 == b.1);
    }

    // The pictures: the records from the first resource on. A book in both forms keeps them
    // with its older form.
    let records = palm.records.len();
    let is_resource = |record: usize| {
        let Some((offset, len)) = palm.records.get(record) else {
            return false;
        };
        let head = palm.source.read_at(*offset, (*len).min(16) as usize).unwrap_or_default();
        picture_kind(&head).is_some() || [&b"FONT"[..], b"RESC", b"AUDI", b"VIDE", b"CRES", b"CONT"].iter().any(|kind| head.starts_with(kind))
    };
    let mut candidates = Vec::new();
    if header.first_image != NONE {
        candidates.push(header.base + header.first_image as usize);
        candidates.push(header.first_image as usize);
    }
    if let Some(older) = older.filter(|older| older.first_image != NONE) {
        candidates.push(older.base + older.first_image as usize);
    }
    let first = candidates.iter().copied().find(|record| *record < records && is_resource(*record)).or(candidates.first().copied()).unwrap_or(usize::MAX);
    let mut images = Images::new(palm, first);
    let cover_offset = header.exth_number(201).or_else(|| older.and_then(|older| older.exth_number(201))).filter(|offset| *offset != NONE);
    let cover = cover_offset.and_then(|offset| images.numbered(offset as usize + 1));

    let mut sheets: HashMap<usize, Option<Rc<Sheet>>> = HashMap::new();
    let mut sections = Vec::with_capacity(parts.len());
    for (number, part) in parts.iter().enumerate() {
        let offsets: Vec<usize> = places[number].iter().map(|(at, _)| *at).collect();
        let (text, mapped) = decode_with_places(part, header.encoding, &offsets);
        let named: Vec<(usize, String)> = mapped.into_iter().zip(&places[number]).map(|(at, (_, name))| (at, name.clone())).collect();
        let mut host = Newer { images: &mut images, raw: &raw, flows: &flows, encoding: header.encoding, section: number, sheets: &mut sheets };
        sections.push(Section { name: String::new(), blocks: html::convert(&text, &mut host, &named) });
    }
    if outline.is_empty() {
        outline = outline_from_headings(&mut sections, 3);
    }

    let described = older.filter(|older| header.title.is_empty() && !older.title.is_empty()).unwrap_or(header);
    let title = if described.title.is_empty() { palm.name.trim().to_string() } else { described.title.clone() };
    let author = if header.authors().is_empty() { older.map(Header::authors).unwrap_or_default() } else { header.authors() };
    Ok(Book { title, author, language: header.language(), kind: Kind::Text, sections, outline, pictures: Arc::new(images.store), cover, right_to_left: false })
}

struct Newer<'a, 'p> {
    images: &'a mut Images<'p>,
    raw: &'a [u8],
    flows: &'a [(usize, usize)],
    encoding: &'static Encoding,
    section: usize,
    sheets: &'a mut HashMap<usize, Option<Rc<Sheet>>>,
}

impl Newer<'_, '_> {
    fn flow(&self, number: usize) -> Option<&[u8]> {
        let (start, end) = *self.flows.get(number)?;
        self.raw.get(start..end)
    }
}

impl Host for Newer<'_, '_> {
    fn link(&mut self, tag: &Tag<'_>) -> Option<Target> {
        let href = tag.attr_local("href")?.trim();
        if let Some((fragment, offset)) = position(href) {
            return Some(Target::Place { section: ANYWHERE, anchor: place_name(fragment, offset) });
        }
        match href.strip_prefix('#') {
            Some(anchor) => Some(Target::Place { section: self.section, anchor: anchor.to_string() }),
            None => outside_link(href),
        }
    }

    fn picture(&mut self, tag: &Tag<'_>) -> Option<usize> {
        let src = tag.attr("src").or_else(|| tag.attr_local("href"))?.trim();
        if let Some(number) = numbered(src, "kindle:embed:") {
            return self.images.numbered(number);
        }
        if let Some(number) = numbered(src, "kindle:flow:") {
            let drawing = self.flow(number)?.to_vec();
            return Some(self.images.store.add(format!("drawing {number}.svg"), Item::Memory(drawing)));
        }
        if src.starts_with("data:") {
            return data_picture(src, &mut self.images.store);
        }
        None
    }

    fn stylesheet(&mut self, href: &str) -> Option<Rc<Sheet>> {
        let number = numbered(href.trim(), "kindle:flow:")?;
        if let Some(known) = self.sheets.get(&number) {
            return known.clone();
        }
        let sheet = self.flow(number).map(|css| {
            let text = decode(css, self.encoding);
            Rc::new(Sheet::parse(&text, &mut |name| numbered(name, "kindle:flow:").and_then(|number| self.flow(number)).map(|css| decode(css, self.encoding))))
        });
        self.sheets.insert(number, sheet.clone());
        sheet
    }

    fn drawing(&mut self, svg: &str) -> Option<usize> {
        Some(self.images.store.add("drawing in the page", Item::Memory(svg.as_bytes().to_vec())))
    }
}
