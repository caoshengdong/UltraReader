//! The text of one block as it gathers: runs of one style, white space collapsed as HTML does.

use crate::markup::is_space;
use crate::model::Span;

#[derive(Default)]
pub(crate) struct Line {
    pub spans: Vec<Span>,
    /// The last character written is a space that stands for white space.
    space: bool,
    /// That white space had the end of a line of the file in it.
    broken: bool,
    /// The last character that is not white space.
    before: Option<char>,
    /// White space is wanted before what comes next, in whatever style that has.
    wanted: bool,
    /// Something to see has been written: text that is not blank, or a picture.
    pub ink: bool,
}

fn same_style(a: &Span, b: &Span) -> bool {
    a.bold == b.bold && a.italic == b.italic && a.code == b.code && a.underline == b.underline && a.strike == b.strike && a.script == b.script && a.link == b.link
}

/// Characters that take room but show nothing.
fn is_blank(c: char) -> bool {
    matches!(c, '\u{A0}' | '\u{3000}' | '\u{200B}' | '\u{FEFF}' | '\u{2060}' | '\u{AD}' | '\u{2002}'..='\u{200A}') || is_space(c)
}

/// Characters of a writing without spaces between its words. Korean has them.
fn is_set_solid(c: char) -> bool {
    matches!(c, '\u{2E80}'..='\u{A4CF}' | '\u{F900}'..='\u{FAFF}' | '\u{FE30}'..='\u{FE4F}' | '\u{FF00}'..='\u{FF60}' | '\u{FFE0}'..='\u{FFE6}' | '\u{20000}'..='\u{3FFFF}')
}

impl Line {
    /// Makes the last span one of this style. `style` is a span without text.
    fn open(&mut self, style: &Span) {
        let reuse = self.spans.last().is_some_and(|last| last.picture.is_none() && same_style(last, style));
        if !reuse {
            self.spans.push(Span { text: String::new(), picture: None, ..style.clone() });
        }
    }

    /// Text whose white space collapses.
    pub fn push(&mut self, text: &str, style: &Span) {
        let mut ready = false;
        for c in text.chars() {
            let space = is_space(c);
            if space {
                self.broken = self.broken && self.space || c == '\n';
            } else if self.space && self.broken && is_set_solid(c) && self.before.is_some_and(is_set_solid) {
                // A line of the file that ends within a Chinese text is no space in it.
                if let Some(last) = self.spans.iter_mut().rev().find(|span| span.picture.is_some() || !span.text.is_empty())
                    && last.picture.is_none()
                    && last.text.ends_with(' ')
                {
                    last.text.pop();
                }
            }
            // White space is one space, in the style it was written in, and none where the
            // block starts. The room a Chinese paragraph starts with is the typesetter's to give.
            if space && (self.space || self.spans.is_empty()) || c == '\u{3000}' && !self.ink {
                continue;
            }
            if !ready {
                self.open(style);
                ready = true;
            }
            let Some(last) = self.spans.last_mut() else {
                return;
            };
            if space || self.wanted && !self.space {
                last.text.push(' ');
            }
            self.wanted = false;
            self.space = space;
            if !space {
                last.text.push(c);
                self.before = Some(c);
                self.ink |= !is_blank(c);
            }
        }
    }

    /// Text that keeps its spaces and line breaks.
    pub fn verbatim(&mut self, text: &str, style: &Span) {
        if text.is_empty() {
            return;
        }
        self.open(style);
        if let Some(last) = self.spans.last_mut() {
            last.text.extend(text.chars().filter(|c| *c != '\r'));
        }
        self.space = false;
        self.wanted = false;
        self.ink |= text.chars().any(|c| !is_blank(c));
    }

    /// White space, if text follows.
    pub fn soft_space(&mut self) {
        self.wanted = !self.spans.is_empty();
    }

    pub fn picture(&mut self, index: usize, alt: &str, style: &Span) {
        if self.wanted
            && !self.space
            && let Some(last) = self.spans.last_mut()
            && last.picture.is_none()
        {
            last.text.push(' ');
        }
        self.space = false;
        self.before = None;
        self.wanted = false;
        self.spans.push(Span { text: alt.to_string(), picture: Some(index), ..style.clone() });
        self.ink = true;
    }

    /// The spans, without empty ones. `pre` trims the line breaks a preformatted block ends with.
    pub fn finish(mut self, pre: bool) -> Vec<Span> {
        if let Some(last) = self.spans.last_mut() {
            let kept = if pre { last.text.trim_end_matches(['\n', ' ', '\t']).len() } else { last.text.trim_end_matches(' ').len() };
            if last.picture.is_none() {
                last.text.truncate(kept);
            }
        }
        self.spans.retain(|span| span.picture.is_some() || !span.text.is_empty());
        self.spans
    }

    /// The picture, where the line holds one picture and nothing else to see.
    pub fn lone_picture(&self) -> Option<usize> {
        let mut pictures = self.spans.iter().filter_map(|span| span.picture);
        let first = pictures.next()?;
        let alone = pictures.next().is_none() && self.spans.iter().all(|span| span.picture.is_some() || span.text.chars().all(is_blank));
        alone.then_some(first)
    }
}
