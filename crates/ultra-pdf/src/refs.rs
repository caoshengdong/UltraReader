//! What a text names without a link: "Figure 3", "Table 2", "Eq. (4)", "Section 2.1", "[12]", and
//! where in the document that is.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::document::Document;
use crate::flow::{PageLines, TextLine, is_wording, numbered};
use crate::{PageLink, PageRect, PlacedLink};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Figure,
    Table,
    Algorithm,
    Equation,
    Section,
    /// An entry of the bibliography.
    Entry,
}

/// A page, and how far down and across it, 0..1.
type Spot = (i32, f32, f32);

/// Where the things that can be named are: the page, and how far down it, 0..1.
#[derive(Debug, Default)]
pub(crate) struct Places {
    named: HashMap<(Kind, String), Spot>,
    /// The bibliographies: a list of entries that begins with `[1]` and counts on.
    lists: Vec<Vec<Spot>>,
}

/// The words that name something, longer ones before what they begin with.
const NAMES: [(&str, Kind); 26] = [
    ("figures", Kind::Figure), ("figure", Kind::Figure), ("figs.", Kind::Figure), ("fig.", Kind::Figure), ("fig", Kind::Figure),
    ("tables", Kind::Table), ("table", Kind::Table), ("tab.", Kind::Table),
    ("algorithm", Kind::Algorithm), ("alg.", Kind::Algorithm), ("listing", Kind::Algorithm),
    ("equations", Kind::Equation), ("equation", Kind::Equation), ("eqs.", Kind::Equation), ("eqns.", Kind::Equation), ("eqn.", Kind::Equation), ("eq.", Kind::Equation),
    ("sections", Kind::Section), ("section", Kind::Section), ("sect.", Kind::Section), ("sec.", Kind::Section), ("§", Kind::Section),
    ("图", Kind::Figure), ("表", Kind::Table), ("算法", Kind::Algorithm), ("公式", Kind::Equation),
];

/// What `text` names at `at`: its kind, its number, and where the naming ends.
fn name_at(text: &[char], at: usize) -> Option<(Kind, String, usize)> {
    let wide = |c: char| c >= '\u{2e80}';
    if at > 0 && text[at - 1].is_alphanumeric() && !wide(text[at]) {
        return None;
    }
    let (name, kind) = NAMES.iter().find(|(name, _)| {
        name.chars().enumerate().all(|(index, c)| text.get(at + index).is_some_and(|other| other.to_lowercase().eq(c.to_lowercase())))
    })?;
    // `Author§1` is a mark of a footnote.
    if text[at] == '§' && at > 0 && !text[at - 1].is_whitespace() && text[at - 1] != '(' {
        return None;
    }
    let mut end = at + name.chars().count();
    let skipped = |text: &[char], mut end: usize| {
        // The number may stand on the next line.
        let start = end;
        while end - start < 4 && text.get(end).is_some_and(|c| c.is_whitespace() || *c == '\u{a0}' || *c == '~') {
            end += 1;
        }
        end
    };
    end = skipped(text, end);
    let bracket = *kind == Kind::Equation && matches!(text.get(end), Some('(' | '（'));
    end += usize::from(bracket);
    let (number, mut end) = number_at(text, end)?;
    if bracket {
        matches!(text.get(end), Some(')' | '）')).then(|| end += 1)?;
    }
    Some((*kind, number, end))
}

/// `3`, `2.1`, `4-2`, `A.3`: a number at `at`, and where it ends.
fn number_at(text: &[char], at: usize) -> Option<(String, usize)> {
    let mut end = at;
    let mut number = String::new();
    // An appendix counts with a letter.
    if text.get(end).is_some_and(char::is_ascii_uppercase) && text.get(end + 1).is_some_and(|c| *c == '.') && text.get(end + 2).is_some_and(char::is_ascii_digit) {
        number.extend(&text[end..end + 2]);
        end += 2;
    }
    while let Some(c) = text.get(end) {
        let part = matches!(c, '.' | '-' | '–') && number.ends_with(|c: char| c.is_ascii_digit()) && text.get(end + 1).is_some_and(char::is_ascii_digit);
        if !c.is_ascii_digit() && !part {
            break;
        }
        number.push(if *c == '–' { '-' } else { *c });
        end += 1;
        if number.len() > 9 {
            return None;
        }
    }
    number.ends_with(|c: char| c.is_ascii_digit()).then_some((number, end))
}

/// Everything a text names: its kind and number, where the naming starts, and how long it is.
fn names_in(text: &[char]) -> Vec<(Kind, String, usize, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        if text[at] == '[' {
            // `[3]`, `[3, 5]`, `[2-4]`: every number leads to its entry.
            let close = text[at..].iter().take(60).position(|c| *c == ']').map(|length| at + length);
            let inner = close.map(|close| &text[at + 1..close]);
            if let Some(inner) = inner.filter(|inner| !inner.is_empty() && inner.iter().all(|c| c.is_ascii_digit() || c.is_whitespace() || matches!(c, ',' | '-' | '–' | ';'))) {
                let mut place = 0;
                while place < inner.len() {
                    let digits = inner[place..].iter().take_while(|c| c.is_ascii_digit()).count();
                    if (1..=4).contains(&digits) {
                        found.push((Kind::Entry, inner[place..place + digits].iter().collect(), at + 1 + place, digits));
                    }
                    place += digits.max(1);
                }
                at += inner.len() + 2;
                continue;
            }
        } else if let Some((kind, number, end)) = name_at(text, at) {
            found.push((kind, number, at, end - at));
            at = end;
            continue;
        }
        at += 1;
    }
    found
}

/// Whether what follows a name says that this is the thing itself: `Figure 3: The model`.
fn is_caption(line: &TextLine, kind: Kind, end: usize, text: &[char]) -> bool {
    match text.get(end) {
        Some(':' | '.' | '：' | '|' | '—') | None => true,
        Some(c) => c.is_whitespace() && (matches!(kind, Kind::Figure | Kind::Table) && text[0] >= '\u{2e80}' || line.bold && text.len() < 90),
    }
}

impl Places {
    /// Where something is that is named on `page`: a bibliography is the next one from there on.
    fn find(&self, kind: Kind, number: &str, page: i32) -> Option<Spot> {
        const FEWEST: usize = 3;
        if kind != Kind::Entry {
            return self.named.get(&(kind, number.to_owned())).copied();
        }
        let at = number.parse::<usize>().ok()?.checked_sub(1)?;
        let mut lists = self.lists.iter().filter(|list| list.len() >= FEWEST && at < list.len());
        lists.clone().find(|list| list.last().is_some_and(|(last, ..)| *last >= page)).or_else(|| lists.next_back()).map(|list| list[at])
    }

    /// Adds what a page has.
    fn read(&mut self, page: i32, lines: &PageLines) {
        /// How much of a page is shown of what is named: enough for a figure above its caption.
        const SHOWN: f32 = 0.3;
        let height = lines.height.max(1.0);
        for line in &lines.lines {
            let text: Vec<char> = line.text.chars().collect();
            let top = (line.top / height - 0.01).max(0.0);
            let left = line.left / lines.width.max(1.0);
            if let Some((kind, number, _)) = name_at(&text, 0).filter(|(kind, _, end)| is_caption(line, *kind, *end, &text)) {
                if matches!(kind, Kind::Figure | Kind::Table | Kind::Algorithm) {
                    let y = if kind == Kind::Figure { (line.bottom / height + 0.02 - SHOWN).max(0.0) } else { top };
                    self.named.entry((kind, number)).or_insert((page, y, left));
                }
            } else if text.first() == Some(&'[') {
                // A line of the text may begin with such a number as well, but does not count on.
                let number = number_at(&text, 1).filter(|(_, end)| text.get(*end) == Some(&']')).and_then(|(number, _)| number.parse::<usize>().ok());
                match (number, self.lists.last_mut()) {
                    // One or two that were not told stand where the next one does.
                    (Some(number), Some(list)) if number > list.len() && number <= list.len() + 3 => list.resize(number, (page, top, left)),
                    (Some(1), _) => self.lists.push(vec![(page, top, left)]),
                    _ => {}
                }
            } else if numbered(&line.text).is_some() && line.text.chars().count() < 90 {
                if let Some((number, _)) = number_at(&text, 0) {
                    self.named.entry((Kind::Section, number)).or_insert((page, top, left));
                }
            }
            // An equation has its number at the end of the line.
            if text.last() == Some(&')') {
                let open = text.iter().rposition(|c| *c == '(').unwrap_or(0);
                let numbered = number_at(&text, open + 1).filter(|(_, end)| *end == text.len() - 1);
                let before: String = text[..open].iter().collect();
                if let Some((number, _)) = numbered.filter(|_| before.trim().is_empty() || !is_wording(&before)) {
                    self.named.entry((Kind::Equation, number)).or_insert((page, (line.top / height - 0.06).max(0.0), left));
                }
            }
        }
    }
}

impl Document {
    /// Reads the document for what can be named in it. Long ones are read as far as `time` allows.
    pub(crate) fn places(&self, time: Duration) -> Places {
        let end = Instant::now() + time;
        let mut places = Places::default();
        for (page, size) in self.page_sizes().iter().enumerate() {
            if Instant::now() >= end {
                break;
            }
            places.read(page as i32, &self.lines_of(page as i32, *size));
        }
        places
    }

    /// The things a page names, as links to where they are.
    pub fn references(&self, page: i32) -> Vec<PlacedLink> {
        const READING_TIME: Duration = Duration::from_secs(4);
        let places = self.places.get_or_init(|| self.places(READING_TIME));
        if places.named.is_empty() && places.lists.is_empty() {
            return Vec::new();
        }
        let signs: Vec<char> = self.with_text(page, |text| {
            (0..text.count()).map(|index| char::from_u32(text.unicode(index)).unwrap_or('\u{fffd}')).collect()
        }).unwrap_or_default();
        let names = names_in(&signs);
        let spots: Vec<(i32, i32)> = names.iter().map(|(_, _, start, length)| (*start as i32, *length as i32)).collect();
        let rects: Vec<Vec<PageRect>> = self.with_text(page, move |text| {
            spots.into_iter().map(|(start, length)| text.rects(start, length)).collect()
        }).unwrap_or_default();
        names.into_iter().zip(rects).filter_map(|((kind, number, _, _), rects)| {
            let (target, y, x) = places.find(kind, &number, page)?;
            let rects: Vec<PageRect> = rects.into_iter().filter(|rect| rect.width > 0.0 && rect.height > 0.0).collect();
            // A caption does not lead to itself.
            let first = rects.first()?;
            let itself = target == page && match kind {
                Kind::Figure => (first.y - y - 0.27).abs() < 0.02,
                Kind::Equation => (first.y - y - 0.06).abs() < 0.015,
                _ => (first.y - y - 0.01).abs() < 0.01,
            };
            (!itself).then(|| PlacedLink { rects, link: PageLink::page(target, (x, y)) })
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(text: &str) -> Vec<(Kind, String, String)> {
        let signs: Vec<char> = text.chars().collect();
        names_in(&signs).into_iter().map(|(kind, number, start, length)| (kind, number, signs[start..start + length].iter().collect())).collect()
    }

    #[test]
    fn what_a_text_names_is_found() {
        let is = |kind, number: &str, text: &str| (kind, number.to_owned(), text.to_owned());
        assert_eq!(told("as Figure 3 and Fig. 2.1a show, see Tables 4"), [is(Kind::Figure, "3", "Figure 3"), is(Kind::Figure, "2.1", "Fig. 2.1"), is(Kind::Table, "4", "Tables 4")]);
        assert_eq!(told("by Eq. (4) and equation 5 in Section\n2.1."), [is(Kind::Equation, "4", "Eq. (4)"), is(Kind::Equation, "5", "equation 5"), is(Kind::Section, "2.1", "Section\n2.1")]);
        assert_eq!(told("shown before [3, 12] and [7-9]"), [is(Kind::Entry, "3", "3"), is(Kind::Entry, "12", "12"), is(Kind::Entry, "7", "7"), is(Kind::Entry, "9", "9")]);
        assert_eq!(told("如图3-2和表 1所示，见公式（6）"), [is(Kind::Figure, "3-2", "图3-2"), is(Kind::Table, "1", "表 1"), is(Kind::Equation, "6", "公式（6）")]);
        assert!(told("configure 3, a stable 4, the figure shows, Eq. (x), a[i], [see 3], [2024a]").is_empty());
    }

    #[test]
    fn captions_equations_and_entries_have_places() {
        let line = |text: &str, top: f32| TextLine { text: text.into(), left: 50.0, right: 300.0, top, bottom: top + 10.0, size: 10.0, first: 10.0, bold: false, hyphen: false };
        let mut places = Places::default();
        places.read(0, &PageLines { width: 600.0, height: 1000.0, lines: vec![
            line("Figure 1 shows what is meant.", 100.0), line("Figure 1: The model.", 500.0), line("a = b + c (3)", 600.0), line("as was shown before (4)", 620.0),
            line("2.1 What Was Known", 700.0), line("[5] is cited here", 720.0),
        ] });
        places.read(1, &PageLines { width: 600.0, height: 1000.0, lines: vec![line("Table 2. Results", 200.0), line("[1] A. Author. A Title. 2001.", 400.0), line("[2] B. Author.", 420.0), line("[9] in a text", 425.0), line("[3] C. Author.", 440.0), line("Figure 1: Again.", 800.0)] });
        let at = |kind, number: &str| places.find(kind, number, 0).map(|(page, y, _)| (page, (y * 100.0).round()));
        assert_eq!(at(Kind::Figure, "1"), Some((0, 23.0)));
        assert_eq!(at(Kind::Equation, "3"), Some((0, 54.0)));
        assert_eq!(at(Kind::Equation, "4"), None);
        assert_eq!(at(Kind::Section, "2.1"), Some((0, 69.0)));
        assert_eq!(at(Kind::Table, "2"), Some((1, 19.0)));
        assert_eq!(at(Kind::Entry, "3"), Some((1, 43.0)));
    }
}
