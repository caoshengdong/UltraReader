//! What is asked of the pages once they are laid out: their text, a phrase, the text
//! between two points, links, and places that survive a new layout.

use std::borrow::Cow;
use std::time::Instant;

use crate::chars;
use crate::layout::Laid;
use crate::model::{Book, Target};
use crate::page::{Line, Page};
use crate::{BookMatch, Content, Link, Match, OutlinePage, Place, Rect, Selection, Typeset};

/// A stretch of a page in reading order: a line, or a picture that stands for text.
struct Piece {
    section: u32,
    block: u32,
    start: u32,
    end: u32,
}

fn pieces(page: &Page) -> Vec<Piece> {
    let mut found: Vec<(f32, Piece)> = page
        .lines
        .iter()
        .map(|line| (line.top, Piece { section: line.section, block: line.block, start: line.start, end: line.end }))
        .collect();
    for picture in &page.pictures {
        if picture.end > 0 && picture.section != u32::MAX {
            found.push((picture.y, Piece { section: picture.section, block: picture.block, start: 0, end: picture.end }));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, piece)| piece).collect()
}

/// The part of a text between two bytes, wherever they fall.
fn slice(text: &str, start: u32, end: u32) -> &str {
    let mut start = (start as usize).min(text.len());
    let mut end = (end as usize).min(text.len()).max(start);
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    while !text.is_char_boundary(end) {
        end += 1;
    }
    &text[start..end]
}

/// What is shown of a match in a list: the words before it, its own and those after it.
fn around(text: &str, start: usize, end: usize) -> [String; 3] {
    let clean = |text: &str| -> String {
        text.chars().filter(|c| *c != '\u{00AD}').map(|c| if chars::is_space(c) { ' ' } else { c }).collect()
    };
    let head = &text[..start];
    let skip = head.char_indices().rev().nth(39).map_or(0, |(at, _)| at);
    let tail = &text[end..];
    let reach = tail.char_indices().nth(60).map_or(tail.len(), |(at, _)| at);
    [clean(&head[skip..]), clean(&text[start..end]), clean(&tail[..reach])]
}

/// Searches a book that is not laid out, whatever the case, for up to `most` matches and for as
/// long as `go_on` says so.
pub fn search_book(book: &Book, query: &str, most: usize, go_on: impl Fn() -> bool) -> Vec<BookMatch> {
    search_book_as(book, query, most, go_on, str::to_owned)
}

/// The same, where texts that `alike` makes the same are the same. It keeps the length of every character.
pub fn search_book_as(book: &Book, query: &str, most: usize, go_on: impl Fn() -> bool, alike: impl Fn(&str) -> String) -> Vec<BookMatch> {
    let (needle, _) = folded(&alike(query.trim()), 0);
    let mut matches = Vec::new();
    if needle.is_empty() {
        return matches;
    }
    for (section, blocks) in book.sections.iter().enumerate() {
        if !go_on() {
            break;
        }
        for (block, content) in blocks.blocks.iter().enumerate() {
            let text = content.plain_text();
            let (hay, from) = folded(&alike(&text), 0);
            let mut at = 0;
            while let Some(found) = hay[at..].find(&needle) {
                let first = at + found;
                at = first + needle.len();
                let start = from[first] as usize;
                let last = from[at - 1] as usize;
                let end = last + text[last..].chars().next().map_or(1, char::len_utf8);
                let [before, words, after] = around(&text, start, end);
                let place = Place { section: section as u32, block: block as u32, offset: start as u32 };
                matches.push(BookMatch { place, before, text: words, after });
                if matches.len() >= most {
                    return matches;
                }
            }
        }
    }
    matches
}

fn push_text(out: &mut String, text: &str) {
    out.extend(text.chars().filter(|c| *c != '\u{00AD}'));
}

/// A text as a search sees it: lower case, any white space a single space, soft hyphens
/// gone. For every byte of the result, the byte of the text it came from.
fn folded(text: &str, base: u32) -> (String, Vec<u32>) {
    let mut out = String::with_capacity(text.len());
    let mut from = Vec::with_capacity(text.len());
    let mut spaced = false;
    for (at, c) in text.char_indices() {
        if c == '\u{00AD}' || (chars::is_invisible(c) && !chars::is_space(c)) {
            continue;
        }
        let before = out.len();
        if chars::is_space(c) || c == '\u{3000}' {
            if !spaced {
                out.push(' ');
            }
            spaced = true;
        } else {
            spaced = false;
            out.extend(c.to_lowercase());
        }
        from.resize(from.len() + out.len() - before, base + at as u32);
    }
    (out, from)
}

impl Typeset {
    fn laid(&self) -> Option<&Laid> {
        match &self.content {
            Content::Text(laid) => Some(laid),
            Content::Pictures(_) => None,
        }
    }

    fn text_page(&self, page: usize) -> Option<&Page> {
        self.laid()?.pages.get(page)
    }

    fn block_text(&self, section: u32, block: u32) -> Cow<'_, str> {
        let Some(block) = self.book.sections.get(section as usize).and_then(|section| section.blocks.get(block as usize)) else {
            return Cow::Borrowed("");
        };
        match block.spans.as_slice() {
            [] => Cow::Borrowed(""),
            [span] => Cow::Borrowed(span.text.as_str()),
            _ => Cow::Owned(block.plain_text()),
        }
    }

    fn rect(&self, line: &Line, x0: f32, x1: f32) -> Rect {
        let g = &self.geometry;
        Rect { x: x0 / g.page_width, y: line.top / g.page_height, width: (x1 - x0) / g.page_width, height: line.height / g.page_height }
    }

    /// Where the bytes `from..to` of a line's block are in the line: one rectangle, or more
    /// where the text does not all run one way.
    fn line_rects(&self, line: &Line, from: u32, to: u32, out: &mut Vec<Rect>) {
        let mut spans: Vec<(f32, f32)> = line
            .clusters
            .iter()
            .filter(|cluster| cluster.start < to && cluster.end > from && cluster.x1 > cluster.x0)
            .map(|cluster| (cluster.x0, cluster.x1))
            .collect();
        if spans.is_empty() {
            return;
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut current = spans[0];
        for span in &spans[1..] {
            if span.0 <= current.1 + 0.3 {
                current.1 = current.1.max(span.1);
            } else {
                out.push(self.rect(line, current.0, current.1));
                current = *span;
            }
        }
        out.push(self.rect(line, current.0, current.1));
    }

    /// The part of a line between two places, as bytes of its block.
    fn within(line: &Line, from: Place, to: Place) -> Option<(u32, u32)> {
        let block = (line.section, line.block);
        if block < (from.section, from.block) || block > (to.section, to.block) {
            return None;
        }
        let start = if block == (from.section, from.block) { line.start.max(from.offset) } else { line.start };
        let end = if block == (to.section, to.block) { line.end.min(to.offset) } else { line.end };
        (start < end).then_some((start, end))
    }

    /// The plain text of a page in reading order (for copy-all and tests). Blocks are a
    /// line each; within a block the text is as it is in the book, the white space lines
    /// were broken at included, and without soft hyphens.
    pub fn page_text(&self, page: usize) -> String {
        let Some(page) = self.text_page(page) else { return String::new() };
        let mut out = String::new();
        let mut last: Option<(u32, u32)> = None;
        for piece in pieces(page) {
            let block = (piece.section, piece.block);
            if last.is_some() && last != Some(block) {
                out.push('\n');
            }
            last = Some(block);
            push_text(&mut out, slice(&self.block_text(piece.section, piece.block), piece.start, piece.end));
        }
        out
    }

    /// Case-insensitive. Searches page by page from `from_page` until `deadline`; returns
    /// the matches and the page to go on with (== page_count() when done). A match is on
    /// the page it starts on; at least one page is searched in every call.
    pub fn search(&self, query: &str, from_page: usize, deadline: Instant) -> (Vec<Match>, usize) {
        self.search_as(query, from_page, deadline, str::to_owned)
    }

    /// The same, where texts that `alike` makes the same are the same. It keeps the length of every character.
    pub fn search_as(&self, query: &str, from_page: usize, deadline: Instant, alike: impl Fn(&str) -> String) -> (Vec<Match>, usize) {
        let count = self.page_count();
        let (needle, _) = folded(&alike(query.trim()), 0);
        let Some(laid) = self.laid() else { return (Vec::new(), count) };
        if needle.is_empty() {
            return (Vec::new(), count);
        }
        let mut matches = Vec::new();
        let mut page_index = from_page;
        while page_index < laid.pages.len() {
            let page = &laid.pages[page_index];
            let pieces = pieces(page);
            let mut at = 0;
            while at < pieces.len() {
                // The pieces of one block on this page.
                let (section, block) = (pieces[at].section, pieces[at].block);
                let mut last = at;
                while last + 1 < pieces.len() && (pieces[last + 1].section, pieces[last + 1].block) == (section, block) {
                    last += 1;
                }
                let (start, end) = (pieces[at].start, pieces[last].end);
                at = last + 1;
                let text = self.block_text(section, block);
                // A match may start on this page and end on the next.
                let reach = (end as usize + query.len() * 4 + 16).min(text.len()) as u32;
                let window = slice(&text, start, reach);
                let window_start = (text.len() - slice(&text, start, text.len() as u32).len()) as u32;
                let (hay, from) = folded(&alike(window), window_start);
                let mut search_from = 0;
                while let Some(found) = hay[search_from..].find(&needle) {
                    let first = search_from + found;
                    let after = first + needle.len();
                    search_from = first + hay[first..].chars().next().map_or(1, char::len_utf8);
                    let match_start = from[first];
                    if match_start >= end {
                        break;
                    }
                    let last_char = from[after - 1] as usize;
                    let match_end = (last_char + text[last_char..].chars().next().map_or(1, char::len_utf8)) as u32;
                    let from_place = Place { section, block, offset: match_start };
                    let to_place = Place { section, block, offset: match_end };
                    let mut rects = Vec::new();
                    for line in &page.lines {
                        if let Some((a, b)) = Self::within(line, from_place, to_place) {
                            self.line_rects(line, a, b, &mut rects);
                        }
                    }
                    let [before, words, after_text] = around(&text, match_start as usize, match_end as usize);
                    matches.push(Match {
                        page: page_index,
                        before,
                        text: words,
                        after: after_text,
                        rects,
                        from: from_place,
                        to: to_place,
                    });
                }
            }
            page_index += 1;
            if Instant::now() >= deadline {
                break;
            }
        }
        (matches, if page_index >= laid.pages.len() { count } else { page_index })
    }

    /// The parts that `cut` divides the text of a page into, as ranges of a paragraph's bytes,
    /// in reading order. A part that goes on over a page break is told whole on the page it
    /// starts on, with the rectangles of that page.
    pub fn parts(&self, page: usize, cut: fn(&str) -> Vec<std::ops::Range<usize>>) -> Vec<Selection> {
        let Some(page) = self.text_page(page) else { return Vec::new() };
        let mut blocks: Vec<(u32, u32, u32, u32)> = Vec::new();
        for line in &page.lines {
            match blocks.iter_mut().find(|block| (block.0, block.1) == (line.section, line.block)) {
                Some(block) => (block.2, block.3) = (block.2.min(line.start), block.3.max(line.end)),
                None => blocks.push((line.section, line.block, line.start, line.end)),
            }
        }
        let mut found = Vec::new();
        for (section, block, start, end) in blocks {
            let text = self.block_text(section, block);
            for part in cut(&text).into_iter().filter(|part| part.start as u32 >= start && (part.start as u32) < end) {
                let from = Place { section, block, offset: part.start as u32 };
                let to = Place { section, block, offset: part.end as u32 };
                let mut rects = Vec::new();
                for line in &page.lines {
                    if let Some((a, b)) = Self::within(line, from, to) {
                        self.line_rects(line, a, b, &mut rects);
                    }
                }
                let mut told = String::new();
                push_text(&mut told, &text[part]);
                found.push(Selection { text: told, rects, from, to });
            }
        }
        found
    }

    /// The line a point is on, or with `near` the line nearest to it.
    fn line_at(&self, page: &Page, y: f32, near: bool) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (index, line) in page.lines.iter().enumerate() {
            if line.clusters.is_empty() {
                continue;
            }
            let away = if y < line.top {
                line.top - y
            } else if y >= line.top + line.height {
                y - (line.top + line.height)
            } else {
                return Some(index);
            };
            if best.is_none_or(|(_, least)| away < least) {
                best = Some((index, away));
            }
        }
        if near { best.map(|(index, _)| index) } else { None }
    }

    /// The left and right ends of what a line shows.
    fn extent(line: &Line) -> (f32, f32) {
        let mut ends = (f32::INFINITY, f32::NEG_INFINITY);
        for cluster in &line.clusters {
            ends = (ends.0.min(cluster.x0), ends.1.max(cluster.x1));
        }
        ends
    }

    /// The byte of the block a point of a line stands before: where a selection that is
    /// dragged to the point starts or ends.
    fn caret(line: &Line, x: f32) -> u32 {
        let (left, right) = Self::extent(line);
        if x <= left {
            return line.start;
        }
        if x >= right {
            // The white space the line ends at is not part of what was pointed at.
            return line.clusters.iter().filter(|c| c.x1 > c.x0).map(|c| c.end).max().unwrap_or(line.end);
        }
        for cluster in &line.clusters {
            if x >= cluster.x0 && x < cluster.x1 {
                return if x < (cluster.x0 + cluster.x1) / 2.0 { cluster.start } else { cluster.end };
            }
        }
        line.clusters
            .iter()
            .min_by(|a, b| (a.x0 - x).abs().total_cmp(&(b.x0 - x).abs()))
            .map_or(line.start, |cluster| cluster.start)
    }

    /// The text between two points of a page (0..1), in reading order; with `word`, the
    /// word at the first point. None where there is no text.
    pub fn select(&self, page: usize, from: (f32, f32), to: (f32, f32), word: bool) -> Option<Selection> {
        let page = self.text_page(page)?;
        let g = &self.geometry;
        let point = |p: (f32, f32)| (p.0 * g.page_width, p.1 * g.page_height);
        let (from, to) = if word {
            let (x, y) = point(from);
            let line = &page.lines[self.line_at(page, y, false)?];
            let cluster = line.clusters.iter().find(|cluster| x >= cluster.x0 && x < cluster.x1)?;
            let text = self.block_text(line.section, line.block);
            let (start, end) = word_at(&text, cluster.start as usize)?;
            (
                Place { section: line.section, block: line.block, offset: start as u32 },
                Place { section: line.section, block: line.block, offset: end as u32 },
            )
        } else {
            let (x0, y0) = point(from);
            let (x1, y1) = point(to);
            let a = self.line_at(page, y0, true)?;
            let b = self.line_at(page, y1, true)?;
            let place = |index: usize, x: f32| {
                let line = &page.lines[index];
                Place { section: line.section, block: line.block, offset: Self::caret(line, x) }
            };
            let (a, b) = (place(a, x0), place(b, x1));
            if a <= b { (a, b) } else { (b, a) }
        };
        if from >= to {
            return None;
        }
        let mut text = String::new();
        let mut rects = Vec::new();
        let mut last: Option<(u32, u32)> = None;
        for line in &page.lines {
            let Some((a, b)) = Self::within(line, from, to) else { continue };
            let block = (line.section, line.block);
            if last.is_some() && last != Some(block) {
                text.push('\n');
            }
            last = Some(block);
            push_text(&mut text, slice(&self.block_text(line.section, line.block), a, b));
            self.line_rects(line, a, b, &mut rects);
        }
        if rects.is_empty() || text.is_empty() {
            return None;
        }
        Some(Selection { text, rects, from, to })
    }

    fn target(&self, target: &Target) -> Option<Link> {
        match target {
            Target::Url(url) => Some(Link::Url(url.clone())),
            Target::Place { section, anchor } => {
                let laid = self.laid()?;
                let blocks = laid.blocks.get(*section)?;
                let block = if anchor.is_empty() { None } else { self.anchors.get(&(*section as u32, anchor.clone())) };
                match block.and_then(|block| blocks.get(*block as usize)) {
                    Some((page, y)) => Some(Link::Page { page: *page as usize, y: (y / self.geometry.page_height).clamp(0.0, 1.0) }),
                    None => Some(Link::Page { page: *laid.sections.get(*section)? as usize, y: 0.0 }),
                }
            }
        }
    }

    /// Where a press on a point of a page (0..1) leads.
    pub fn link(&self, page: usize, x: f32, y: f32) -> Option<Link> {
        let page = self.text_page(page)?;
        let (x, y) = (x * self.geometry.page_width, y * self.geometry.page_height);
        let line = &page.lines[self.line_at(page, y, false)?];
        let link = line.links.iter().find(|link| x >= link.x0 && x <= link.x1)?;
        let span = self.book.sections.get(line.section as usize)?.blocks.get(line.block as usize)?.spans.get(link.span as usize)?;
        self.target(span.link.as_ref()?)
    }

    /// The rectangles of the links of a page, with where they lead.
    pub fn links(&self, page: usize) -> Vec<(Rect, Link)> {
        let Some(page) = self.text_page(page) else { return Vec::new() };
        let mut found = Vec::new();
        for line in &page.lines {
            for link in &line.links {
                let target = self
                    .book
                    .sections
                    .get(line.section as usize)
                    .and_then(|section| section.blocks.get(line.block as usize))
                    .and_then(|block| block.spans.get(link.span as usize))
                    .and_then(|span| span.link.as_ref())
                    .and_then(|target| self.target(target));
                if let Some(target) = target {
                    found.push((self.rect(line, link.x0, link.x1), target));
                }
            }
        }
        found
    }

    /// The picture at a point of a page of text, by its index in the book.
    pub fn picture(&self, page: usize, x: f32, y: f32) -> Option<usize> {
        let (width, height) = self.page_size(page);
        let (x, y) = (x * width, y * height);
        let placed = &self.text_page(page)?.pictures;
        placed.iter().rev().find(|it| x >= it.x && x <= it.x + it.width && y >= it.y && y <= it.y + it.height).map(|it| it.picture)
    }

    /// The table of contents, with the page every entry is on.
    pub fn outline(&self) -> Vec<OutlinePage> {
        self.book
            .outline
            .iter()
            .map(|entry| {
                let page = match &self.content {
                    Content::Text(_) => match self.target(&Target::Place { section: entry.section, anchor: entry.anchor.clone() }) {
                        Some(Link::Page { page, .. }) => page as i32,
                        _ => -1,
                    },
                    Content::Pictures(pages) => {
                        let block = self.anchors.get(&(entry.section as u32, entry.anchor.clone())).copied().unwrap_or(0);
                        let place = Place { section: entry.section as u32, block, offset: 0 };
                        if entry.section < self.book.sections.len() && !pages.is_empty() {
                            pages.partition_point(|(_, _, first)| *first < place).min(pages.len() - 1) as i32
                        } else {
                            -1
                        }
                    }
                };
                OutlinePage { title: entry.title.clone(), depth: entry.depth, page }
            })
            .collect()
    }

    /// The first place on a page.
    pub fn place(&self, page: usize) -> Place {
        let none = Place { section: 0, block: 0, offset: 0 };
        match &self.content {
            Content::Text(laid) => laid.pages.get(page.min(laid.pages.len().saturating_sub(1))).map_or(none, |page| page.first),
            Content::Pictures(pages) => pages.get(page.min(pages.len().saturating_sub(1))).map_or(none, |page| page.2),
        }
    }

    /// The place at a point of a page (0..1): the text nearest to it.
    pub fn place_at(&self, page: usize, x: f32, y: f32) -> Option<Place> {
        let page = self.text_page(page)?;
        let (x, y) = (x * self.geometry.page_width, y * self.geometry.page_height);
        let line = &page.lines[self.line_at(page, y, true)?];
        let shown = line.clusters.iter().filter(|cluster| cluster.x1 > cluster.x0);
        let cluster = shown
            .min_by(|a, b| {
                let away = |c: &crate::page::Cluster| if x < c.x0 { c.x0 - x } else if x >= c.x1 { x - c.x1 } else { 0.0 };
                away(a).total_cmp(&away(b))
            })
            .or(line.clusters.first())?;
        Some(Place { section: line.section, block: line.block, offset: cluster.start })
    }

    /// The page a place is on.
    pub fn page_of(&self, place: Place) -> usize {
        let firsts: Vec<Place> = match &self.content {
            Content::Text(laid) => laid.pages.iter().map(|page| page.first).collect(),
            Content::Pictures(pages) => pages.iter().map(|page| page.2).collect(),
        };
        if firsts.is_empty() {
            return 0;
        }
        let before = firsts.partition_point(|first| *first < place);
        if firsts.get(before) == Some(&place) { before } else { before.saturating_sub(1) }
    }

    /// Where the text from `from` up to `to` is now, page by page.
    pub fn rects_between(&self, from: Place, to: Place) -> Vec<(usize, Vec<Rect>)> {
        let Some(laid) = self.laid() else { return Vec::new() };
        let mut found = Vec::new();
        if from >= to {
            return found;
        }
        // The cover has the first place of the book too: the text starts after it.
        let first = self.page_of(from);
        for (index, page) in laid.pages.iter().enumerate().skip(first) {
            if page.first >= to && index > first {
                break;
            }
            let mut rects = Vec::new();
            for line in &page.lines {
                if let Some((a, b)) = Self::within(line, from, to) {
                    self.line_rects(line, a, b, &mut rects);
                }
            }
            if !rects.is_empty() {
                found.push((index, rects));
            }
        }
        found
    }
}

/// The word around a byte of a text: letters and digits with what joins them; a single
/// character where it is an East Asian one or a sign; nothing on white space.
fn word_at(text: &str, at: usize) -> Option<(usize, usize)> {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let c = text[at..].chars().next()?;
    if chars::is_space(c) || c == '\u{3000}' {
        return None;
    }
    let single = (at, at + c.len_utf8());
    if chars::is_cjk(c) || !(chars::is_word(c) || chars::joins_word(c)) {
        return Some(single);
    }
    let part = |c: char| chars::is_word(c) && !chars::is_cjk(c);
    let mut start = at;
    {
        let mut pending = None;
        for (index, c) in text[..at].char_indices().rev() {
            if part(c) {
                start = index;
                pending = None;
            } else if chars::joins_word(c) && pending.is_none() {
                pending = Some(index);
            } else {
                break;
            }
        }
    }
    let mut end = at;
    {
        let mut joined = false;
        for (index, c) in text[at..].char_indices() {
            if part(c) {
                end = at + index + c.len_utf8();
                joined = false;
            } else if chars::joins_word(c) && !joined {
                joined = true;
            } else {
                break;
            }
        }
    }
    if end <= start { Some(single) } else { Some((start, end)) }
}
