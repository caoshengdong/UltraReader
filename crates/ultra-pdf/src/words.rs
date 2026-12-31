//! What the interface asks of the text of a page, whichever engine reads it.

use crate::common::greater;
use crate::unicode::to_utf8;
use crate::{PagePoint, PageRect, TextMatch, TextSelection};

/// How far from a point, in points, a character may be to be the one at it.
pub(crate) const TOLERANCE: f64 = 2.0;
const SNIPPET_LENGTH: i32 = 24;

/// Divides a text, into sentences for example: the ranges of its bytes.
pub type Cut = fn(&str) -> Vec<std::ops::Range<usize>>;

/// The area of a character as high as its line, where y goes up.
pub(crate) struct LineBox {
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
}

fn single_line(text: &[u16]) -> String {
    const SPACE: u16 = b' ' as u16;
    let mut result: Vec<u16> = Vec::with_capacity(text.len());
    for &c in text {
        let space = c <= SPACE || c == 0x00a0 || c == 0xfffe || c == 0xffff;
        if !space {
            result.push(c);
        } else if result.last() != Some(&SPACE) {
            result.push(SPACE);
        }
    }
    to_utf8(&result)
}

fn is_word_character(c: u32) -> bool {
    if c < 0x80 {
        return matches!(c as u8, b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'\'');
    }
    // General punctuation, CJK punctuation and full width punctuation end a word.
    !(c == 0xa0
        || ((0x2000..=0x206f).contains(&c) && c != 0x2019)
        || (0x3000..=0x303f).contains(&c)
        || (0xff00..=0xff0f).contains(&c)
        || (0xff1a..=0xff20).contains(&c)
        || c >= 0xfffe)
}

/// The text of a page. Its characters are numbered as PDFium numbers them.
pub(crate) trait Words {
    fn count(&self) -> i32;
    /// A character, 0 where there is none.
    fn unicode(&self, index: i32) -> u32;
    fn text(&self, start: i32, length: i32) -> Vec<u16>;
    fn rects(&self, start: i32, length: i32) -> Vec<PageRect>;
    /// A point of the shown page in the page's own measure.
    fn position(&self, point: PagePoint) -> (f64, f64);
    /// The character at a point in the page's own measure, or a negative number.
    fn index_at(&self, x: f64, y: f64) -> i32;
    fn line_box(&self, index: i32) -> Option<LineBox>;
    /// Where an area of the page's own measure is on the page as it is shown.
    fn shown(&self, area: &LineBox) -> PageRect;
    /// The name of the font of a character and its flags, as the file tells them.
    fn font(&self, index: i32) -> (String, i32);
    /// The first character and the length of every place where `wanted` is, whatever its case.
    fn find(&self, wanted: &[u16]) -> Vec<(i32, i32)>;

    /// The character at a point, or the nearest one on the page.
    fn character_at(&self, point: PagePoint) -> i32 {
        let (x, y) = self.position(point);
        let exact = self.index_at(x, y);
        if exact >= 0 {
            return exact;
        }
        let mut nearest = -1;
        let mut nearest_distance = 0.0;
        for index in 0..self.count() {
            // As high as the line, so that no letter with a descender is nearer than its neighbors.
            let Some(area) = self.line_box(index) else {
                continue;
            };
            if area.right <= area.left || area.top <= area.bottom {
                continue;
            }
            let (left, right) = (f64::from(area.left), f64::from(area.right));
            let (bottom, top) = (f64::from(area.bottom), f64::from(area.top));
            let dx = greater(greater(left - x, 0.0), x - right);
            // Lines count more than columns: beside a line, its end is meant.
            let dy = greater(greater(bottom - y, 0.0), y - top) * 4.0;
            let distance = dx * dx + dy * dy;
            if nearest < 0 || distance < nearest_distance {
                nearest = index;
                nearest_distance = distance;
            }
        }
        nearest
    }

    /// Every place where `wanted` is, with the words around it.
    fn search(&self, wanted: &[u16]) -> Vec<TextMatch> {
        let mut matches = Vec::new();
        for (start, length) in self.find(wanted) {
            if length <= 0 {
                break;
            }
            let before = (start - SNIPPET_LENGTH).max(0);
            matches.push(TextMatch {
                rects: self.rects(start, length),
                before: single_line(&self.text(before, start - before)),
                text: single_line(&self.text(start, length)),
                after: single_line(&self.text(start + length, SNIPPET_LENGTH * 2)),
            });
        }
        matches
    }

    /// The parts that `cut` divides the text into, as ranges of its bytes, with where they are.
    fn parts(&self, cut: Cut) -> Vec<TextSelection> {
        let mut text = String::new();
        // The byte that every character starts at, with the character.
        let mut from: Vec<(usize, i32)> = Vec::new();
        let mut line: Option<LineBox> = None;
        for index in 0..self.count() {
            if let Some(c) = char::from_u32(self.unicode(index)).filter(|c| *c != '\0') {
                if text.ends_with('\n') && !c.is_whitespace() {
                    // Lines far apart, or of letters of another size, are paragraphs of their own.
                    let next = self.line_box(index).filter(|area| area.top > area.bottom);
                    if let (Some(line), Some(next)) = (&line, &next) {
                        let (height, own) = (line.top - line.bottom, next.top - next.bottom);
                        if own > height * 1.25 || height > own * 1.25 || line.bottom - next.top > height.max(own) * 0.9 {
                            from.push((text.len(), index));
                            text.push('\n');
                        }
                    }
                    line = next;
                } else if line.is_none() {
                    line = self.line_box(index).filter(|area| area.top > area.bottom);
                }
                from.push((text.len(), index));
                text.push(c);
            }
        }
        let at = |byte: usize| from.partition_point(|(start, _)| *start < byte);
        cut(&text).into_iter().filter_map(|part| {
            let first = from.get(at(part.start))?.1;
            let last = from.get(at(part.end).checked_sub(1)?)?.1;
            Some(TextSelection { text: text.get(part)?.to_owned(), rects: self.rects(first, (last - first + 1).max(1)) })
        }).collect()
    }

    /// The text between two points in reading order, or the word at the first one.
    fn select(&self, from: PagePoint, to: PagePoint, word: bool) -> TextSelection {
        // A point left of the page is the page's first character and one right of it the last: a
        // selection that goes on over several pages takes the pages between whole.
        let character_at = |point: PagePoint| {
            if point.x < 0.0 {
                0
            } else if point.x > 1.0 {
                self.count() - 1
            } else {
                self.character_at(point)
            }
        };
        let mut first = character_at(from);
        let mut last = if word { first } else { character_at(to) };
        if first < 0 || last < 0 {
            return TextSelection::default();
        }
        if first > last {
            std::mem::swap(&mut first, &mut last);
        }
        if word {
            let in_word = |index: i32| is_word_character(self.unicode(index));
            if in_word(first) {
                while first > 0 && in_word(first - 1) {
                    first -= 1;
                }
                while last + 1 < self.count() && in_word(last + 1) {
                    last += 1;
                }
            }
        }
        let length = last - first + 1;
        TextSelection { text: to_utf8(&self.text(first, length)), rects: self.rects(first, length) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_end_at_punctuation() {
        for c in "aZ09_'é几\u{2019}".chars() {
            assert!(is_word_character(c as u32), "{c}");
        }
        for c in " .,-\u{a0}\u{2014}\u{3002}\u{ff0c}\u{ff1a}\u{fffe}".chars() {
            assert!(!is_word_character(c as u32), "{c}");
        }
    }

    #[test]
    fn a_snippet_is_one_line() {
        let text: Vec<u16> = "  a\r\n b\u{a0}\u{fffe}c \u{ffff}".encode_utf16().collect();
        assert_eq!(single_line(&text), " a b c ");
    }
}
