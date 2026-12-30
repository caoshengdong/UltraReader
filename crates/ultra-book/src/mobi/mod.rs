//! Mobipocket books (MOBI, PRC, AZW) and KF8 (AZW3): a Palm database whose first record
//! describes the book and whose next records hold its text, packed, and its pictures.

mod index;
mod kf8;
mod pack;

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};

use crate::Error;
use crate::css::Sheet;
use crate::encoding::{decode, decode_with_places};
use crate::epub::outside_link;
use crate::finish::{ANYWHERE, outline_from_headings};
use crate::html::{self, Host};
use crate::markup::{Kind as TokenKind, Tag, collapse, tokens};
use crate::model::{Block, BlockKind, Book, Kind, OutlineEntry, Section, Target};
use crate::pictures::{Item, Store, picture_kind};
use crate::source::{MAX_ENTRY, Source, u16be, u32be};

use index::Index;

/// What a field of the header holds where it names nothing.
const NONE: u32 = 0xFFFF_FFFF;

fn damaged(what: &str) -> Error {
    Error::Damaged(format!("the Mobipocket book is broken: {what}"))
}

/// The Palm database: named records, one after another.
pub(crate) struct Palm {
    source: Arc<Source>,
    /// Where each record starts and how long it is.
    records: Vec<(u64, u64)>,
    name: String,
    kind: [u8; 8],
}

impl Palm {
    fn open(source: Arc<Source>) -> Result<Self, Error> {
        let head = source.read_at(0, 78).map_err(|_| damaged("it is too short"))?;
        let count = u16be(&head, 76) as usize;
        if count == 0 {
            return Err(damaged("it holds no records"));
        }
        let table = source.read_at(78, count * 8).map_err(|_| damaged("its list of records is cut short"))?;
        let len = source.len();
        let mut records = Vec::with_capacity(count);
        let mut before = 78 + count as u64 * 8;
        for index in 0..count {
            let start = u32be(&table, index * 8) as u64;
            if start < before || start > len {
                return Err(damaged("a record lies outside the file (the file may be cut short)"));
            }
            if let Some(last) = records.last_mut() {
                *last = (before, start - before);
            }
            records.push((start, len - start));
            before = start;
        }
        // The last record of a book is a mark of four bytes: less of it is a file cut short.
        if let Some((start, size)) = records.last().copied()
            && size < 4
        {
            let tail = source.read_at(start, size as usize)?;
            if b"\xE9\x8E\x0D\x0A".starts_with(&tail) {
                return Err(damaged("the file is cut short"));
            }
        }
        let name_end = head[..32].iter().position(|byte| *byte == 0).unwrap_or(32);
        let name = decode(&head[..name_end], WINDOWS_1252).replace('_', " ");
        let mut kind = [0u8; 8];
        kind.copy_from_slice(&head[60..68]);
        Ok(Self { source, records, name, kind })
    }

    pub(crate) fn record(&self, index: usize) -> Result<Vec<u8>, Error> {
        let (start, size) = *self.records.get(index).ok_or_else(|| damaged("a record it names is missing"))?;
        if size > MAX_ENTRY {
            return Err(damaged("a record is larger than a record may be"));
        }
        self.source.read_at(start, size as usize)
    }
}

/// The first record of a book: PalmDOC's header, Mobipocket's, and the EXTH entries.
pub(crate) struct Header {
    /// The number of this record: the numbers the header gives count from here.
    base: usize,
    compression: u16,
    text_length: usize,
    text_records: usize,
    encryption: u16,
    version: u32,
    encoding: &'static Encoding,
    locale: u32,
    first_image: u32,
    huff_first: u32,
    huff_count: u32,
    extra_flags: u16,
    ncx: u32,
    flows: u32,
    fragments: u32,
    skeletons: u32,
    title: String,
    exth: Vec<(u32, Vec<u8>)>,
}

impl Header {
    fn read(palm: &Palm, base: usize) -> Result<Self, Error> {
        let record = palm.record(base)?;
        if record.len() < 16 {
            return Err(damaged("its header is cut short"));
        }
        let has_mobi = record.len() >= 24 && record[16..20] == *b"MOBI";
        let mobi_len = if has_mobi { u32be(&record, 20) as usize } else { 0 };
        // A field is there where the header is long enough to hold it.
        let field = |at: usize| if at + 4 <= 16 + mobi_len && at + 4 <= record.len() { u32be(&record, at) } else { NONE };
        let version = if has_mobi { field(36) } else { 0 };
        let encoding = if field(28) == 65001 { UTF_8 } else { WINDOWS_1252 };
        let mut exth = Vec::new();
        let exth_at = 16 + mobi_len;
        if has_mobi && field(128) != NONE && field(128) & 0x40 != 0 && record.len() >= exth_at + 12 && record[exth_at..exth_at + 4] == *b"EXTH" {
            let count = u32be(&record, exth_at + 8) as usize;
            let mut at = exth_at + 12;
            for _ in 0..count.min(4096) {
                if at + 8 > record.len() {
                    break;
                }
                let size = u32be(&record, at + 4) as usize;
                if size < 8 || at + size > record.len() {
                    break;
                }
                exth.push((u32be(&record, at), record[at + 8..at + size].to_vec()));
                at += size;
            }
        }
        let text_of = |tag: u32| exth.iter().find(|(key, _)| *key == tag).map(|(_, value)| collapse(&decode(value, encoding))).filter(|text| !text.is_empty());
        let mut title = text_of(503).unwrap_or_default();
        if title.is_empty() && has_mobi && field(84) != NONE && field(88) != NONE {
            let (at, len) = (field(84) as usize, field(88) as usize);
            if let Some(name) = record.get(at..at.saturating_add(len)) {
                title = collapse(&decode(name, encoding));
            }
        }
        let extra_flags = if mobi_len >= 0xE4 && version >= 5 && version != NONE { u16be(&record, 0xF2) } else { 0 };
        Ok(Self {
            base,
            compression: u16be(&record, 0),
            text_length: u32be(&record, 4) as usize,
            text_records: u16be(&record, 8) as usize,
            encryption: u16be(&record, 12),
            version,
            encoding,
            locale: if has_mobi { field(92) } else { NONE },
            first_image: field(108),
            huff_first: field(112),
            huff_count: field(116),
            extra_flags,
            ncx: field(244),
            flows: field(192),
            fragments: field(248),
            skeletons: field(252),
            title,
            exth,
        })
    }

    fn exth_text(&self, tag: u32) -> Option<String> {
        self.exth.iter().find(|(key, _)| *key == tag).map(|(_, value)| collapse(&decode(value, self.encoding))).filter(|text| !text.is_empty())
    }

    fn exth_number(&self, tag: u32) -> Option<u32> {
        self.exth.iter().find(|(key, _)| *key == tag).filter(|(_, value)| value.len() >= 4).map(|(_, value)| u32be(value, 0))
    }

    fn authors(&self) -> String {
        let names: Vec<String> = self.exth.iter().filter(|(key, _)| *key == 100).map(|(_, value)| collapse(&decode(value, self.encoding))).filter(|name| !name.is_empty()).collect();
        names.join(", ")
    }

    /// The language: what the EXTH entry says, else what the number in the header stands for.
    fn language(&self) -> String {
        if let Some(language) = self.exth_text(524) {
            return language;
        }
        let tag = match self.locale & 0xFF {
            _ if self.locale == NONE => "",
            4 => "zh",
            5 => "cs",
            6 => "da",
            7 => "de",
            8 => "el",
            9 => "en",
            10 => "es",
            11 => "fi",
            12 => "fr",
            14 => "hu",
            16 => "it",
            17 => "ja",
            18 => "ko",
            19 => "nl",
            20 => "no",
            21 => "pl",
            22 => "pt",
            25 => "ru",
            29 => "sv",
            31 => "tr",
            _ => "",
        };
        tag.to_string()
    }

    /// The text of the book, unpacked, as its bytes.
    fn text(&self, palm: &Palm) -> Result<Vec<u8>, Error> {
        let huff = match self.compression {
            1 | 2 => None,
            0x4448 => {
                if self.huff_first == NONE || self.huff_count == 0 || self.huff_count > 4096 {
                    return Err(damaged("its dictionary is missing"));
                }
                let first = self.base + self.huff_first as usize;
                let mut dictionaries = Vec::new();
                for number in 1..self.huff_count as usize {
                    dictionaries.push(palm.record(first + number)?);
                }
                Some(pack::Huff::new(&palm.record(first)?, &dictionaries)?)
            }
            other => return Err(Error::Unsupported(format!("the book's text is packed in a way that is not known (type {other})"))),
        };
        let mut out = Vec::with_capacity(self.text_length.min(64 << 20));
        for number in 1..=self.text_records {
            let record = palm.record(self.base + number).map_err(|_| damaged("records of its text are missing"))?;
            let data = &record[..record.len() - pack::trailing(&record, self.extra_flags)];
            match &huff {
                Some(huff) => huff.unpack(data, &mut out)?,
                None if self.compression == 2 => pack::palmdoc(data, &mut out)?,
                None => out.extend_from_slice(data),
            }
            if out.len() as u64 > MAX_ENTRY {
                return Err(damaged("its text is larger than a book's text may be"));
            }
        }
        if self.text_length > 0 && self.text_length < out.len() {
            out.truncate(self.text_length);
        }
        Ok(out)
    }
}

/// The pictures of the book: records from the first one the header names.
struct Images<'a> {
    palm: &'a Palm,
    store: Store,
    /// The number of the record that is picture 1.
    first: usize,
    known: HashMap<usize, Option<usize>>,
}

impl<'a> Images<'a> {
    fn new(palm: &'a Palm, first: usize) -> Self {
        Self { palm, store: Store::of_source(palm.source.clone()), first, known: HashMap::new() }
    }

    /// Picture `number` of the book, counted from 1 as the text counts them.
    fn numbered(&mut self, number: usize) -> Option<usize> {
        let record = self.first.checked_add(number.checked_sub(1)?)?;
        if let Some(known) = self.known.get(&record) {
            return *known;
        }
        let (offset, len) = *self.palm.records.get(record)?;
        let head = self.palm.source.read_at(offset, len.min(16) as usize).ok()?;
        let picture = picture_kind(&head).map(|kind| self.store.add(format!("picture {number}.{kind}"), Item::Range { offset, len }));
        self.known.insert(record, picture);
        picture
    }
}

pub(crate) fn open(source: Arc<Source>, stem: &str) -> Result<Book, Error> {
    let palm = Palm::open(source)?;
    let first = Header::read(&palm, 0)?;
    if &palm.kind == b"TEXtREAd" {
        // A text of the Palm, without Mobipocket's header.
        let title = if palm.name.trim().is_empty() { stem.to_string() } else { palm.name.clone() };
        let text = first.text(&palm)?;
        // Nothing follows the text in such a file: only its length tells that all of it is there.
        if text.len() < first.text_length {
            return Err(damaged("its text is shorter than its header says (the file may be cut short)"));
        }
        return crate::txt::open(&text, &title);
    }
    if &palm.kind != b"BOOKMOBI" {
        return Err(Error::Unsupported("this Palm database is not a Mobipocket book".into()));
    }
    if first.encryption != 0 {
        return Err(Error::Protected);
    }
    if first.version == 8 {
        return kf8::book(&palm, &first, None);
    }
    // A book in both forms: the newer one starts at the record the older one's header names.
    if let Some(boundary) = first.exth_number(121).filter(|boundary| *boundary != NONE && (*boundary as usize) < palm.records.len()) {
        let newer = Header::read(&palm, boundary as usize).and_then(|header| if header.version == 8 && header.encryption == 0 { kf8::book(&palm, &header, Some(&first)) } else { Err(damaged("no KF8 part")) });
        if let Ok(book) = newer {
            return Ok(book);
        }
    }
    older(&palm, &first)
}

/// What the text says of itself where the index does not: titles and authors of the header.
fn described(header: &Header, palm: &Palm, sections: Vec<Section>, outline: Vec<OutlineEntry>, images: Images<'_>, cover: Option<usize>) -> Book {
    let title = if header.title.is_empty() { palm.name.trim().to_string() } else { header.title.clone() };
    Book { title, author: header.authors(), language: header.language(), kind: Kind::Text, sections, outline, pictures: Arc::new(images.store), cover, right_to_left: false }
}

/// The number after `key` in `bytes` at `at`, with or without quotes.
fn number_after(bytes: &[u8], at: usize) -> Option<usize> {
    let mut at = at;
    while matches!(bytes.get(at), Some(b'"' | b'\'' | b' ')) {
        at += 1;
    }
    let digits = bytes.get(at..)?.iter().take(12).take_while(|byte| byte.is_ascii_digit()).count();
    std::str::from_utf8(&bytes[at..at + digits]).ok()?.parse().ok()
}

fn find_all(bytes: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(step) = bytes.get(at..).and_then(|rest| rest.windows(needle.len()).position(|window| window == needle)) {
        found.push(at + step);
        at += step + needle.len();
    }
    found
}

/// The entries of the book's table of contents as its index holds them: each its title, the
/// values of its tags, and how deep it lies. The entries below another follow where it says.
fn index_outline(index: &Index, encoding: &'static Encoding) -> Vec<(String, usize, u8)> {
    let entries = &index.entries;
    let title = |at: usize| entries[at].first(3).and_then(|offset| index.string(offset)).map(|text| collapse(&decode(text, encoding))).unwrap_or_default();
    let nested = entries.iter().any(|entry| entry.tag(22).is_some());
    if !nested {
        return (0..entries.len()).map(|at| (title(at), at, entries[at].first(4).unwrap_or(0).min(250) as u8)).collect();
    }
    let mut out = Vec::with_capacity(entries.len());
    let mut seen = vec![false; entries.len()];
    // The entries to visit, last first; those of the top are the ones no other names as below it.
    let mut pending: Vec<(usize, u8)> = (0..entries.len()).rev().filter(|at| entries[*at].first(4).unwrap_or(0) == 0).map(|at| (at, 0)).collect();
    while let Some((at, depth)) = pending.pop() {
        if seen[at] {
            continue;
        }
        seen[at] = true;
        out.push((title(at), at, depth));
        if let (Some(first), Some(last)) = (entries[at].first(22), entries[at].first(23)) {
            let (first, last) = (first as usize, (last as usize).min(entries.len().saturating_sub(1)));
            for below in (first..=last).rev() {
                if below < entries.len() && !seen[below] && depth < 250 {
                    pending.push((below, depth + 1));
                }
            }
        }
    }
    out
}

/// The older form: one page of HTML, its places named by their offsets in bytes.
fn older(palm: &Palm, header: &Header) -> Result<Book, Error> {
    let raw = header.text(palm)?;
    if raw.starts_with(b"%MOP") {
        return Err(Error::Unsupported("Kindle print replica books are not supported".into()));
    }
    let mut images = Images::new(palm, if header.first_image == NONE { usize::MAX } else { header.base + header.first_image as usize });
    let cover = header.exth_number(201).filter(|offset| *offset != NONE).and_then(|offset| images.numbered(offset as usize + 1));

    let lower = raw[..raw.len().min(1 << 16)].to_ascii_lowercase();
    let marked = [&b"<p"[..], b"<html", b"<div", b"<br", b"<body", b"<h1", b"<h2", b"<a "].iter().any(|tag| !find_all(&lower, tag).is_empty());
    if !marked {
        let mut book = crate::txt::book_of(&decode(&raw, header.encoding), "")?;
        let text = described(header, palm, std::mem::take(&mut book.sections), std::mem::take(&mut book.outline), images, cover);
        return Ok(text);
    }

    // Every place the text or the index names by its offset gets a name.
    let mut targets: Vec<usize> = find_all(&raw, b"filepos=").into_iter().filter_map(|at| number_after(&raw, at + 8)).collect();
    let index = if header.ncx != NONE { Index::read(palm, header.base + header.ncx as usize).ok() } else { None };
    let listed = index.as_ref().map(|index| index_outline(index, header.encoding)).unwrap_or_default();
    if let Some(index) = &index {
        targets.extend(index.entries.iter().filter_map(|entry| entry.first(1)).map(|offset| offset as usize));
    }
    targets.retain(|target| *target < raw.len());
    targets.sort_unstable();
    targets.dedup();
    let (text, mapped) = decode_with_places(&raw, header.encoding, &targets);
    let places: Vec<(usize, String)> = mapped.into_iter().zip(&targets).map(|(at, target)| (at, format!("filepos{target}"))).collect();

    // Where the book says its table of contents is.
    let contents = find_all(&lower, b"<reference").into_iter().find_map(|at| {
        let end = at + lower[at..].iter().position(|byte| *byte == b'>')? + 1;
        let tag_text = String::from_utf8_lossy(&raw[at..end]).into_owned();
        tokens(&tag_text, true).into_iter().find_map(|token| match token.kind {
            TokenKind::Open(tag) if tag.attr("type").is_some_and(|kind| kind.eq_ignore_ascii_case("toc")) => tag.attr("filepos").and_then(|digits| digits.trim().parse::<usize>().ok()),
            _ => None,
        })
    });

    let mut host = Older { images: &mut images };
    let blocks = html::convert(&text, &mut host, &places);
    drop(text);
    let mut sections = vec![Section::default()];
    for block in blocks {
        if block.kind == BlockKind::PageBreak {
            sections.push(Section::default());
        } else if let Some(last) = sections.last_mut() {
            last.blocks.push(block);
        }
    }

    let mut outline: Vec<OutlineEntry> = Vec::new();
    if let Some(index) = &index {
        for (title, at, depth) in listed {
            if let Some(offset) = index.entries[at].first(1) {
                outline.push(OutlineEntry { title, depth, section: ANYWHERE, anchor: format!("filepos{offset}") });
            }
        }
    }
    if outline.is_empty()
        && let Some(offset) = contents
    {
        outline = listed_contents(&sections, &format!("filepos{offset}"));
    }
    if outline.is_empty() {
        outline = outline_from_headings(&mut sections, 3);
    }
    Ok(described(header, palm, sections, outline, images, cover))
}

/// The table of contents as the book prints it: the links from the place named `anchor` to
/// the end of its part.
fn listed_contents(sections: &[Section], anchor: &str) -> Vec<OutlineEntry> {
    let mut outline = Vec::new();
    for section in sections {
        let Some(start) = section.blocks.iter().position(|block| block.anchors.iter().any(|name| name == anchor)) else {
            continue;
        };
        let blocks: &[Block] = &section.blocks[start..];
        let least = blocks.iter().filter(|block| block.spans.iter().any(|span| span.link.is_some())).map(|block| block.indent).min().unwrap_or(0);
        for block in blocks {
            let mut before: Option<&Target> = None;
            for span in &block.spans {
                let Some(target @ Target::Place { section, anchor }) = &span.link else {
                    before = None;
                    continue;
                };
                if before == Some(target) {
                    if let Some(last) = outline.last_mut() {
                        let entry: &mut OutlineEntry = last;
                        entry.title.push_str(&span.text);
                    }
                } else {
                    outline.push(OutlineEntry { title: span.text.clone(), depth: block.indent - least, section: *section, anchor: anchor.clone() });
                }
                before = Some(target);
            }
        }
        break;
    }
    if outline.len() < 2 {
        outline.clear();
    }
    outline
}

struct Older<'a, 'p> {
    images: &'a mut Images<'p>,
}

impl Host for Older<'_, '_> {
    fn link(&mut self, tag: &Tag<'_>) -> Option<Target> {
        if let Some(offset) = tag.attr("filepos").and_then(|digits| digits.trim().parse::<usize>().ok()) {
            return Some(Target::Place { section: ANYWHERE, anchor: format!("filepos{offset}") });
        }
        let href = tag.attr("href")?.trim();
        match href.strip_prefix('#') {
            Some(anchor) => Some(Target::Place { section: ANYWHERE, anchor: anchor.to_string() }),
            None => outside_link(href),
        }
    }

    fn picture(&mut self, tag: &Tag<'_>) -> Option<usize> {
        let number = tag.attr("recindex").or_else(|| tag.attr("hirecindex")).or_else(|| tag.attr("lorecindex"))?;
        self.images.numbered(number.trim().parse().ok()?)
    }

    fn stylesheet(&mut self, _: &str) -> Option<Rc<Sheet>> {
        None
    }

    fn drawing(&mut self, svg: &str) -> Option<usize> {
        Some(self.images.store.add("drawing in the page", Item::Memory(svg.as_bytes().to_vec())))
    }
}

/// What the tests reach into this module for.
#[cfg(test)]
pub(crate) mod tests_support {
    use super::*;
    use crate::testkit::mobi as kit;

    pub(crate) use super::index::Index;

    pub(crate) fn palmdoc_round_trip(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for chunk in data.chunks(4096) {
            pack::palmdoc(&kit::palmdoc_pack(chunk), &mut out).expect("unpacks");
        }
        out
    }

    pub(crate) fn huff_round_trip(data: &[u8]) -> Vec<u8> {
        let records = kit::huff_records();
        let huff = pack::Huff::new(&records[0], &records[1..]).expect("a dictionary");
        let mut out = Vec::new();
        for chunk in data.chunks(4096) {
            huff.unpack(&kit::huff_pack(chunk), &mut out).expect("unpacks");
        }
        out
    }

    pub(crate) fn trailing_bytes(record: &[u8], flags: u16) -> usize {
        pack::trailing(record, flags)
    }

    /// The index these records are, read as from a book.
    pub(crate) fn index_of(mut records: Vec<Vec<u8>>) -> Result<Index, Error> {
        records.push(b"\xE9\x8E\x0D\x0A".to_vec());
        let palm = Palm::open(Arc::new(Source::memory(kit::palm_db("index", b"BOOKMOBI", &records))))?;
        Index::read(&palm, 0)
    }
}
