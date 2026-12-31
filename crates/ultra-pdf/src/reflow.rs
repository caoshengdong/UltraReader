//! The text of a PDF as headings and paragraphs, with its figures as pictures: what is needed to
//! set it anew for a small window. A PDF only says where its letters stand, so this is told from
//! their places and sizes.

use std::collections::{HashMap, HashSet};

use crate::document::Document;
use crate::flow::{PageLines, TextLine, alike, headings, is_wording};
use crate::{OutlineItem, PageRect};

/// A piece of the text, in reading order.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowPart {
    /// The page it begins on, from 0.
    pub page: i32,
    pub kind: FlowKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FlowKind {
    /// How deep it lies in the outline, and its text.
    Heading(i32, String),
    Paragraph(String),
    /// A figure, a table or a formula: a part of the page, in 0..1 of it.
    Picture(PageRect),
}

/// A place on a page in points.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Area {
    fn of(line: &TextLine) -> Self {
        Self { left: line.left, top: line.top, right: line.right, bottom: line.bottom }
    }

    fn join(self, other: Self) -> Self {
        Self { left: self.left.min(other.left), top: self.top.min(other.top), right: self.right.max(other.right), bottom: self.bottom.max(other.bottom) }
    }

    fn meets(&self, other: &Self) -> bool {
        self.left < other.right && other.left < self.right && self.top < other.bottom && other.top < self.bottom
    }

    fn has_middle_of(&self, line: &TextLine) -> bool {
        let (x, y) = ((line.left + line.right) / 2.0, (line.top + line.bottom) / 2.0);
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// How much of the narrower one lies beside the other.
    fn beside(&self, other: &Self) -> f32 {
        let shared = self.right.min(other.right) - self.left.max(other.left);
        shared / (self.right - self.left).min(other.right - other.left).max(1.0)
    }

    /// In 0..1 of a page, with a little of what is around it.
    fn share(&self, page: &PageLines) -> PageRect {
        const AROUND: f32 = 3.0;
        let (left, top) = ((self.left - AROUND).max(0.0), (self.top - AROUND).max(0.0));
        let (right, bottom) = ((self.right + AROUND).min(page.width), (self.bottom + AROUND).min(page.height));
        PageRect { x: left / page.width, y: top / page.height, width: (right - left) / page.width, height: (bottom - top) / page.height }
    }
}

/// The side of the squares a page is looked through in, in points.
const CELL: usize = 6;

/// The figures of a page: where something is drawn that is no text. `gray` has a byte for each
/// point of the page, dark for ink.
fn figures(page: &PageLines, gray: &[u8], width: usize, height: usize) -> Vec<Area> {
    let (columns, rows) = (width.div_ceil(CELL), height.div_ceil(CELL));
    let mut inked = vec![false; columns * rows];
    for (y, line) in gray.chunks_exact(width.max(1)).take(height).enumerate() {
        for (x, value) in line.iter().enumerate() {
            inked[y / CELL * columns + x / CELL] |= *value < 225;
        }
    }
    let scale = (width as f32 / page.width.max(1.0), height as f32 / page.height.max(1.0));
    for line in &page.lines {
        let cell = |value: f32, scale: f32, most: usize| ((value * scale).max(0.0) as usize / CELL).min(most.saturating_sub(1));
        for row in cell(line.top - 1.0, scale.1, rows)..=cell(line.bottom + 1.0, scale.1, rows) {
            for column in cell(line.left - 2.0, scale.0, columns)..=cell(line.right + 2.0, scale.0, columns) {
                inked[row * columns + column] = false;
            }
        }
    }
    // What lies no more than two squares apart belongs together.
    let mut found: Vec<Area> = Vec::new();
    let mut pending = Vec::new();
    for start in 0..inked.len() {
        if !std::mem::take(&mut inked[start]) {
            continue;
        }
        pending.push(start);
        let (mut left, mut top, mut right, mut bottom) = (columns, rows, 0, 0);
        while let Some(cell) = pending.pop() {
            let (column, row) = (cell % columns, cell / columns);
            (left, top, right, bottom) = (left.min(column), top.min(row), right.max(column), bottom.max(row));
            for near_row in row.saturating_sub(2)..(row + 3).min(rows) {
                for near in column.saturating_sub(2)..(column + 3).min(columns) {
                    if std::mem::take(&mut inked[near_row * columns + near]) {
                        pending.push(near_row * columns + near);
                    }
                }
            }
        }
        let point = |cell: usize, scale: f32| (cell * CELL) as f32 / scale;
        found.push(Area { left: point(left, scale.0), top: point(top, scale.1), right: point(right + 1, scale.0), bottom: point(bottom + 1, scale.1) });
    }
    // A line below a heading, a dot, the frame around a page and the picture behind its text are no figures.
    found.retain(|area| {
        let (wide, high) = (area.right - area.left, area.bottom - area.top);
        let behind = wide * high > page.width * page.height * 0.6 && page.lines.iter().filter(|line| area.has_middle_of(line)).count() > 5;
        // What is printed up the edge of a page, as arXiv does, is none either.
        let edge = area.right < page.width * 0.1 || area.left > page.width * 0.9;
        wide >= 40.0 && high >= 24.0 && !behind && !edge
    });
    // Those that overlap are one.
    let mut joined: Vec<Area> = Vec::new();
    for mut area in found {
        while let Some(at) = joined.iter().position(|other| other.meets(&area)) {
            area = area.join(joined.swap_remove(at));
        }
        joined.push(area);
    }
    joined
}

/// Takes what is written in and around a figure into it: the names of its axes, its numbers.
fn with_labels(page: &PageLines, figures: Vec<Area>) -> Vec<Area> {
    let caption = |text: &str| ["fig", "table", "图", "表", "algorithm", "listing"].iter().any(|word| text.to_lowercase().starts_with(word));
    // A line of the running text, or the short last one of a paragraph, is no label.
    let running = |line: &TextLine| line.text.chars().count() > 45;
    let is_label = |line: &TextLine| !caption(&line.text) && line.text.chars().count() < 45 && !page.lines.iter().any(|other| {
        running(other) && (other.left - line.left).abs() < 30.0 && (other.top - line.top).abs() < line.size * 2.2 && alike(other.size, line.size)
    });
    let labels: Vec<&TextLine> = page.lines.iter().filter(|line| is_label(line)).collect();
    let mut grown: Vec<Area> = Vec::new();
    for mut area in figures {
        let mut left: Vec<&TextLine> = labels.clone();
        // From label to label, but not through the whole page.
        for _ in 0..4 {
            let near = Area { left: area.left - 12.0, top: area.top - 10.0, right: area.right + 12.0, bottom: area.bottom + 10.0 };
            let (taken, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|line| Area::of(line).meets(&near));
            left = rest;
            if taken.is_empty() {
                break;
            }
            area = taken.iter().fold(area, |area, line| area.join(Area::of(line)));
        }
        while let Some(at) = grown.iter().position(|other| other.meets(&area)) {
            area = area.join(grown.swap_remove(at));
        }
        grown.push(area);
    }
    grown
}

/// The head and the foot of the pages: what stands there again and again, and the page numbers.
fn furniture(pages: &[PageLines]) -> HashSet<(usize, usize)> {
    let key = |text: &str| text.chars().filter(|c| c.is_alphabetic()).collect::<String>().to_lowercase();
    let at_edge = |page: &PageLines, line: &TextLine| line.bottom < page.height * 0.1 || line.top > page.height * 0.9;
    let mut times: HashMap<String, usize> = HashMap::new();
    for page in pages {
        for text in page.lines.iter().filter(|line| at_edge(page, line)).map(|line| key(&line.text)).collect::<HashSet<_>>() {
            *times.entry(text).or_default() += 1;
        }
    }
    let often = if pages.len() < 6 { 2 } else { 3 };
    let mut found = HashSet::new();
    for (index, page) in pages.iter().enumerate() {
        for (at, line) in page.lines.iter().enumerate() {
            let letters = key(&line.text);
            let number = letters.is_empty() || letters.len() <= 5 && letters.chars().all(|c| "ivxlc".contains(c));
            // What is printed up the side of a page may be told letter by letter.
            let aside = line.right < page.width * 0.08 || line.left > page.width * 0.92;
            if aside || at_edge(page, line) && (number || times.get(&letters).is_some_and(|times| *times >= often)) {
                found.insert((index, at));
            }
        }
    }
    found
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '”', '’', '」', '』', ')', '）', ']']).ends_with(['.', '!', '?', ':', '。', '！', '？', '：', '…'])
}

fn begins_item(text: &str) -> bool {
    text.starts_with(['•', '●', '▪', '◦', '■', '□', '–', '—', '∗', '·'])
        || text.split_once(' ').is_some_and(|(first, _)| first.len() <= 4 && first.ends_with(['.', ')']) && first.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '('))
        || text.starts_with('[') && text[1..].starts_with(|c: char| c.is_ascii_digit())
}

/// Joins a line to the text before it.
fn append(text: &mut String, line: &str, hyphen: bool) {
    let wide = |c: Option<char>| c.is_some_and(|c| c >= '\u{2e80}');
    if !hyphen && !text.is_empty() && !(wide(text.chars().last()) && wide(line.chars().next())) {
        text.push(' ');
    }
    text.push_str(line);
}

/// A formula or a row of a table: a line that says nothing in words.
fn is_figure_like(line: &TextLine) -> bool {
    // A sentence with a formula in it is still one.
    if line.text.split(|c: char| !c.is_alphabetic()).filter(|word| word.chars().count() > 2).count() > 3 {
        return false;
    }
    let letters = line.text.chars().filter(|c| c.is_alphabetic()).count();
    let all = line.text.chars().filter(|c| !c.is_whitespace()).count();
    !is_wording(&line.text) && letters < 40 || letters * 5 < all * 2
}

/// Ends the paragraph that is being read, and puts the figures met within it behind it.
fn close(parts: &mut Vec<FlowPart>, open: &mut Option<(i32, String, TextLine)>, held: &mut Vec<FlowPart>) {
    if let Some((page, text, _)) = open.take() {
        parts.push(FlowPart { page, kind: FlowKind::Paragraph(text) });
    }
    parts.append(held);
}

/// The text of the pages as it is read. `figures` are the ones of each page.
fn flow_of(pages: &[PageLines], outline: &[OutlineItem], figures: &[Vec<Area>]) -> Vec<FlowPart> {
    let key = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let aside = furniture(pages);
    let mut parts: Vec<FlowPart> = Vec::new();
    // The paragraph that is being read: its page, its text and its last line.
    let mut open: Option<(i32, String, TextLine)> = None;
    // Figures met within it: they follow it, so that it is not parted.
    let mut held: Vec<FlowPart> = Vec::new();
    let mut next_heading = 0;
    let titles: Vec<String> = outline.iter().map(|item| key(&item.title)).collect();
    // The number of a heading may be on the page only.
    let tells = |title: &str, words: &str| !words.is_empty() && !title.is_empty()
        && (title.starts_with(words) || words.strip_suffix(title).is_some_and(|number| number.chars().all(|c| c.is_ascii_digit())));
    // What is left of a heading that goes over more than one line.
    let mut heading_rest = String::new();
    for (index, page) in pages.iter().enumerate() {
        let none = Vec::new();
        let mut waiting: Vec<Area> = figures.get(index).unwrap_or(&none).clone();
        waiting.sort_by(|a, b| a.top.total_cmp(&b.top));
        let lines: Vec<&TextLine> = page.lines.iter().enumerate()
            .filter(|(at, line)| !aside.contains(&(index, *at)) && !waiting.iter().any(|area| area.has_middle_of(line))).map(|(_, line)| line).collect();
        // How far the lines stand apart for the most part.
        let mut steps: Vec<f32> = lines.windows(2).map(|pair| pair[1].top - pair[0].top).filter(|step| *step > 2.0 && *step < 60.0).collect();
        steps.sort_by(f32::total_cmp);
        let step = steps.get(steps.len() / 3).copied().unwrap_or(14.0);
        let mut formula: Option<Area> = None;
        let mut here = true;
        // One that was not found on its page does not keep back those after it.
        while outline.get(next_heading).is_some_and(|item| item.page < index as i32) {
            next_heading += 1;
        }
        for line in &lines {
            let area = Area::of(line);
            // A figure comes before the first line that stands below it: that is what tells of it.
            while let Some(first) = waiting.iter().position(|figure| figure.bottom <= line.top + 4.0 && figure.beside(&area) > 0.3) {
                let figure = waiting.remove(first);
                if let Some(area) = formula.take() {
                    parts.push(FlowPart { page: index as i32, kind: FlowKind::Picture(area.share(page)) });
                }
                held.push(FlowPart { page: index as i32, kind: FlowKind::Picture(figure.share(page)) });
                if open.is_none() {
                    parts.append(&mut held);
                }
            }
            let same_line = open.as_ref().is_some_and(|(on, _, last)| {
                *on <= index as i32 && !here && last.bottom.min(line.bottom) - last.top.max(line.top) > 0.4 * last.size.min(line.size) && line.left >= last.left
            });
            let words = key(&line.text);
            let goes_on = !heading_rest.is_empty() && !words.is_empty() && heading_rest.starts_with(&words);
            // The next one, or a later one of this page where that is told by more than its first letters.
            let found = if goes_on { None } else {
                (next_heading..outline.len()).take_while(|at| outline[*at].page == index as i32)
                    .find(|at| tells(&titles[*at], &words) && (*at == next_heading || words.len() * 2 >= titles[*at].len()))
            };
            if goes_on || found.is_some() {
                if let Some(area) = formula.take() {
                    parts.push(FlowPart { page: index as i32, kind: FlowKind::Picture(area.share(page)) });
                }
                let Some(at) = found else {
                    heading_rest = heading_rest[words.len()..].to_owned();
                    here = false;
                    continue;
                };
                let item = &outline[at];
                close(&mut parts, &mut open, &mut held);
                parts.push(FlowPart { page: index as i32, kind: FlowKind::Heading(item.depth, item.title.clone()) });
                heading_rest = titles[at].strip_prefix(words.as_str()).unwrap_or_default().to_owned();
                next_heading = at + 1;
                here = false;
                continue;
            }
            heading_rest.clear();
            if !same_line && is_figure_like(line) {
                formula = Some(match formula {
                    Some(before) if line.top - before.bottom < step * 1.5 && line.bottom > before.top - step => before.join(area),
                    Some(before) => {
                        parts.push(FlowPart { page: index as i32, kind: FlowKind::Picture(before.share(page)) });
                        area
                    }
                    None => {
                        close(&mut parts, &mut open, &mut held);
                        area
                    }
                });
                continue;
            }
            // A short piece of text within a formula or beside it.
            if let Some(before) = &mut formula {
                if area.top < before.bottom - line.size * 0.5 && area.bottom > before.top && line.text.chars().count() < 30 {
                    *before = before.join(area);
                    continue;
                }
                parts.push(FlowPart { page: index as i32, kind: FlowKind::Picture(before.share(page)) });
                formula = None;
            }
            let goes_on = open.as_ref().is_some_and(|(_, text, last)| {
                if same_line {
                    return true;
                }
                let edge = lines.iter().filter(|other| (other.left - last.left).abs() < last.size * 2.5 && alike(other.size, last.size))
                    .map(|other| other.right).fold(last.right, f32::max);
                let short = last.right < edge - (edge - last.left) * 0.12;
                if last.hyphen && (here || line.top - last.top < step * 1.45) {
                    return true;
                }
                if (line.size / last.size - 1.0).abs() > 0.12 || begins_item(&line.text) && (!line.text.starts_with('[') || ends_sentence(text)) {
                    return false;
                }
                // At the top of a page or a column a paragraph goes on when its last sentence does.
                if here || line.top < last.top {
                    return !ends_sentence(text);
                }
                let indented = line.left > last.left + line.size * 0.8 && line.left < last.left + line.size * 5.0;
                line.top - last.top < step * 1.45 && !indented && !(short && ends_sentence(text))
            });
            here = false;
            match &mut open {
                Some((_, text, last)) if goes_on => {
                    append(text, &line.text, last.hyphen);
                    let left = if same_line { last.left } else { line.left };
                    let top = if same_line { last.top.min(line.top) } else { line.top };
                    let size = if same_line { last.size } else { line.size };
                    *last = TextLine { left, top, size, text: String::new(), ..(*line).clone() };
                }
                _ => {
                    close(&mut parts, &mut open, &mut held);
                    open = Some((index as i32, line.text.clone(), TextLine { text: String::new(), ..(*line).clone() }));
                }
            }
        }
        if let Some(area) = formula.take() {
            parts.push(FlowPart { page: index as i32, kind: FlowKind::Picture(area.share(page)) });
        }
        held.extend(waiting.iter().map(|figure| FlowPart { page: index as i32, kind: FlowKind::Picture(figure.share(page)) }));
        if open.is_none() {
            parts.append(&mut held);
        }
    }
    close(&mut parts, &mut open, &mut held);
    parts
}

impl Document {
    /// The document as text to be set anew. None where it has hardly any text, as a scan, or when
    /// `go_on` says no.
    pub fn flow(&self, go_on: impl Fn() -> bool) -> Option<Vec<FlowPart>> {
        let sizes = self.page_sizes();
        let mut pages = Vec::with_capacity(sizes.len());
        let mut pictures = Vec::with_capacity(sizes.len());
        for (index, size) in sizes.iter().enumerate() {
            if !go_on() {
                return None;
            }
            let lines = self.lines_of(index as i32, *size);
            let (width, height) = (size.width.round().clamp(1.0, 3000.0) as i32, size.height.round().clamp(1.0, 3000.0) as i32);
            pictures.push(match self.render_page(index as i32, width, height, 0, 1.0, 0) {
                Ok(image) => {
                    let gray: Vec<u8> = image.pixels.as_chunks::<4>().0.iter().map(|pixel| pixel[0].min(pixel[1]).min(pixel[2])).collect();
                    with_labels(&lines, figures(&lines, &gray, image.width as usize, image.height as usize))
                }
                Err(_) => Vec::new(),
            });
            pages.push(lines);
        }
        let letters: usize = pages.iter().flat_map(|page| &page.lines).map(|line| line.text.chars().count()).sum();
        if letters < 10 * pages.len().max(1) {
            return None;
        }
        let own = self.outline();
        let told = headings(&pages);
        // Its own outline knows the depths, but only what is told from the lines knows the words on the page.
        let outline = if told.is_empty() { own.into_iter().filter(|item| item.page >= 0).collect() } else { told };
        Some(flow_of(&pages, &outline, &pictures))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, left: f32, right: f32, top: f32) -> TextLine {
        TextLine { text: text.into(), left, right, top, bottom: top + 10.0, size: 10.0, first: 10.0, bold: false, hyphen: false }
    }

    fn page(lines: Vec<TextLine>) -> PageLines {
        PageLines { width: 400.0, height: 600.0, lines }
    }

    fn told(parts: &[FlowPart]) -> Vec<String> {
        parts.iter().map(|part| match &part.kind {
            FlowKind::Heading(depth, text) => format!("{}# {text}", part.page + depth * 0),
            FlowKind::Paragraph(text) => format!("{} {text}", part.page),
            FlowKind::Picture(_) => format!("{} [picture]", part.page),
        }).collect()
    }

    #[test]
    fn lines_become_paragraphs() {
        let hyphen = TextLine { hyphen: true, ..line("and it is bro", 50.0, 350.0, 112.0) };
        let pages = [
            page(vec![
                line("A Heading", 50.0, 120.0, 80.0), line("The first line of the text goes on", 60.0, 350.0, 100.0), hyphen, line("ken in a word.", 50.0, 150.0, 124.0),
                line("The second one is indented and it goes", 60.0, 350.0, 136.0), line("on over the end of", 50.0, 350.0, 148.0), line("7", 200.0, 205.0, 570.0),
            ]),
            page(vec![line("the page, up to here.", 50.0, 180.0, 80.0), line("• An item", 60.0, 120.0, 92.0), line("8", 200.0, 205.0, 570.0)]),
        ];
        let outline = [OutlineItem { title: "A Heading".into(), page: 0, depth: 0 }];
        assert_eq!(told(&flow_of(&pages, &outline, &[])), [
            "0# A Heading", "0 The first line of the text goes on and it is broken in a word.",
            "0 The second one is indented and it goes on over the end of the page, up to here.", "1 • An item",
        ]);
    }

    #[test]
    fn a_heading_that_is_not_found_keeps_back_no_other() {
        let pages = [
            page(vec![line("1 Introduction", 50.0, 130.0, 80.0), line("Some text.", 50.0, 120.0, 100.0)]),
            page(vec![line("Third", 50.0, 90.0, 80.0), line("More text.", 50.0, 120.0, 100.0)]),
            page(vec![line("Fourth", 50.0, 90.0, 80.0), line("The last text.", 50.0, 120.0, 100.0)]),
        ];
        let item = |title: &str, page| OutlineItem { title: title.into(), page, depth: 0 };
        let outline = [item("Introduction", 0), item("Lost", 0), item("Second, in a figure", 1), item("Third", 1), item("Fourth", 2)];
        assert_eq!(told(&flow_of(&pages, &outline, &[])), ["0# Introduction", "0 Some text.", "1# Third", "1 More text.", "2# Fourth", "2 The last text."]);
    }

    #[test]
    fn columns_are_read_one_after_the_other_and_chinese_has_no_spaces() {
        let pages = [page(vec![
            line("左边一栏的第一行文字", 50.0, 190.0, 100.0), line("左边一栏的第二行还没有完", 50.0, 190.0, 112.0),
            line("右边一栏接着说下去。", 210.0, 350.0, 100.0), line("另起一段的文字在这里", 220.0, 350.0, 112.0),
        ])];
        assert_eq!(told(&flow_of(&pages, &[], &[])), ["0 左边一栏的第一行文字左边一栏的第二行还没有完右边一栏接着说下去。", "0 另起一段的文字在这里"]);
    }

    #[test]
    fn formulas_and_figures_are_pictures() {
        let lines = page(vec![
            line("The text before the formula is this:", 50.0, 350.0, 100.0), line("a = b + c", 150.0, 200.0, 120.0), line("(1)", 330.0, 350.0, 120.0),
            line("where the text goes on after it.", 50.0, 330.0, 140.0), line("Figure 1: What was drawn above.", 50.0, 300.0, 300.0),
        ]);
        let mut gray = vec![255u8; 400 * 600];
        for y in 180..280 {
            for x in 100..300 {
                gray[y * 400 + x] = if (x + y) % 9 == 0 { 0 } else { 255 };
            }
        }
        // The letters are ink as well, and a line below a heading is no figure.
        gray[105 * 400 + 60..105 * 400 + 300].fill(0);
        gray[400 * 400 + 50..400 * 400 + 350].fill(0);
        let found = figures(&lines, &gray, 400, 600);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].left > 90.0 && found[0].right < 310.0 && found[0].top > 170.0 && found[0].bottom < 290.0, "{found:?}");
        assert_eq!(told(&flow_of(&[lines], &[], &[found])), [
            "0 The text before the formula is this:", "0 [picture]", "0 where the text goes on after it.", "0 [picture]", "0 Figure 1: What was drawn above.",
        ]);
    }
}
