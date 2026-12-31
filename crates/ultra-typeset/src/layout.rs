//! From a book to pages: every block becomes rows (lines, pictures, rules) and the rows are
//! dealt onto pages.

use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};

use rayon::prelude::*;

use crate::chars;
use crate::fonts::{Choice, Region, fonts};
use crate::model::{Align, Block, BlockKind, Book, Script};
use crate::page::{Fill, Line, Page, PlacedPicture, Tone};
use crate::para::{self, Flow, Piece, Spec};
use crate::pictures::Pictures;
use crate::{Place, Settings};

/// The settings as they are used: a page that cannot be is made one that can.
#[derive(Clone, Debug)]
pub(crate) struct Geometry {
    pub page_width: f32,
    pub page_height: f32,
    /// The top left corner of the text.
    pub left: f32,
    pub top: f32,
    pub text_width: f32,
    pub text_height: f32,
    pub size: f32,
    /// From one base line of the body to the next.
    pub leading: f32,
    pub choice: Choice,
    pub justify: bool,
    pub paragraph_gap: Option<f32>,
    pub indent: Option<f32>,
    pub letter_spacing: f32,
    pub hyphenate: bool,
}

impl Geometry {
    pub(crate) fn new(settings: &Settings) -> Self {
        let sane = |value: f32, default: f32, low: f32, high: f32| if value.is_finite() { value.clamp(low, high) } else { default };
        let page_width = sane(settings.page_width, 420.0, 16.0, 20_000.0);
        let page_height = sane(settings.page_height, 595.0, 16.0, 20_000.0);
        let size = sane(settings.font_size, 11.5, 2.0, 400.0);
        let margin = sane(settings.margin, 42.0, 0.0, 10_000.0);
        // Room for something is always left.
        let left = margin.min((page_width - 12.0) / 2.0).max(0.0);
        let top = margin.min((page_height - 12.0) / 2.0).max(0.0);
        Self {
            page_width,
            page_height,
            left,
            top,
            text_width: page_width - 2.0 * left,
            text_height: page_height - 2.0 * top,
            size,
            leading: size * sane(settings.line_height, 1.55, 0.8, 5.0),
            choice: fonts().choice(settings.family, &settings.font),
            justify: settings.justify,
            paragraph_gap: settings.paragraph_gap.map(|gap| sane(gap, 0.0, 0.0, 5.0)),
            indent: settings.indent.map(|indent| sane(indent, 0.0, 0.0, 10.0)),
            letter_spacing: sane(settings.letter_spacing, 0.0, 0.0, 1.0),
            hyphenate: settings.hyphenate,
        }
    }
}

pub(crate) enum Item {
    Line(Box<Line>),
    Picture { picture: usize, x: f32, width: f32, end: u32 },
    Rule { x: f32, width: f32 },
    /// What follows starts a page.
    Break,
    /// A block without anything to show: it still has a place.
    Nothing,
}

pub(crate) struct Row {
    pub item: Item,
    pub height: f32,
    /// The room above and below; between two rows the larger of the two is kept, and at the
    /// top of a page none.
    pub before: f32,
    pub after: f32,
    /// Room above that is kept at the top of a page: a chapter's heading starts lower.
    pub sink: f32,
    /// The next row stays on the page of this one.
    pub keep: bool,
    pub section: u32,
    pub block: u32,
    pub start: u32,
    /// The bar of a quotation: its left edge and its width.
    pub bar: Option<(f32, f32)>,
    /// The ground of a block of code: from where to where.
    pub shade: Option<(f32, f32)>,
    /// How far below the top of the row its line starts.
    pub inset: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Group {
    Paragraph,
    Heading,
    Item,
    Quote,
    Code,
    Picture,
    Rule,
    Break,
}

fn group(block: &Block) -> Group {
    match block.kind {
        BlockKind::Heading(_) => Group::Heading,
        BlockKind::Picture(_) => Group::Picture,
        BlockKind::Preformatted => Group::Code,
        BlockKind::Rule => Group::Rule,
        BlockKind::PageBreak => Group::Break,
        BlockKind::Paragraph if !block.marker.is_empty() => Group::Item,
        BlockKind::Paragraph if block.quote => Group::Quote,
        BlockKind::Paragraph => Group::Paragraph,
    }
}

pub(crate) struct Laid {
    pub pages: Vec<Page>,
    /// For every block of every section, its page and how far down the page it starts.
    pub blocks: Vec<Vec<(u32, f32)>>,
    /// The page every section starts on.
    pub sections: Vec<u32>,
}

struct Setter<'a> {
    book: &'a Book,
    geometry: &'a Geometry,
    pictures: &'a Pictures,
    /// For every section, whether it is a Chinese, Japanese or Korean one.
    east: Vec<bool>,
    region: Region,
    language: Option<rustybuzz::Language>,
    language_key: u64,
    hyphens: Option<std::sync::Arc<crate::hyphens::Patterns>>,
}

/// Points for a pixel of a picture: a picture of 96 pixels is an inch wide.
const POINTS_A_PIXEL: f32 = 0.75;

pub(crate) fn lay_out(book: &Book, geometry: &Geometry, pictures: &Pictures) -> Laid {
    // Whether the book is an East Asian one, and every section of it, from what they are
    // made of: a book in two languages sets every chapter in the manner of its own.
    let mut counts = Vec::with_capacity(book.sections.len());
    for section in &book.sections {
        let (mut wide, mut narrow) = (0usize, 0usize);
        'count: for block in &section.blocks {
            for span in &block.spans {
                for c in span.text.chars() {
                    if chars::is_cjk_letter(c) {
                        wide += 1;
                    } else if c.is_alphabetic() {
                        narrow += 1;
                    }
                    if wide + narrow > 20_000 {
                        break 'count;
                    }
                }
            }
        }
        counts.push((wide, narrow));
    }
    let (wide, narrow) = counts.iter().fold((0, 0), |sum, count| (sum.0 + count.0, sum.1 + count.1));
    // A Chinese character says as much as a few Latin letters.
    let east = wide > narrow / 2 && wide > 0;
    let east_sections: Vec<bool> =
        counts.iter().map(|(wide, narrow)| if wide + narrow >= 40 { *wide > narrow / 2 } else { east }).collect();
    let region = if book.language.is_empty() && east {
        // Kana among the characters: Japanese.
        let kana = book
            .sections
            .iter()
            .flat_map(|section| &section.blocks)
            .flat_map(|block| &block.spans)
            .flat_map(|span| span.text.chars())
            .take(20_000)
            .filter(|c| matches!(*c as u32, 0x3041..=0x3096 | 0x30A1..=0x30FA))
            .count();
        if kana > 200 { Region::Japanese } else { Region::Simplified }
    } else {
        Region::of_language(&book.language)
    };
    let language = (!book.language.is_empty()).then(|| book.language.parse::<rustybuzz::Language>().ok()).flatten();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    book.language.hash(&mut hasher);
    let setter = Setter { book, geometry, pictures, east: east_sections, region, language, language_key: hasher.finish(), hyphens: geometry.hyphenate.then(|| crate::hyphens::patterns(&book.language)).flatten() };

    // The sizes of the pictures the text shows, read side by side.
    let mut shown = BTreeSet::new();
    for block in book.sections.iter().flat_map(|section| &section.blocks) {
        if let BlockKind::Picture(picture) = block.kind {
            shown.insert(picture);
        }
        shown.extend(block.spans.iter().filter_map(|span| span.picture));
    }
    shown.extend(book.cover);
    shown.into_iter().collect::<Vec<_>>().par_iter().for_each(|picture| {
        pictures.size(*picture);
    });

    let mut jobs = Vec::new();
    for (section_index, section) in book.sections.iter().enumerate() {
        for block_index in 0..section.blocks.len() {
            jobs.push((section_index, block_index));
        }
        let _ = section;
    }
    let rows: Vec<Vec<Row>> = jobs.par_iter().map(|(section, block)| setter.rows(*section, *block)).collect();

    let mut dealer = Dealer::new(geometry);
    let mut blocks: Vec<Vec<(u32, f32)>> = book.sections.iter().map(|section| Vec::with_capacity(section.blocks.len())).collect();
    let mut sections = vec![0u32; book.sections.len()];
    if let Some(cover) = setter.cover() {
        dealer.pages.push(cover);
    }
    let mut rows = rows.into_iter();
    for section in &book.sections {
        dealer.finish_page(false);
        for _ in 0..section.blocks.len() {
            for row in rows.next().unwrap_or_default() {
                dealer.push(row);
            }
        }
    }
    dealer.finish_page(false);
    let mut pages = dealer.pages;
    let starts = dealer.starts;
    // A cover that the text itself starts with looks as one that only the book names.
    if let Some(Page { lines, pictures: shown, fills, .. }) = pages.first_mut()
        && let [picture] = shown.as_mut_slice()
        && lines.is_empty()
        && fills.is_empty()
        && book.cover == Some(picture.picture)
        && let Some((width, height)) = pictures.size(picture.picture)
    {
        (picture.x, picture.y, picture.width, picture.height) = setter.whole_page(width, height);
    }
    if pages.is_empty() {
        pages.push(Page { first: Place { section: 0, block: 0, offset: 0 }, lines: Vec::new(), pictures: Vec::new(), fills: Vec::new() });
    }
    // Where every block starts. A block without a row of its own, and a section without a
    // block, starts where the next one does.
    let last = pages.len() as u32 - 1;
    let mut next = (last, 0.0f32);
    for section in (0..book.sections.len()).rev() {
        let count = book.sections[section].blocks.len();
        let mut places = vec![(0u32, 0.0f32); count];
        for block in (0..count).rev() {
            if let Some(found) = starts.get(&(section as u32, block as u32)) {
                next = *found;
            }
            places[block] = next;
        }
        blocks[section] = places;
        sections[section] = next.0;
        // An earlier section without blocks leads to the top of this one's first page.
        next = (next.0, 0.0);
    }
    Laid { pages, blocks, sections }
}

impl Setter<'_> {
    /// The page of the cover, where the book names one that its text does not start with.
    fn cover(&self) -> Option<Page> {
        let cover = self.book.cover?;
        let (width, height) = self.pictures.size(cover)?;
        let first = self.book.sections.iter().flat_map(|section| &section.blocks).next();
        if let Some(first) = first {
            let shows = first.kind == BlockKind::Picture(cover) || first.spans.iter().any(|span| span.picture == Some(cover));
            if shows {
                return None;
            }
        }
        let (x, y, w, h) = self.whole_page(width, height);
        Some(Page {
            first: Place { section: 0, block: 0, offset: 0 },
            lines: Vec::new(),
            pictures: vec![PlacedPicture { picture: cover, x, y, width: w, height: h, section: u32::MAX, block: 0, end: 0 }],
            fills: Vec::new(),
        })
    }

    /// Where a picture of this size stands on a page of its own, without margins: its left, its
    /// top, its width and its height.
    fn whole_page(&self, width: u32, height: u32) -> (f32, f32, f32, f32) {
        let g = self.geometry;
        let (width, height) = (width as f32, height as f32);
        // The whole picture, as large as the page lets it be; a picture of nearly the
        // proportions of the page fills it and loses a sliver at two edges.
        let fit = (g.page_width / width).min(g.page_height / height);
        let fill = (g.page_width / width).max(g.page_height / height);
        let scale = if fill / fit < 1.12 { fill } else { fit };
        let (w, h) = (width * scale, height * scale);
        ((g.page_width - w) / 2.0, (g.page_height - h) / 2.0, w, h)
    }

    /// Where the base line is in a line of this height, for type of this size.
    fn baseline(&self, mono: bool, size: f32, line_height: f32) -> f32 {
        let stack = fonts().stack(self.geometry.choice, mono, false, false);
        let (ascent, descent) = stack.primary(false).map_or((0.9, 0.25), |face| (face.ascent, face.descent));
        (line_height - (ascent + descent) * size) / 2.0 + ascent * size
    }

    /// The pieces a block's spans make, in type of `size`.
    fn pieces(&self, block: &Block, size: f32, bold: bool, mono: bool, line_height: f32) -> Vec<Piece> {
        let choice = self.geometry.choice;
        let mut pieces = Vec::with_capacity(block.spans.len());
        let mut at = 0;
        for (index, span) in block.spans.iter().enumerate() {
            let range = at..at + span.text.len();
            at = range.end;
            let code = mono || span.code;
            let bold = bold || span.bold;
            let stack = fonts().stack(choice, code, bold, span.italic);
            let mut piece_size = if span.code && !mono { size * 0.88 } else { size };
            let mut rise = 0.0;
            match span.script {
                Script::Normal => {}
                Script::Superscript => {
                    rise = size * 0.34;
                    piece_size *= 0.7;
                }
                Script::Subscript => {
                    rise = -size * 0.12;
                    piece_size *= 0.7;
                }
            }
            let face = stack.primary(false);
            let (below, thickness) = face.map_or((0.1, 0.055), |face| face.underline);
            let thickness = (thickness * piece_size).max(0.45);
            let underline = span.underline.then_some((below * piece_size, thickness));
            let strike = span.strike.then(|| (-face.map_or(0.26, |face| face.strike) * piece_size - thickness / 2.0, thickness));
            let picture = span.picture.and_then(|picture| self.inline_picture(picture, size, line_height));
            if picture.is_none() && range.is_empty() {
                continue;
            }
            pieces.push(Piece {
                range,
                stack,
                size: piece_size,
                rise,
                underline,
                strike,
                link: span.link.is_some().then_some(index as u32),
                picture,
            });
        }
        pieces
    }

    /// A picture in a line: as high as the line lets it be.
    fn inline_picture(&self, picture: usize, size: f32, line_height: f32) -> Option<(usize, f32, f32, f32)> {
        let (width, height) = self.pictures.size(picture)?;
        let (width, height) = (width as f32 * POINTS_A_PIXEL, height as f32 * POINTS_A_PIXEL);
        let most = (line_height * 0.92).max(size);
        let scale = (most / height).min(self.geometry.text_width * 0.9 / width).min(1.0);
        let (width, height) = (width * scale, height * scale);
        // A picture as high as the letters stands on the base line; a higher one goes a
        // little below it, as the letters do.
        let below = if height > size * 0.9 { (height - size * 0.75).min(size * 0.22) } else { 0.0 };
        Some((picture, width, height, height - below))
    }

    /// The pictures a paragraph is, where it is nothing else and they are too large for a
    /// line, with where each stands in its text. A comic or a scroll may be one paragraph
    /// of many: those stand below one another. A row of small ones stays a line.
    fn only_pictures(&self, block: &Block) -> Vec<(usize, u32)> {
        let mut found = Vec::new();
        let mut at = 0u32;
        for span in &block.spans {
            match span.picture {
                Some(picture) => found.push((picture, at)),
                None if span.text.trim().is_empty() => {}
                None => return Vec::new(),
            }
            at += span.text.len() as u32;
        }
        let limit = self.geometry.leading * if found.len() > 1 { 3.0 } else { 1.0 };
        let is_large = |picture: usize| self.pictures.size(picture).is_some_and(|(_, height)| height as f32 * POINTS_A_PIXEL > limit);
        if !found.iter().any(|(picture, _)| is_large(*picture)) {
            return Vec::new();
        }
        found
    }

    fn rows(&self, section_index: usize, block_index: usize) -> Vec<Row> {
        let g = self.geometry;
        let section = &self.book.sections[section_index];
        let block = &section.blocks[block_index];
        let before = block_index.checked_sub(1).map(|index| group(&section.blocks[index]));
        let after = section.blocks.get(block_index + 1).map(group);
        let own = group(block);
        let east = self.east.get(section_index).copied().unwrap_or(false);
        let em = g.size;
        let leading = g.leading;
        let row = |item: Item, height: f32| Row {
            item,
            height,
            before: 0.0,
            after: 0.0,
            sink: 0.0,
            keep: false,
            section: section_index as u32,
            block: block_index as u32,
            start: 0,
            bar: None,
            shade: None,
            inset: 0.0,
        };
        let step = em * 1.5;
        let paragraph_gap = g.paragraph_gap.map_or(if east { leading * 0.25 } else { 0.0 }, |gap| leading * gap);
        // The room between this block and its neighbours of another kind.
        let apart = |group: Group| match group {
            Group::Paragraph | Group::Heading | Group::Break => 0.0,
            Group::Item | Group::Quote => leading * 0.5,
            Group::Code => leading * 0.7,
            Group::Picture => leading * 0.75,
            Group::Rule => leading,
        };

        match block.kind {
            BlockKind::PageBreak => return vec![row(Item::Break, 0.0)],
            BlockKind::Rule => {
                let width = (g.text_width * 0.3).max(em * 2.0).min(g.text_width);
                let mut rule = row(Item::Rule { x: g.left + (g.text_width - width) / 2.0, width }, 0.6);
                rule.before = apart(Group::Rule);
                rule.after = apart(Group::Rule);
                return vec![rule];
            }
            _ => {}
        }

        // A picture on lines of its own.
        let pictures = match block.kind {
            BlockKind::Picture(picture) => vec![(picture, 0)],
            BlockKind::Paragraph => self.only_pictures(block),
            _ => Vec::new(),
        };
        // The words for the pictures are kept with the first.
        let mut text: usize = block.spans.iter().map(|span| span.text.len()).sum();
        let mut placed: Vec<Row> = Vec::with_capacity(pictures.len());
        for (picture, start) in pictures {
            let Some((width, height)) = self.pictures.size(picture) else { continue };
            let (width, height) = (width as f32 * POINTS_A_PIXEL, height as f32 * POINTS_A_PIXEL);
            let scale = (g.text_width / width).min(g.text_height / height).min(1.0);
            let (width, height) = (width * scale, height * scale);
            let end = std::mem::take(&mut text) as u32;
            let mut picture = row(Item::Picture { picture, x: g.left + (g.text_width - width) / 2.0, width, end }, height);
            picture.start = start;
            placed.push(picture);
        }
        if let Some(first) = placed.first_mut() {
            first.before = apart(Group::Picture);
        }
        if let Some(last) = placed.last_mut() {
            last.after = apart(Group::Picture);
        }
        if !placed.is_empty() {
            return placed;
        }
        if matches!(block.kind, BlockKind::Picture(_)) && block.spans.iter().all(|span| span.text.trim().is_empty()) {
            // A picture that cannot be read, and no words in its place.
            return vec![row(Item::Nothing, 0.0)];
        }

        let text = block.plain_text();
        let heading = match block.kind {
            BlockKind::Heading(level) => Some(level.clamp(1, 6)),
            _ => None,
        };
        let code = block.kind == BlockKind::Preformatted;
        let size = match heading {
            Some(1) => em * 1.7,
            Some(2) => em * 1.4,
            Some(3) => em * 1.2,
            Some(_) => em,
            None if code => em * 0.84,
            None => em,
        };
        let line_height = match heading {
            Some(_) => size * 1.3,
            None if code => size * 1.45,
            None => leading,
        };
        let pieces = self.pieces(block, size, heading.is_some(), code, line_height);
        if pieces.is_empty() && !code {
            return vec![row(Item::Nothing, 0.0)];
        }

        // How far in the block stands.
        let listed = !block.marker.is_empty();
        let steps = (block.indent as f32).max(if listed || block.quote { 1.0 } else { 0.0 }).min(12.0);
        let mut left = g.left + steps * step;
        let mut width = g.text_width - steps * step - if block.quote { step } else { 0.0 };
        if width < em * 4.0 {
            // A page too narrow for the steps: they are given up.
            left = g.left;
            width = g.text_width;
        }
        let pad = if code { em * 0.7 } else { 0.0 };
        if code && width > pad * 4.0 {
            left += pad;
            width -= 2.0 * pad;
        }

        let mut wide = 0usize;
        let mut narrow = 0usize;
        for c in text.chars() {
            if chars::is_cjk_letter(c) {
                wide += 1;
            } else if c.is_alphabetic() {
                narrow += 1;
            }
        }
        let square = wide > 0 && (east || wide >= narrow);

        let unread = matches!(block.kind, BlockKind::Picture(_));
        // The cells of a table, as the readers of the formats put them on a line.
        let cells = text.contains(" │ ");
        let plain = heading.is_none() && !code && !listed && !unread && !cells;
        let flow = match block.align {
            // The words in the place of a picture that cannot be read.
            Align::Auto if unread => Flow::Center,
            Align::Auto if plain && g.justify => Flow::Justified,
            Align::Auto if listed && g.justify && !code => Flow::Justified,
            Align::Auto | Align::Start => Flow::Start,
            Align::Center => Flow::Center,
            Align::End => Flow::End,
        };
        let mut indent = 0.0;
        if plain && block.align == Align::Auto {
            if let Some(chosen) = g.indent {
                indent = size * chosen;
            } else if east {
                indent = size * 2.0;
            } else {
                let opens = match before {
                    None | Some(Group::Heading | Group::Rule | Group::Picture | Group::Break) => true,
                    Some(Group::Quote) => false,
                    Some(_) => block.quote,
                };
                if !opens {
                    indent = size * 1.3;
                }
            }
        }
        indent = indent.min(width * 0.25);

        // What stands before a list item hangs to the left of its text.
        let mut marker = Vec::new();
        if listed {
            let stack = fonts().stack(g.choice, false, false, false);
            let piece = Piece { range: 0..block.marker.len(), stack, size, rise: 0.0, underline: None, strike: None, link: None, picture: None };
            let spec = Spec {
                left: 0.0,
                width: 1.0e6,
                indent: 0.0,
                flow: Flow::Start,
                line_height,
                baseline: 0.0,
                size,
                region: self.region,
                square,
                keep_spaces: true,
                letter_spacing: 0.0,
                language: self.language.as_ref(),
                language_key: self.language_key,
                hyphens: None,
            };
            if let Some(mut line) = para::layout(&block.marker, &[piece], &spec).into_iter().next() {
                let wide = line.clusters.iter().map(|cluster| cluster.x1).fold(0.0f32, f32::max);
                let gap = size * 0.4;
                let x = (left - gap - wide).max(g.left);
                indent = indent.max(x + wide + gap - left);
                for run in &mut line.runs {
                    for glyph in &mut run.glyphs {
                        glyph.x += x;
                    }
                }
                marker = line.runs;
            }
        }

        let spec = Spec {
            left,
            width,
            indent,
            flow,
            line_height,
            baseline: self.baseline(code, size, line_height),
            size,
            region: self.region,
            square,
            keep_spaces: code,
            letter_spacing: if code { 0.0 } else { g.letter_spacing * size },
            language: self.language.as_ref(),
            language_key: self.language_key,
            // Code is as it is, and a heading looks better with its words whole.
            hyphens: if code || heading.is_some() { None } else { self.hyphens.as_deref() },
        };
        let mut lines = para::layout(&text, &pieces, &spec);
        if let Some(first) = lines.first_mut() {
            first.runs.extend(marker);
        }

        let count = lines.len();
        let mut rows: Vec<Row> = lines
            .into_iter()
            .enumerate()
            .map(|(index, mut line)| {
                line.section = section_index as u32;
                line.block = block_index as u32;
                let mut made = row(Item::Nothing, line.height);
                made.start = line.start;
                // No line of a paragraph alone at the foot or at the head of a page, where
                // that costs a line at most; a heading stays with what it heads.
                made.keep = heading.is_some() || (count >= 2 && index == 0) || (count >= 4 && index + 2 == count);
                if block.quote {
                    made.bar = Some((g.left + em * 0.3, (em * 0.13).max(1.0)));
                }
                if code {
                    // The ground reaches a little above the first line and below the last.
                    if index == 0 {
                        made.inset = em * 0.5;
                        made.height += em * 0.5;
                    }
                    if index + 1 == count {
                        made.height += em * 0.5;
                    }
                    made.shade = Some((left - pad, left + width + pad));
                }
                made.item = Item::Line(Box::new(line));
                made
            })
            .collect();

        // The room above and below.
        let (mut above, mut below) = match own {
            Group::Heading => match heading {
                Some(1) => (leading * 1.5, leading * 0.75),
                Some(2) => (leading * 1.25, leading * 0.5),
                _ => (leading, leading * 0.5),
            },
            Group::Code => (apart(Group::Code), apart(Group::Code)),
            _ => (paragraph_gap, paragraph_gap),
        };
        if let Some(before) = before
            && before != own
        {
            above = above.max(apart(own)).max(apart(before));
        }
        if let Some(after) = after
            && after != own
        {
            below = below.max(apart(own)).max(apart(after));
        }
        if heading.is_some() {
            // What follows a heading is back on the lines of the body.
            let lines = line_height * count as f32;
            let whole = ((lines + below) / (leading * 0.5)).ceil() * leading * 0.5;
            below = whole - lines;
        }
        if let Some(first) = rows.first_mut() {
            first.before = above;
            if heading.is_some_and(|level| level <= 2) && block_index == 0 {
                first.sink = leading * if heading == Some(1) { 2.0 } else { 1.0 };
            }
        }
        if let Some(last) = rows.last_mut() {
            last.after = below;
        }
        rows
    }
}

/// Deals rows onto pages.
struct Dealer<'a> {
    geometry: &'a Geometry,
    pages: Vec<Page>,
    /// The rows of the page that is being filled, with their tops from the top of the text.
    rows: Vec<(Row, f32)>,
    bottom: f32,
    after: f32,
    starts: std::collections::HashMap<(u32, u32), (u32, f32)>,
}

impl<'a> Dealer<'a> {
    fn new(geometry: &'a Geometry) -> Self {
        Self { geometry, pages: Vec::new(), rows: Vec::new(), bottom: 0.0, after: 0.0, starts: Default::default() }
    }

    /// Nothing that shows is on the page yet.
    fn blank(&self) -> bool {
        self.rows.iter().all(|(row, _)| matches!(row.item, Item::Nothing))
    }

    fn gap(&self, row: &Row) -> f32 {
        if self.blank() { row.sink } else { self.after.max(row.before) }
    }

    fn place(&mut self, row: Row) {
        let top = self.bottom + self.gap(&row);
        self.bottom = top + row.height;
        self.after = row.after;
        self.rows.push((row, top));
    }

    fn push(&mut self, row: Row) {
        if matches!(row.item, Item::Break) {
            self.finish_page(false);
            return;
        }
        loop {
            let fits = self.bottom + self.gap(&row) + row.height <= self.geometry.text_height + 0.01;
            if fits || self.rows.is_empty() {
                // A sink is given up where it would push a row off the page.
                if self.rows.is_empty() && row.sink + row.height > self.geometry.text_height {
                    let mut row = row;
                    row.sink = 0.0;
                    self.place(row);
                } else {
                    self.place(row);
                }
                return;
            }
            // The page ends after the last row that lets go of the next one.
            let mut keep = self.rows.len();
            while keep > 0 && self.rows[keep - 1].0.keep {
                keep -= 1;
            }
            if keep == 0 {
                keep = self.rows.len();
            }
            let carried: Vec<Row> = self.rows.drain(keep..).map(|(row, _)| row).collect();
            self.bottom = self.rows.last().map_or(0.0, |(row, top)| top + row.height);
            self.finish_page(true);
            for row in carried {
                self.place(row);
            }
        }
    }

    fn finish_page(&mut self, full: bool) {
        if self.rows.is_empty() {
            return;
        }
        let g = self.geometry;
        let mut rows = std::mem::take(&mut self.rows);
        // A page that is full ends at the foot of the text: what is left of the last line
        // goes between the blocks, where there is room between them already.
        let left = g.text_height - self.bottom;
        if full && left > 0.05 && left <= g.leading * 1.1 {
            let between: Vec<usize> = (1..rows.len())
                .filter(|index| {
                    let (above, top) = (&rows[index - 1].0, rows[index - 1].1);
                    rows[*index].0.block != above.block && rows[*index].1 - (top + above.height) > 0.01
                })
                .collect();
            if !between.is_empty() && left / between.len() as f32 <= g.leading * 0.4 {
                let each = left / between.len() as f32;
                let mut moved = 0.0;
                let mut next = 0;
                for (index, (_, top)) in rows.iter_mut().enumerate() {
                    if next < between.len() && between[next] == index {
                        moved += each;
                        next += 1;
                    }
                    *top += moved;
                }
            }
        }
        // A picture with a page to itself stands in the middle of it.
        let mut shown = rows.iter_mut().filter(|(row, _)| !matches!(row.item, Item::Nothing));
        if let (Some((Row { item: Item::Picture { .. }, height, .. }, top)), None) = (shown.next(), shown.next()) {
            *top = ((g.text_height - *height) / 2.0).max(0.0);
        }
        self.bottom = 0.0;
        self.after = 0.0;

        let number = self.pages.len() as u32;
        let first = &rows[0].0;
        let mut page = Page {
            first: Place { section: first.section, block: first.block, offset: first.start },
            lines: Vec::with_capacity(rows.len()),
            pictures: Vec::new(),
            fills: Vec::new(),
        };
        let mut bar_above: Option<(f32, f32)> = None;
        for (row, top) in rows {
            let y = g.top + top;
            self.starts.entry((row.section, row.block)).or_insert((number, y));
            if let Some((x0, x1)) = row.shade {
                page.fills.push(Fill { x: x0, y, width: x1 - x0, height: row.height, tone: Tone::Shade });
            }
            match row.bar {
                Some((x, width)) => {
                    // One bar down a whole quotation, the room between its paragraphs included.
                    let from = match bar_above {
                        Some((bar, bottom)) if (bar - x).abs() < 0.01 => bottom,
                        _ => y,
                    };
                    page.fills.push(Fill { x, y: from, width, height: y + row.height - from, tone: Tone::Bar });
                    bar_above = Some((x, y + row.height));
                }
                None => bar_above = None,
            }
            match row.item {
                Item::Line(mut line) => {
                    line.top = y + row.inset;
                    line.baseline += y + row.inset;
                    page.lines.push(*line);
                }
                Item::Picture { picture, x, width, end } => page.pictures.push(PlacedPicture {
                    picture,
                    x,
                    y,
                    width,
                    height: row.height,
                    section: row.section,
                    block: row.block,
                    end,
                }),
                Item::Rule { x, width } => page.fills.push(Fill { x, y, width, height: row.height, tone: Tone::Rule }),
                Item::Break | Item::Nothing => {}
            }
        }
        self.pages.push(page);
    }
}

/// The pages of a book of pictures: the pictures its blocks name, in their order, or all of
/// them where the blocks name none.
pub(crate) fn comic(book: &Book) -> Vec<(usize, Place)> {
    let mut pages = Vec::new();
    for (section_index, section) in book.sections.iter().enumerate() {
        for (block_index, block) in section.blocks.iter().enumerate() {
            let place = Place { section: section_index as u32, block: block_index as u32, offset: 0 };
            if let BlockKind::Picture(picture) = block.kind {
                pages.push((picture, place));
            }
            for span in &block.spans {
                if let Some(picture) = span.picture {
                    pages.push((picture, place));
                }
            }
        }
    }
    if pages.is_empty() {
        pages = (0..book.pictures.len()).map(|picture| (picture, Place { section: 0, block: picture as u32, offset: 0 })).collect();
    }
    pages
}
