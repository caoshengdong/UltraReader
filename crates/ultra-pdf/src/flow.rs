//! The text of a page as lines with their place and size, and what follows from that: the
//! headings of a document that has no outline.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::document::{Document, Page, PageText, pdfium};
use crate::words::Words;
use crate::{OutlineItem, PageSize, sys};

/// A line of text. Places are in points from the upper left corner of the page as it is shown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextLine {
    pub text: String,
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    /// How high its letters stand, which grows with the size of the type.
    pub size: f32,
    /// The same of its first letter: small capitals begin with a large one.
    pub first: f32,
    pub bold: bool,
    /// The last word goes on in the next line.
    pub hyphen: bool,
}

/// The lines of a page, and its size.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageLines {
    pub width: f32,
    pub height: f32,
    pub lines: Vec<TextLine>,
}

/// A page with more characters than this is a map or a table of numbers.
const MOST_CHARACTERS: i32 = 60_000;
const MOST_HEADINGS: usize = 2000;
/// A shorter document needs no outline.
const FEWEST_PAGES: usize = 4;

fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// A line that is being put together.
#[derive(Default)]
struct Growing {
    line: TextLine,
    heights: Vec<f32>,
    letters: usize,
    bold: usize,
}

impl Growing {
    fn finish(mut self, into: &mut Vec<TextLine>) {
        if self.heights.is_empty() || self.line.text.trim().is_empty() {
            return;
        }
        self.line.first = self.heights[0];
        self.line.size = median(&mut self.heights);
        self.line.bold = self.bold * 5 >= self.letters * 4;
        self.line.text = self.line.text.split_whitespace().collect::<Vec<_>>().join(" ");
        // A number and the words after it are often written on their own, side by side.
        if let Some(last) = into.last_mut() {
            let shared = last.bottom.min(self.line.bottom) - last.top.max(self.line.top);
            let gap = self.line.left - last.right;
            if shared > 0.6 * last.size.min(self.line.size) && (-0.3 * last.size..2.5 * last.size).contains(&gap) && (last.size / self.line.size - 1.0).abs() < 0.15 {
                last.text = format!("{} {}", last.text, self.line.text);
                last.right = self.line.right;
                last.top = last.top.min(self.line.top);
                last.bottom = last.bottom.max(self.line.bottom);
                last.bold &= self.line.bold;
                last.hyphen = self.line.hyphen;
                return;
            }
        }
        into.push(self.line);
    }
}

fn is_bold(text: &PageText, index: i32) -> bool {
    let mut name = [0u8; 128];
    let mut flags = 0;
    // SAFETY: the text is loaded, and no more is written than there is room for.
    let length = unsafe { sys::FPDFText_GetFontInfo(text.get(), index, name.as_mut_ptr().cast(), name.len() as _, &mut flags) } as usize;
    let name = String::from_utf8_lossy(&name[..length.min(name.len())]).to_lowercase();
    // Bit 19 of the flags is that of a font that is made bold.
    flags & 1 << 18 != 0 || ["bold", "black", "heavy", "demi", "cmbx"].iter().any(|word| name.contains(word)) || name.contains("medi") && !name.contains("medium")
}

impl Document {
    /// The lines of a page in the order the file has them.
    pub fn lines(&self, page: i32) -> PageLines {
        self.lines_of(page, self.page_sizes().get(page.max(0) as usize).copied().unwrap_or_default())
    }

    pub(crate) fn lines_of(&self, page: i32, size: PageSize) -> PageLines {
        let mut found = PageLines { width: size.width, height: size.height, lines: Vec::new() };
        let pdfium = pdfium();
        let Some(loaded) = Page::load(&pdfium, self, page) else { return found };
        let Some(text) = PageText::load(&loaded) else { return found };
        let mut growing = Growing::default();
        let mut bold = false;
        for index in 0..text.count().min(MOST_CHARACTERS) {
            // SAFETY: the text is loaded.
            let sign = unsafe { sys::FPDFText_GetUnicode(text.get(), index) };
            let sign = char::from_u32(sign).unwrap_or(' ');
            // A hyphen at the end of a line comes as one of these.
            if matches!(sign, '\u{2}' | '\u{fffe}' | '\u{ad}') {
                growing.line.hyphen = true;
                continue;
            }
            if matches!(sign, '\r' | '\n') {
                std::mem::take(&mut growing).finish(&mut found.lines);
                continue;
            }
            if sign.is_whitespace() || sign.is_control() {
                growing.line.text.push(' ');
                continue;
            }
            let Some(area) = text.line_box(index) else { continue };
            // The corners as they are shown: a page can be turned.
            let area = loaded.rect(area.left.into(), area.top.into(), area.right.into(), area.bottom.into());
            let (left, top) = (area.x * size.width, area.y * size.height);
            let (right, bottom) = (left + area.width * size.width, top + area.height * size.height);
            let line = &mut growing.line;
            if !growing.heights.is_empty() && (top > line.bottom || bottom < line.top || left < line.left - (bottom - top) * 4.0) {
                std::mem::take(&mut growing).finish(&mut found.lines);
            }
            let line = &mut growing.line;
            if growing.heights.is_empty() {
                (line.left, line.right, line.top, line.bottom) = (left, right, top, bottom);
            } else {
                (line.left, line.right) = (line.left.min(left), line.right.max(right));
                (line.top, line.bottom) = (line.top.min(top), line.bottom.max(bottom));
            }
            line.hyphen = false;
            line.text.push(sign);
            growing.heights.push(bottom - top);
            if growing.letters % 4 == 0 {
                bold = is_bold(&text, index);
            }
            growing.letters += 1;
            growing.bold += usize::from(bold);
        }
        growing.finish(&mut found.lines);
        found
    }

    /// An outline made from the headings, for a document that brings none. Stops at `end` or when
    /// `go_on` says no, and then there is none.
    pub fn headings(&self, end: Instant, go_on: impl Fn() -> bool) -> Vec<OutlineItem> {
        let mut pages = Vec::new();
        for (page, size) in self.page_sizes().into_iter().enumerate() {
            if Instant::now() >= end || !go_on() {
                return Vec::new();
            }
            pages.push(self.lines_of(page as i32, size));
        }
        headings(&pages)
    }
}

/// How deep a heading that begins with a number lies: `2` is 0, `2.1` is 1; `第三章` is 0, `第二节` 1.
pub(crate) fn numbered(text: &str) -> Option<i32> {
    let first = text.split_whitespace().next()?;
    let mut signs = text.chars();
    if signs.next() == Some('第') {
        let kind = signs.take(8).find(|c| "编篇部卷章回节讲".contains(*c))?;
        return Some(i32::from("节".contains(kind)));
    }
    let number = first.trim_end_matches(['.', '、', '．', ')', '）', ':']);
    if first.chars().next()?.is_ascii_digit() {
        let parts: Vec<&str> = number.split('.').collect();
        // A year or a page is no number of a chapter.
        let fits = parts.iter().all(|part| (1..=2).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit()));
        let rest = text[first.len()..].trim_start();
        return (fits && parts.len() <= 4 && rest.chars().next().is_some_and(|c| c.is_alphabetic() && !c.is_lowercase())).then_some(parts.len() as i32 - 1);
    }
    let word = first.to_lowercase();
    let named = matches!(word.as_str(), "chapter" | "part" | "appendix" | "section");
    (named && text.split_whitespace().nth(1).is_some_and(|next| next.len() <= 6)).then_some(i32::from(word == "section"))
}

/// Whether two sizes are the same but for how they were written.
pub(crate) fn alike(a: f32, b: f32) -> bool {
    (a / b - 1.0).abs() < 0.04
}

/// Whether a line has a word in it and is no formula.
pub(crate) fn is_wording(text: &str) -> bool {
    let word = text.split(|c: char| !c.is_alphabetic()).any(|word| word.chars().count() > 2 || word.chars().any(|c| c >= '\u{2e80}'));
    word && !text.contains(['=', '≥', '≤', '∼', '→', '∑', '∫', '√', '|', '{', '}', '\u{fffd}'])
}

/// The headings among the lines of a document: lines in a larger or bolder type than its text.
pub fn headings(pages: &[PageLines]) -> Vec<OutlineItem> {
    // The size most of the text is set in.
    let mut sizes: HashMap<i32, usize> = HashMap::new();
    for line in pages.iter().flat_map(|page| &page.lines) {
        *sizes.entry((line.size * 2.0).round() as i32).or_default() += line.text.chars().count();
    }
    let Some((body, _)) = sizes.into_iter().max_by_key(|(size, count)| (*count, *size)) else { return Vec::new() };
    let body = body as f32 / 2.0;
    if body <= 0.0 {
        return Vec::new();
    }
    // What stands on many pages is no heading but the head of the page.
    let key = |text: &str| text.chars().filter(|c| c.is_alphabetic()).collect::<String>().to_lowercase();
    let mut on: HashMap<String, HashSet<usize>> = HashMap::new();
    for (index, page) in pages.iter().enumerate() {
        for line in &page.lines {
            if line.size > body * 0.8 && line.text.chars().count() <= 120 {
                on.entry(key(&line.text)).or_default().insert(index);
            }
        }
    }

    struct Found {
        page: usize,
        text: String,
        size: f32,
        bold: bool,
        number: Option<i32>,
        bottom: f32,
        hyphen: bool,
    }
    let mut found: Vec<Found> = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let from = found.len();
        for (at, line) in page.lines.iter().enumerate() {
            let length = line.text.chars().count();
            let letters = line.text.chars().filter(|c| c.is_alphabetic()).count();
            let number = numbered(&line.text);
            let larger = line.size > body * 1.12 || number.is_some() && line.first > body * 1.12;
            let goes_on = found.last().is_some_and(|last: &Found| {
                found.len() > from && alike(last.size, line.size) && last.bold == line.bold && line.top - last.bottom < line.size * 0.7
                    && line.top > last.bottom - line.size && number.is_none() && last.text.chars().count() < 160
            });
            // A bold line of the size of the text is a heading when it stands alone and has a number.
            let alone = page.lines.get(at + 1).is_none_or(|next| next.top > line.top + line.size * 0.5 && !(next.bold && alike(next.size, line.size)));
            let heads = larger || line.bold && line.size > body * 0.95 && number.is_some() && alone;
            if !heads || length > 110 || !is_wording(&line.text) || letters < 2 || letters * 2 < length || on.get(&key(&line.text)).is_some_and(|pages| pages.len() > 2) {
                continue;
            }
            // The end of a sentence, or one that begins in its middle.
            if !goes_on && (line.text.ends_with([',', ';', '，', '；', '。']) || line.text.starts_with(|c: char| c.is_lowercase())) {
                continue;
            }
            if goes_on {
                if let Some(last) = found.last_mut() {
                    let glue = if !last.hyphen && last.text.chars().last().is_some_and(|c| c < '\u{2e80}') { " " } else { "" };
                    last.text = format!("{}{glue}{}", last.text, line.text);
                    last.bottom = line.bottom;
                    last.hyphen = line.hyphen;
                }
                continue;
            }
            found.push(Found { page: index, text: line.text.clone(), size: line.size, bold: line.bold, number, bottom: line.bottom, hyphen: line.hyphen });
        }
        // A page full of large type is a slide or a title page: its first line names it.
        let here = &found[from..];
        if here.len() > 6 && here.iter().filter(|it| it.number.is_none()).count() > 4 {
            let numbered: Vec<bool> = here.iter().map(|it| it.number.is_some()).collect();
            let mut at = 0;
            let mut first = true;
            found.retain(|it| {
                if it.page != index {
                    return true;
                }
                let keep = numbered[at] || std::mem::take(&mut first);
                at += 1;
                keep
            });
        }
    }
    // One this long is a notice on the first page.
    found.retain(|it| it.number.is_some() || it.text.chars().count() <= 150);
    // So many large lines without a number are no headings: a form, slides, or type that is not told well.
    let plain = found.iter().filter(|it| it.number.is_none()).count();
    if pages.len() < FEWEST_PAGES || found.len() < 2 || plain * 2 > pages.len() * 5 + 10 || found.len() > MOST_HEADINGS || found.len() > pages.len() * 6 + 6 {
        return Vec::new();
    }

    // The sizes that are used, the largest first: each is a level, unless the numbers say more.
    let mut levels: Vec<f32> = Vec::new();
    for it in &found {
        if !levels.iter().any(|size| alike(*size, it.size)) {
            levels.push(it.size);
        }
    }
    levels.sort_by(|a, b| b.total_cmp(a));
    let numbers = found.iter().filter(|it| it.number.is_some()).count();
    let by_number = numbers >= 3 && numbers * 3 >= found.len();
    // Where numbers rule, a heading without one lies as deep as the numbered ones of its size.
    let mut depth_of: Vec<Option<i32>> = vec![None; levels.len()];
    let level = |size: f32| levels.iter().position(|other| alike(*other, size)).unwrap_or(0);
    if by_number {
        for it in &found {
            if let Some(number) = it.number {
                let slot = &mut depth_of[level(it.size)];
                *slot = Some(slot.map_or(number, |depth| depth.min(number)));
            }
        }
    }
    let mut items: Vec<OutlineItem> = Vec::new();
    for it in found {
        let depth = match it.number {
            Some(number) if by_number => number,
            _ => depth_of[level(it.size)].unwrap_or(if by_number { 0 } else { level(it.size) as i32 }),
        };
        // No heading lies more than one step below the one before it.
        let depth = depth.min(items.last().map_or(0, |last| last.depth + 1)).min(4);
        items.push(OutlineItem { title: it.text, page: it.page as i32, depth });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines from the top of a page down: text, size, bold.
    fn page(lines: &[(&str, f32, bool)]) -> PageLines {
        let mut top = 50.0;
        let lines = lines.iter().map(|&(text, size, bold)| {
            let line = TextLine { text: text.into(), left: 50.0, right: 300.0, top, bottom: top + size, size, first: size, bold, hyphen: false };
            top += size * 2.5;
            line
        }).collect();
        PageLines { width: 600.0, height: 800.0, lines }
    }

    const TEXT: (&str, f32, bool) = ("The text of the page goes on and on, as the text of a page does, line after line.", 10.0, false);

    fn told(pages: &[PageLines]) -> Vec<(String, i32, i32)> {
        headings(pages).into_iter().map(|item| (item.title, item.page, item.depth)).collect()
    }

    #[test]
    fn numbers_say_how_deep_a_heading_lies() {
        let head = ("Journal of Lines", 12.0, false);
        let pages = [
            page(&[head, ("A Study of Lines", 20.0, true), ("Abstract", 14.0, true), TEXT, TEXT, TEXT]),
            page(&[head, ("1 Introduction", 14.0, true), TEXT, ("1.1 What was known", 10.0, true), TEXT, TEXT]),
            page(&[head, TEXT, ("E = mc2 where E is large", 14.0, false), ("1.2 What was not", 10.0, true), TEXT, ("2024 was a good year", 10.0, false)]),
            page(&[head, ("2 Results", 14.0, true), TEXT, ("A bold line in the text", 10.0, true), TEXT]),
        ];
        assert_eq!(told(&pages), [
            ("A Study of Lines".into(), 0, 0), ("Abstract".into(), 0, 0), ("1 Introduction".into(), 1, 0),
            ("1.1 What was known".into(), 1, 1), ("1.2 What was not".into(), 2, 1), ("2 Results".into(), 3, 0),
        ]);
    }

    #[test]
    fn sizes_say_it_where_there_are_no_numbers() {
        let pages = [
            page(&[("The First Part", 20.0, false), TEXT, TEXT, ("A Beginning", 14.0, false), TEXT]), page(&[TEXT, TEXT, ("A Middle", 14.0, false), TEXT]),
            page(&[("The Second Part", 20.0, false), TEXT, TEXT]), page(&[("An End", 14.0, false), TEXT, TEXT]),
        ];
        assert_eq!(told(&pages).iter().map(|(_, page, depth)| (*page, *depth)).collect::<Vec<_>>(), [(0, 0), (0, 1), (1, 1), (2, 0), (3, 1)]);
        // Nothing but text has no headings, and neither has a leaflet.
        assert!(told(&[page(&[TEXT]), page(&[TEXT]), page(&[TEXT]), page(&[TEXT])]).is_empty() && told(&pages[..2]).is_empty() && told(&[]).is_empty());
    }

    #[test]
    fn chinese_chapters_are_told() {
        let body = ("正文一行接着一行，说的是很久以前的事情，没有什么特别的地方，读者也不必在意。", 10.0, false);
        let pages = [
            page(&[("第一章 开始", 16.0, true), body, ("第一节 缘起", 13.0, true), body]), page(&[body, ("第二节 经过", 13.0, true), body]),
            page(&[("第二章 结束", 16.0, true), body]), page(&[body, body]),
        ];
        assert_eq!(told(&pages).iter().map(|(title, page, depth)| (title.as_str(), *page, *depth)).collect::<Vec<_>>(),
                   [("第一章 开始", 0, 0), ("第一节 缘起", 0, 1), ("第二节 经过", 1, 1), ("第二章 结束", 2, 0)]);
    }

    #[test]
    fn the_lines_of_a_file_are_read() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/book.pdf");
        let document = Document::open(data.to_str().unwrap(), "").unwrap();
        let page = document.lines(0);
        assert!(!page.lines.is_empty() && page.width > 100.0);
        assert!(page.lines.iter().all(|line| line.size > 1.0 && line.right > line.left && line.bottom <= page.height + 1.0), "{page:?}");
        assert!(document.lines(99).lines.is_empty());
        // One that is stopped has none.
        assert!(document.headings(Instant::now(), || true).is_empty());
    }
}
