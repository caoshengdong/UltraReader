//! FictionBook 2: one XML file with the text in nested sections and the pictures as base64 at
//! its end, alone or in a ZIP archive.

use std::collections::HashMap;
use std::sync::Arc;

use encoding_rs::{UTF_8, UTF_16BE, UTF_16LE};

use crate::Error;
use crate::encoding::{decode, markup_encoding};
use crate::epub::outside_link;
use crate::finish::ANYWHERE;
use crate::inline::Line;
use crate::markup::{Doc, El, Kind as TokenKind, Part, find, tokens};
use crate::model::{Align, Block, BlockKind, Book, Kind, OutlineEntry, Script, Section, Span, Target};
use crate::pictures::{Item, Store, base64};
use crate::source::Source;
use crate::zip::Archive;


pub(crate) fn open(source: Arc<Source>) -> Result<Book, Error> {
    let zipped = source.head(2) == b"PK";
    let raw = if zipped {
        let archive = Archive::open(source.clone())?;
        let entries = archive.entries();
        let index = entries.iter().position(|entry| entry.name.to_lowercase().ends_with(".fb2")).or((entries.len() == 1).then_some(0));
        let index = index.ok_or_else(|| Error::Damaged("the archive holds no FictionBook".into()))?;
        archive.read(index, true)?
    } else {
        source.read_all()?
    };
    // The pictures are found in the bytes as they are, so that a file on disk gives each of
    // them when it is asked for; that needs an encoding in which `<` is one byte.
    let (mut encoding, skip) = markup_encoding(&raw);
    let (raw, skip, in_file) = if encoding == UTF_16LE || encoding == UTF_16BE {
        let text = decode(&raw[skip..], encoding);
        encoding = UTF_8;
        (text.into_bytes(), 0, false)
    } else {
        (raw, skip, !zipped)
    };

    let mut store = if in_file { Store::of_source(source.clone()) } else { Store::default() };
    let mut pictures: HashMap<String, usize> = HashMap::new();
    let mut text_bytes: Vec<u8> = Vec::new();
    let mut at = skip;
    while let Some(tag_start) = find(&raw, at, b"<binary") {
        let Some(tag_end) = find(&raw, tag_start, b">") else {
            break;
        };
        if !matches!(raw.get(tag_start + 7), Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')) {
            text_bytes.extend_from_slice(&raw[at..=tag_end]);
            at = tag_end + 1;
            continue;
        }
        let content_end = find(&raw, tag_end, b"<").unwrap_or(raw.len());
        let tag_text = decode(&raw[tag_start..=tag_end], encoding);
        let id = tokens(&tag_text, false).into_iter().find_map(|token| match token.kind {
            TokenKind::Open(tag) => tag.attr("id").map(str::to_string),
            _ => None,
        });
        if let Some(id) = id
            && content_end > tag_end + 1
        {
            let (offset, len) = (tag_end as u64 + 1, (content_end - tag_end - 1) as u64);
            let item = if in_file { Item::Base64 { offset, len } } else { Item::Memory(base64(&raw[tag_end + 1..content_end])) };
            let index = store.add(id.clone(), item);
            pictures.entry(id).or_insert(index);
        }
        text_bytes.extend_from_slice(&raw[at..=tag_end]);
        at = content_end;
    }
    text_bytes.extend_from_slice(&raw[at.min(raw.len())..]);
    drop(raw);
    let text = decode(&text_bytes, encoding);
    drop(text_bytes);

    let tail = &text.as_bytes()[text.len().saturating_sub(2048)..];
    if !String::from_utf8_lossy(tail).to_ascii_lowercase().contains("fictionbook>") {
        return Err(Error::Damaged("the FictionBook ends before its end".into()));
    }
    let doc = Doc::parse(&text);
    let root = doc.root().find("fictionbook").ok_or_else(|| Error::Damaged("the file is not a FictionBook".into()))?;

    let mut title = String::new();
    let mut authors: Vec<String> = Vec::new();
    let mut language = String::new();
    let mut cover = None;
    if let Some(info) = root.child("description").and_then(|description| description.child("title-info")) {
        title = info.child("book-title").map(|el| el.text()).unwrap_or_default();
        language = info.child("lang").map(|el| el.text()).unwrap_or_default();
        for author in info.children_named("author") {
            let part = |name: &str| author.child(name).map(|el| el.text()).filter(|text| !text.is_empty());
            let mut name = [part("first-name"), part("middle-name"), part("last-name")].into_iter().flatten().collect::<Vec<_>>().join(" ");
            if name.is_empty() {
                name = part("nickname").unwrap_or_default();
            }
            if !name.is_empty() && !authors.contains(&name) {
                authors.push(name);
            }
        }
        cover = info
            .child("coverpage")
            .and_then(|page| page.find("image"))
            .and_then(|image| image.attr_local("href"))
            .and_then(|href| pictures.get(href.trim_start_matches('#')))
            .copied();
    }

    let mut reader = Reader { pictures: &pictures, outline: Vec::new(), sections: Vec::new(), pending: Vec::new(), numbered: 0 };
    let mut bodies = root.children_named("body");
    let main = bodies.next().ok_or_else(|| Error::Damaged("the FictionBook has no text".into()))?;
    reader.body(main);
    for body in bodies {
        reader.notes(body);
    }
    let Reader { outline, sections, .. } = reader;
    Ok(Book { title, author: authors.join(", "), language, kind: Kind::Text, sections, outline, pictures: Arc::new(store), cover, right_to_left: false })
}

#[derive(Clone, Copy)]
struct Place {
    indent: u8,
    quote: bool,
    align: Align,
    italic: bool,
    bold: bool,
}

const PLAIN: Place = Place { indent: 0, quote: false, align: Align::Auto, italic: false, bold: false };

struct Reader<'a> {
    pictures: &'a HashMap<String, usize>,
    outline: Vec<OutlineEntry>,
    sections: Vec<Section>,
    /// The ids that wait for the block they name.
    pending: Vec<String>,
    numbered: usize,
}

impl Reader<'_> {
    fn push_section(&mut self, mut blocks: Vec<Block>) {
        if let Some(last) = blocks.last_mut() {
            last.anchors.append(&mut self.pending);
        }
        if !blocks.is_empty() {
            self.sections.push(Section { name: String::new(), blocks });
        }
    }

    fn body(&mut self, body: El<'_, '_>) {
        let mut loose = Vec::new();
        for child in body.children() {
            match child.name() {
                "title" => self.title(child, 1, &mut loose),
                "section" => {
                    self.push_section(std::mem::take(&mut loose));
                    let mut blocks = Vec::new();
                    self.section(child, 0, &mut blocks);
                    self.push_section(blocks);
                }
                _ => self.block(child, PLAIN, 0, &mut loose),
            }
        }
        self.push_section(loose);
    }

    /// A body after the first: the notes, all in one section.
    fn notes(&mut self, body: El<'_, '_>) {
        let mut blocks = Vec::new();
        let named = body.child("title").map(title_text).filter(|title| !title.is_empty());
        let title = named.unwrap_or_else(|| if body.attr("name") == Some("comments") { "Comments".into() } else { "Notes".into() });
        blocks.push(Block::heading(1, title.clone()));
        self.outline.push(OutlineEntry { title, depth: 0, section: self.sections.len(), anchor: String::new() });
        self.note_sections(body, &mut blocks);
        self.push_section(blocks);
    }

    fn note_sections(&mut self, parent: El<'_, '_>, blocks: &mut Vec<Block>) {
        for child in parent.children() {
            match child.name() {
                "title" if parent.name() == "body" => {}
                "title" => {
                    for line in child.children_named("p") {
                        self.paragraph(line, Place { bold: true, ..PLAIN }, BlockKind::Paragraph, blocks);
                    }
                }
                "section" => {
                    if let Some(id) = child.attr("id") {
                        self.pending.push(id.to_string());
                    }
                    self.note_sections(child, blocks);
                }
                _ => self.block(child, PLAIN, 1, blocks),
            }
        }
    }

    /// The lines of a title, as headings.
    fn title(&mut self, title: El<'_, '_>, level: u8, blocks: &mut Vec<Block>) {
        for line in title.children_named("p") {
            self.paragraph(line, PLAIN, BlockKind::Heading(level), blocks);
        }
    }

    fn section(&mut self, section: El<'_, '_>, depth: usize, blocks: &mut Vec<Block>) {
        let level = (depth + 1).min(6) as u8;
        let id = section.attr("id").filter(|id| !id.is_empty());
        if let Some(id) = id {
            self.pending.push(id.to_string());
        }
        if let Some(title) = section.child("title") {
            let text = title_text(title);
            if !text.is_empty() {
                // A section of the top starts its part of the book; one within is found by a name.
                let anchor = if depth == 0 && blocks.is_empty() {
                    String::new()
                } else if let Some(id) = id {
                    id.to_string()
                } else {
                    self.numbered += 1;
                    let made = format!("section-{}", self.numbered);
                    self.pending.push(made.clone());
                    made
                };
                self.outline.push(OutlineEntry { title: text, depth: depth.min(250) as u8, section: self.sections.len(), anchor });
            }
            self.title(title, level, blocks);
        }
        for child in section.children() {
            match child.name() {
                "title" => {}
                "section" => self.section(child, depth + 1, blocks),
                _ => self.block(child, PLAIN, depth, blocks),
            }
        }
    }

    /// One element of those that stand below one another. `depth` is that of the section.
    fn block(&mut self, el: El<'_, '_>, place: Place, depth: usize, blocks: &mut Vec<Block>) {
        if let Some(id) = el.attr("id").filter(|id| !id.is_empty())
            && el.name() != "section"
        {
            self.pending.push(id.to_string());
        }
        let within = |place: Place| Place { indent: place.indent.saturating_add(1).min(12), ..place };
        match el.name() {
            "p" | "v" => self.paragraph(el, place, BlockKind::Paragraph, blocks),
            "subtitle" => self.paragraph(el, Place { align: Align::Center, ..place }, BlockKind::Heading((depth + 2).min(6) as u8), blocks),
            "text-author" => self.paragraph(el, Place { align: Align::End, italic: true, ..place }, BlockKind::Paragraph, blocks),
            "date" => self.paragraph(el, Place { align: Align::End, ..place }, BlockKind::Paragraph, blocks),
            "image" => {
                if let Some(picture) = self.picture(el) {
                    let anchors = std::mem::take(&mut self.pending);
                    blocks.push(Block { kind: BlockKind::Picture(picture), anchors, ..Block::default() });
                }
            }
            "epigraph" | "cite" => self.blocks(el, Place { quote: true, ..within(place) }, depth, blocks),
            "poem" => self.blocks(el, Place { align: Align::Start, ..within(place) }, depth, blocks),
            "stanza" | "annotation" => self.blocks(el, place, depth, blocks),
            "title" => {
                for line in el.children_named("p") {
                    self.paragraph(line, Place { bold: true, ..place }, BlockKind::Paragraph, blocks);
                }
            }
            "table" => {
                for row in el.find_all("tr") {
                    let mut line = Line::default();
                    for (index, cell) in row.children().filter(|cell| matches!(cell.name(), "td" | "th")).enumerate() {
                        if index > 0 {
                            line.push(" │ ", &Span::default());
                        }
                        let style = Span { bold: cell.name() == "th", ..Span::default() };
                        self.inline(cell, &style, &mut line);
                    }
                    self.finish_line(line, place, BlockKind::Paragraph, blocks);
                }
            }
            "section" => self.section(el, depth + 1, blocks),
            _ => {}
        }
    }

    fn blocks(&mut self, parent: El<'_, '_>, place: Place, depth: usize, blocks: &mut Vec<Block>) {
        for child in parent.children() {
            self.block(child, place, depth, blocks);
        }
    }

    fn picture(&self, image: El<'_, '_>) -> Option<usize> {
        self.pictures.get(image.attr_local("href")?.trim().trim_start_matches('#')).copied()
    }

    fn paragraph(&mut self, el: El<'_, '_>, place: Place, kind: BlockKind, blocks: &mut Vec<Block>) {
        let style = Span { italic: place.italic, bold: place.bold, ..Span::default() };
        let mut line = Line::default();
        self.inline(el, &style, &mut line);
        self.finish_line(line, place, kind, blocks);
    }

    fn finish_line(&mut self, line: Line, place: Place, kind: BlockKind, blocks: &mut Vec<Block>) {
        if !line.ink {
            return;
        }
        let mut block = Block { kind, align: place.align, indent: place.indent, quote: place.quote, ..Block::default() };
        match line.lone_picture() {
            Some(picture) => block.kind = BlockKind::Picture(picture),
            None => block.spans = line.finish(false),
        }
        block.anchors = std::mem::take(&mut self.pending);
        blocks.push(block);
    }

    fn inline(&mut self, el: El<'_, '_>, style: &Span, line: &mut Line) {
        for part in el.parts() {
            let child = match part {
                Part::Text(text) => {
                    line.push(&text, style);
                    continue;
                }
                Part::El(child) => child,
            };
            if let Some(id) = child.attr("id").filter(|id| !id.is_empty()) {
                self.pending.push(id.to_string());
            }
            let mut inner = style.clone();
            match child.name() {
                "emphasis" => inner.italic = true,
                "strong" => inner.bold = true,
                "strikethrough" => inner.strike = true,
                "sub" => inner.script = Script::Subscript,
                "sup" => inner.script = Script::Superscript,
                "code" => inner.code = true,
                "a" => {
                    let href = child.attr_local("href").unwrap_or("").trim();
                    inner.link = match href.strip_prefix('#') {
                        Some(anchor) => Some(Target::Place { section: ANYWHERE, anchor: anchor.to_string() }),
                        None => outside_link(href),
                    };
                    if child.attr("type") == Some("note") {
                        inner.script = Script::Superscript;
                    }
                }
                "image" => {
                    if let Some(picture) = self.picture(child) {
                        line.picture(picture, child.attr("alt").unwrap_or(""), style);
                    }
                    continue;
                }
                _ => {}
            }
            self.inline(child, &inner, line);
        }
    }
}

/// The lines of a title as one.
fn title_text(title: El<'_, '_>) -> String {
    let lines: Vec<String> = title.children_named("p").map(|line| line.text()).filter(|line| !line.is_empty()).collect();
    if lines.is_empty() { title.text() } else { lines.join(" ") }
}
