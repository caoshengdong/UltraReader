//! A paragraph: its text is divided into runs of one font, shaped, broken into lines and the
//! lines are filled.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use unicode_script::UnicodeScript;

use crate::chars;
use crate::fonts::{Font, Region, Stack, fonts};
use crate::page::{Cluster, Glyph, GlyphRun, InlinePicture, Line, LinkSpan, Stroke};

/// A stretch of a paragraph's text in one style.
pub(crate) struct Piece {
    pub range: Range<usize>,
    pub stack: Arc<Stack>,
    pub size: f32,
    /// Above the base line: for superscripts, and negative for subscripts.
    pub rise: f32,
    /// A line under the text: how far below the base line its top is, and how thick it is.
    pub underline: Option<(f32, f32)>,
    /// A line through the text, likewise (above the base line: negative).
    pub strike: Option<(f32, f32)>,
    /// The span of the block that names where a press leads.
    pub link: Option<u32>,
    /// The piece is a picture: its index, its width and height, and how far its top is above
    /// the base line.
    pub picture: Option<(usize, f32, f32, f32)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Flow {
    Justified,
    Start,
    Center,
    End,
}

pub(crate) struct Spec<'a> {
    /// Where the lines start on the page, and how wide they are.
    pub left: f32,
    pub width: f32,
    /// Of the first line.
    pub indent: f32,
    pub flow: Flow,
    pub line_height: f32,
    /// Of every line, from its top.
    pub baseline: f32,
    /// The type size the spacing is measured in.
    pub size: f32,
    pub region: Region,
    /// The text is East Asian: the punctuation it shares with Latin is set on the square.
    pub square: bool,
    /// Preformatted: spaces and line breaks are kept, and a line holds as much as fits.
    pub keep_spaces: bool,
    /// Added after every letter.
    pub letter_spacing: f32,
    pub language: Option<&'a rustybuzz::Language>,
    pub language_key: u64,
    /// Where long words may be parted.
    pub hyphens: Option<&'a crate::hyphens::Patterns>,
}

const BLANK: u8 = 1; // nothing is drawn; dropped at the end of a line
const STRETCH: u8 = 2; // a space that takes up the slack of a justified line
const WIDE: u8 = 4; // set on the square of East Asian type
const SHY: u8 = 8; // a soft hyphen, or the end of a part of a word: a line that ends here shows a hyphen
const PICTURE: u8 = 16;
const BREAK: u8 = 32; // a line may end after it
const MUST: u8 = 64; // a line must end after it
const PUNCT: u8 = 128; // East Asian punctuation with half of its square empty

struct Unit {
    start: u32,
    end: u32,
    width: f32,
    glyphs: (u32, u32),
    run: u32,
    flags: u8,
    level: u8,
    /// White at the left that is dropped where the unit starts a line.
    trim_start: f32,
    /// White at the right that is dropped where the unit ends a line.
    trim_end: f32,
    /// Moves the glyphs: for punctuation that lost the white at its left.
    shift: f32,
}

struct UnitGlyph {
    id: u16,
    x: f32,
    y: f32,
}

struct Run {
    font: Font,
    size: f32,
    piece: u32,
}

struct Shaper {
    buffer: Option<rustybuzz::UnicodeBuffer>,
    plans: HashMap<(u32, u32, bool, u64, bool), rustybuzz::ShapePlan>,
}

thread_local! {
    static SHAPER: RefCell<Shaper> = RefCell::new(Shaper { buffer: None, plans: HashMap::new() });
}

/// How much wider a glyph gets where a bold face is made up, in ems.
pub(crate) const EMBOLDEN: f32 = 0.032;

fn blank_width(c: char) -> f32 {
    match c {
        '\u{3000}' | '\u{2003}' | '\u{2001}' => 1.0,
        '\u{2002}' | '\u{2000}' => 0.5,
        '\u{2004}' => 0.333,
        '\u{2005}' => 0.25,
        '\u{2006}' | '\u{2009}' | '\u{202F}' => 0.18,
        '\u{200A}' => 0.1,
        '\u{205F}' => 0.22,
        '\n' | '\r' | '\u{2028}' | '\u{2029}' | '\u{000B}' | '\u{000C}' => 0.0,
        _ => 0.28,
    }
}

/// The script a character is shaped as, where it has one of its own.
fn script_of(c: char) -> Option<unicode_script::Script> {
    use unicode_script::Script;
    match c.script() {
        Script::Common | Script::Inherited | Script::Unknown => None,
        Script::Hiragana | Script::Katakana | Script::Bopomofo => Some(Script::Han),
        script => Some(script),
    }
}

struct Para<'a> {
    text: &'a str,
    pieces: &'a [Piece],
    spec: &'a Spec<'a>,
    units: Vec<Unit>,
    glyphs: Vec<UnitGlyph>,
    runs: Vec<Run>,
    /// Sums over the units before each index.
    widths: Vec<f32>,
    spaces: Vec<u32>,
    space_widths: Vec<f32>,
    gaps: Vec<u32>,
    /// For each index, the end of the units before it without the blanks they end in.
    visible: Vec<u32>,
    bidi: bool,
    rtl: bool,
}

pub(crate) fn layout(text: &str, pieces: &[Piece], spec: &Spec) -> Vec<Line> {
    let mut para = Para {
        text,
        pieces,
        spec,
        units: Vec::new(),
        glyphs: Vec::new(),
        runs: Vec::new(),
        widths: Vec::new(),
        spaces: Vec::new(),
        space_widths: Vec::new(),
        gaps: Vec::new(),
        visible: Vec::new(),
        bidi: false,
        rtl: false,
    };
    para.shape();
    if para.units.is_empty() {
        return vec![Line {
            start: 0,
            end: text.len() as u32,
            height: spec.line_height,
            baseline: spec.baseline,
            ..Line::default()
        }];
    }
    para.find_breaks();
    if let Some(patterns) = spec.hyphens.filter(|_| !para.bidi) {
        para.part_words(patterns);
    }
    para.fit_punctuation();
    para.measure();
    let mut lines = Vec::new();
    let mut start = 0;
    let count = para.units.len();
    for end in 1..=count {
        if end == count || para.units[end - 1].flags & MUST != 0 {
            let ends = if spec.keep_spaces { para.break_greedy(start, end) } else { para.break_best(start, end) };
            let mut from = start;
            for (index, to) in ends.iter().enumerate() {
                lines.push(para.fill(from, *to, index + 1 == ends.len()));
                from = *to;
            }
            start = end;
        }
    }
    if let Some(last) = lines.last_mut() {
        last.end = text.len() as u32;
    }
    if let Some(first) = lines.first_mut() {
        first.start = 0;
    }
    lines
}

impl Para<'_> {
    fn shape(&mut self) {
        let text = self.text;
        let levels: Option<Vec<u8>> = text.chars().any(chars::is_rtl).then(|| {
            let info = unicode_bidi::BidiInfo::new(text, None);
            self.rtl = info.paragraphs.first().is_some_and(|p| p.level.is_rtl());
            info.levels.iter().map(|level| level.number()).collect()
        });
        self.bidi = levels.is_some();
        let fonts = fonts();
        let mut previous: Option<Font> = None;
        for (piece_index, piece) in self.pieces.iter().enumerate() {
            let range = piece.range.start.min(text.len())..piece.range.end.min(text.len());
            if let Some((_, width, _, _)) = piece.picture {
                let level = levels.as_ref().and_then(|l| l.get(range.start)).copied().unwrap_or(0);
                self.runs.push(Run { font: Font::MISSING, size: piece.size, piece: piece_index as u32 });
                self.units.push(Unit {
                    start: range.start as u32,
                    end: range.end as u32,
                    width,
                    glyphs: (0, 0),
                    run: self.runs.len() as u32 - 1,
                    flags: PICTURE,
                    level,
                    trim_start: 0.0,
                    trim_end: 0.0,
                    shift: 0.0,
                });
                continue;
            }
            if range.is_empty() || !text.is_char_boundary(range.start) || !text.is_char_boundary(range.end) {
                continue;
            }
            // Runs of one font, script and direction.
            let mut run_start = range.start;
            let mut run_font: Option<Font> = None;
            let mut run_script: Option<unicode_script::Script> = None;
            let mut run_level = 0u8;
            for (offset, c) in text[range.clone()].char_indices() {
                let at = range.start + offset;
                let level = levels.as_ref().map_or(0, |l| l[at]);
                let font = if chars::is_invisible(c) || (c.script() == unicode_script::Script::Inherited && previous.is_some()) {
                    previous.unwrap_or_else(|| piece.stack.pick(' ', self.spec.region, false))
                } else {
                    let font = piece.stack.pick(c, self.spec.region, self.spec.square);
                    if font.is_missing() && (chars::is_space(c) || c == '\u{3000}') {
                        previous.filter(|font| !font.is_missing()).unwrap_or_else(|| piece.stack.pick(' ', self.spec.region, false))
                    } else {
                        font
                    }
                };
                previous = Some(font);
                let script = script_of(c);
                let same = run_font == Some(font)
                    && run_level == level
                    && (script.is_none() || run_script.is_none() || script == run_script);
                if !same {
                    if let Some(run_font) = run_font {
                        self.shape_run(run_start..at, run_font, run_script, run_level, piece_index, fonts);
                    }
                    run_start = at;
                    run_font = Some(font);
                    run_script = script;
                    run_level = level;
                } else if run_script.is_none() {
                    run_script = script;
                }
            }
            if let Some(run_font) = run_font {
                self.shape_run(run_start..range.end, run_font, run_script, run_level, piece_index, fonts);
            }
        }
        self.finish_units();
    }

    fn shape_run(
        &mut self,
        range: Range<usize>,
        font: Font,
        script: Option<unicode_script::Script>,
        level: u8,
        piece_index: usize,
        fonts: &crate::fonts::Fonts,
    ) {
        let piece = &self.pieces[piece_index];
        let size = piece.size;
        self.runs.push(Run { font, size, piece: piece_index as u32 });
        let run = self.runs.len() as u32 - 1;
        let slice = &self.text[range.clone()];
        let face = if font.is_missing() { None } else { fonts.face(font.face) };
        let Some(face) = face else {
            // No font has these characters: a box each.
            for (offset, c) in slice.char_indices() {
                let glyph = self.glyphs.len() as u32;
                self.glyphs.push(UnitGlyph { id: 0, x: 0.0, y: 0.0 });
                self.units.push(Unit {
                    start: (range.start + offset) as u32,
                    end: (range.start + offset + c.len_utf8()) as u32,
                    width: size * 0.62,
                    glyphs: (glyph, glyph + 1),
                    run,
                    flags: 0,
                    level,
                    trim_start: 0.0,
                    trim_end: 0.0,
                    shift: 0.0,
                });
            }
            return;
        };
        let rtl = level % 2 == 1;
        let tag = script.and_then(|script| {
            let name = script.short_name().as_bytes();
            <[u8; 4]>::try_from(name).ok().map(|bytes| ttf_parser::Tag::from_bytes(&bytes))
        });
        let hb_script = tag.and_then(rustybuzz::Script::from_iso15924_tag);
        let direction = if rtl { rustybuzz::Direction::RightToLeft } else { rustybuzz::Direction::LeftToRight };
        let spaced = self.spec.letter_spacing > 0.0;
        let scale = size / face.upem;
        let first_unit = self.units.len();
        SHAPER.with(|shaper| {
            let mut shaper = shaper.borrow_mut();
            let mut buffer = shaper.buffer.take().unwrap_or_default();
            buffer.push_str(slice);
            buffer.set_direction(direction);
            if let Some(script) = hb_script {
                buffer.set_script(script);
            }
            if let Some(language) = self.spec.language {
                buffer.set_language(language.clone());
            }
            let key = (font.face, hb_script.map_or(0, |s| s.tag().as_u32()), rtl, self.spec.language_key, spaced);
            let language = self.spec.language;
            // Letters that stand apart are not drawn as one.
            let apart = [b"liga", b"clig"].map(|tag| rustybuzz::Feature::new(ttf_parser::Tag::from_bytes(tag), 0, ..));
            let features: &[rustybuzz::Feature] = if spaced { &apart } else { &[] };
            let plan = shaper
                .plans
                .entry(key)
                .or_insert_with(|| rustybuzz::ShapePlan::new(&face.hb, direction, hb_script, language, features));
            // A buffer whose script is not set guesses one, and the plan must be for that one.
            let output = if hb_script.is_some() {
                rustybuzz::shape_with_plan(&face.hb, plan, buffer)
            } else {
                rustybuzz::shape(&face.hb, features, buffer)
            };
            let infos = output.glyph_infos();
            let positions = output.glyph_positions();
            let count = infos.len();
            let mut at = 0;
            while at < count {
                let cluster = infos[at].cluster;
                let first_glyph = self.glyphs.len() as u32;
                let mut pen = 0.0;
                while at < count && infos[at].cluster == cluster {
                    let position = &positions[at];
                    self.glyphs.push(UnitGlyph {
                        id: infos[at].glyph_id as u16,
                        x: pen + position.x_offset as f32 * scale,
                        y: position.y_offset as f32 * scale,
                    });
                    pen += position.x_advance as f32 * scale;
                    at += 1;
                }
                self.units.push(Unit {
                    start: (range.start + cluster as usize).min(range.end) as u32,
                    end: 0,
                    width: pen,
                    glyphs: (first_glyph, self.glyphs.len() as u32),
                    run,
                    flags: 0,
                    level,
                    trim_start: 0.0,
                    trim_end: 0.0,
                    shift: 0.0,
                });
            }
            shaper.buffer = Some(output.clear());
        });
        // In the order of the text, each unit up to the next one.
        let units = &mut self.units[first_unit..];
        if units.is_empty() {
            return;
        }
        if rtl || units.windows(2).any(|pair| pair[0].start > pair[1].start) {
            units.sort_by_key(|unit| unit.start);
        }
        units[0].start = range.start as u32;
        for index in 0..units.len() {
            units[index].end = if index + 1 < units.len() { units[index + 1].start } else { range.end as u32 };
        }
        let embolden = if font.embolden { size * EMBOLDEN } else { 0.0 };
        if embolden > 0.0 {
            for unit in &mut self.units[first_unit..] {
                if unit.width > 0.0 {
                    unit.width += embolden;
                }
            }
        }
    }

    /// What the units are, from the characters they stand for.
    fn finish_units(&mut self) {
        let text = self.text;
        let fonts = fonts();
        let mut leading = !self.spec.keep_spaces;
        let mut column = 0.0f32;
        for index in 0..self.units.len() {
            let unit = &mut self.units[index];
            if unit.flags & PICTURE != 0 {
                leading = false;
                continue;
            }
            let slice = &text[unit.start as usize..unit.end as usize];
            let Some(c) = slice.chars().next() else { continue };
            let run = &self.runs[unit.run as usize];
            if chars::is_space(c) || c == '\u{3000}' {
                unit.flags |= BLANK;
                unit.glyphs = (0, 0);
                let face = fonts.face(run.font.face);
                if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}' | '\u{000B}' | '\u{000C}') {
                    unit.width = 0.0;
                    column = 0.0;
                } else if c == '\t' {
                    let space = face.map_or(0.5, |face| face.space) * run.size;
                    let stop = (space * 4.0).max(1.0);
                    unit.width = if self.spec.keep_spaces { stop - column % stop } else { space };
                } else if !face.is_some_and(|face| face.has(c)) {
                    unit.width = blank_width(c) * run.size;
                }
                if matches!(c, ' ' | '\u{00A0}') {
                    unit.flags |= STRETCH;
                }
                if leading {
                    unit.width = 0.0;
                }
            } else {
                leading = false;
                if slice.chars().all(chars::is_invisible) {
                    unit.width = 0.0;
                    unit.glyphs = (0, 0);
                }
                if chars::is_cjk(c) {
                    unit.flags |= WIDE;
                }
            }
            if slice.ends_with('\u{00AD}') {
                unit.flags |= SHY;
            }
            column += unit.width;
        }
    }

    fn find_breaks(&mut self) {
        let mut unit = 0;
        let count = self.units.len();
        for (at, kind) in unicode_linebreak::linebreaks(self.text) {
            while unit < count && (self.units[unit].end as usize) < at {
                unit += 1;
            }
            if unit >= count {
                break;
            }
            if self.units[unit].end as usize == at {
                // Units without a byte of their own (a picture without a text) end where
                // the next one ends: the last of them takes the break.
                let mut last = unit;
                while last + 1 < count && self.units[last + 1].end as usize == at {
                    last += 1;
                }
                self.units[last].flags |= match kind {
                    unicode_linebreak::BreakOpportunity::Mandatory => BREAK | MUST,
                    unicode_linebreak::BreakOpportunity::Allowed => BREAK,
                };
            }
        }
        if let Some(last) = self.units.last_mut() {
            last.flags |= BREAK | MUST;
        }
    }

    /// Lets lines end within long words, where a hyphen may stand.
    fn part_words(&mut self, patterns: &crate::hyphens::Patterns) {
        let text = self.text;
        // A word that says itself where it can be parted knows better.
        let letter = |c: char| c.is_alphabetic() || c == '\u{AD}';
        let mut unit = 0;
        let mut rest = 0;
        while let Some(from) = text[rest..].find(letter).map(|at| rest + at) {
            let to = text[from..].find(|c: char| !letter(c)).map_or(text.len(), |at| from + at);
            rest = to;
            let word = &text[from..to];
            // Not before the last letters of "doesn't".
            let after = text[to..].strip_prefix(['\'', '\u{2019}']).map(|after| after.chars().take_while(|c| c.is_alphabetic()).count());
            if word.contains('\u{AD}') || after.is_some_and(|count| (1..=2).contains(&count)) {
                continue;
            }
            let parts = patterns.parts(word);
            if parts.is_empty() {
                continue;
            }
            for (at, (byte, _)) in word.char_indices().enumerate() {
                if parts.binary_search(&at).is_err() {
                    continue;
                }
                while unit < self.units.len() && (self.units[unit].end as usize) < from + byte {
                    unit += 1;
                }
                // Letters drawn as one are not parted.
                if self.units.get(unit).is_some_and(|unit| unit.end as usize == from + byte && unit.flags & (BLANK | PICTURE | WIDE) == 0) {
                    self.units[unit].flags |= SHY | BREAK;
                }
            }
        }
    }

    /// East Asian punctuation stands on a square half of which is empty. Where two of them
    /// meet, and at the ends of a line, the empty half is given up. Between East Asian and
    /// Latin letters a little room is added.
    fn fit_punctuation(&mut self) {
        let fonts = fonts();
        let text = self.text;
        let count = self.units.len();
        // 1: the left half is empty (an opening bracket); 2: the right half is.
        let mut side = vec![0u8; count];
        for index in 0..count {
            let unit = &self.units[index];
            if unit.flags & WIDE == 0 || unit.glyphs.1 - unit.glyphs.0 != 1 {
                continue;
            }
            let run = &self.runs[unit.run as usize];
            let Some(c) = text[unit.start as usize..unit.end as usize].chars().next() else { continue };
            if chars::is_cjk_letter(c) || (unit.width - run.size).abs() > run.size * 0.05 {
                continue;
            }
            let Some(face) = fonts.face(run.font.face) else { continue };
            let glyph = ttf_parser::GlyphId(self.glyphs[unit.glyphs.0 as usize].id);
            let Some(bounds) = face.hb.glyph_bounding_box(glyph) else { continue };
            let left = bounds.x_min as f32 / face.upem;
            let right = 1.0 - bounds.x_max as f32 / face.upem;
            if left >= 0.5 && right < 0.35 {
                side[index] = 1;
            } else if right >= 0.5 && left < 0.35 {
                side[index] = 2;
            }
        }
        // Quotation marks are drawn narrow in most fonts. In East Asian text they stand on
        // a square like every other sign: an opening one at its right, a closing one at its left.
        if self.spec.square {
            for index in 0..count {
                let unit = &self.units[index];
                if unit.flags & (BLANK | PICTURE) != 0 || unit.glyphs.1 - unit.glyphs.0 != 1 {
                    continue;
                }
                let size = self.runs[unit.run as usize].size;
                if unit.width <= 0.0 || unit.width > size * 0.9 {
                    continue;
                }
                let c = text[unit.start as usize..unit.end as usize].chars().next();
                let east = |index: usize| self.units.get(index).is_some_and(|unit| unit.flags & WIDE != 0);
                match c {
                    Some('\u{201C}' | '\u{2018}') if east(index + 1) || side.get(index + 1) == Some(&1) => {
                        let unit = &mut self.units[index];
                        unit.shift = size - unit.width;
                        unit.width = size;
                        unit.flags |= WIDE;
                        side[index] = 1;
                    }
                    Some('\u{201D}' | '\u{2019}') if index > 0 && (east(index - 1) || side[index - 1] == 2) => {
                        let unit = &mut self.units[index];
                        unit.width = size;
                        unit.flags |= WIDE;
                        side[index] = 2;
                    }
                    _ => {}
                }
            }
        }
        for index in 0..count {
            let half = self.runs[self.units[index].run as usize].size * 0.5;
            match side[index] {
                1 => {
                    self.units[index].flags |= PUNCT;
                    if index > 0 && side[index - 1] == 1 {
                        // Two opening brackets: the second moves up to the first.
                        self.units[index].width -= half;
                        self.units[index].shift -= half;
                    } else {
                        self.units[index].trim_start = half;
                    }
                }
                2 => {
                    self.units[index].flags |= PUNCT;
                    if index + 1 < count && side[index + 1] != 0 {
                        self.units[index].width -= half;
                    } else {
                        self.units[index].trim_end = half;
                    }
                }
                _ => {}
            }
        }
        // A sixth of an em between a Chinese character and a Latin letter or digit.
        for index in 0..count.saturating_sub(1) {
            let (a, b) = (&self.units[index], &self.units[index + 1]);
            if (a.flags | b.flags) & (BLANK | PICTURE) != 0 || (a.flags ^ b.flags) & WIDE == 0 {
                continue;
            }
            let last = text[a.start as usize..a.end as usize].chars().next_back();
            let next = text[b.start as usize..b.end as usize].chars().next();
            let (Some(last), Some(next)) = (last, next) else { continue };
            let (wide, narrow) = if a.flags & WIDE != 0 { (last, next) } else { (next, last) };
            if chars::is_cjk_letter(wide) && narrow.is_alphanumeric() && !chars::is_cjk(narrow) {
                let room = self.runs[a.run as usize].size / 6.0;
                self.units[index].width += room;
                self.units[index].trim_end += room;
            }
        }
    }

    fn measure(&mut self) {
        let count = self.units.len();
        let text = self.text;
        self.widths = Vec::with_capacity(count + 1);
        self.spaces = Vec::with_capacity(count + 1);
        self.space_widths = Vec::with_capacity(count + 1);
        self.gaps = Vec::with_capacity(count + 1);
        self.visible = Vec::with_capacity(count + 1);
        if self.spec.letter_spacing > 0.0 && !self.bidi {
            for unit in &mut self.units {
                if unit.flags & (BLANK | PICTURE) == 0 && unit.width > 0.0 {
                    unit.width += self.spec.letter_spacing;
                    // Not after the last letter of a line.
                    unit.trim_end += self.spec.letter_spacing;
                }
            }
        }
        let (mut width, mut spaces, mut space_width, mut gaps, mut visible) = (0.0f32, 0u32, 0.0f32, 0u32, 0u32);
        for index in 0..=count {
            self.widths.push(width);
            self.spaces.push(spaces);
            self.space_widths.push(space_width);
            self.gaps.push(gaps);
            self.visible.push(visible);
            if index == count {
                break;
            }
            let unit = &self.units[index];
            width += unit.width;
            if unit.flags & BLANK == 0 {
                visible = index as u32 + 1;
            }
            if unit.flags & STRETCH != 0 {
                spaces += 1;
                space_width += unit.width;
            }
            if let Some(next) = self.units.get(index + 1)
                && (unit.flags | next.flags) & BLANK == 0
                && (unit.flags | next.flags) & WIDE != 0
            {
                // Dashes and dots that are drawn as one stay together.
                let a = text[unit.start as usize..unit.end as usize].chars().next();
                let b = text[next.start as usize..next.end as usize].chars().next();
                let joined = a == b && matches!(a, Some('\u{2014}' | '\u{2026}' | '\u{22EF}' | '\u{2015}' | '\u{2500}'));
                if !joined {
                    gaps += 1;
                }
            }
        }
    }

    /// The end of the line `from..to` without the blanks it ends in.
    fn visible_end(&self, from: usize, to: usize) -> usize {
        (self.visible[to] as usize).max(from)
    }

    fn hyphen(&self, to: usize) -> Option<(u16, f32)> {
        let unit = &self.units[to - 1];
        if unit.flags & SHY == 0 {
            return None;
        }
        let run = &self.runs[unit.run as usize];
        let face = fonts().face(run.font.face)?;
        face.hyphen.map(|(glyph, width)| (glyph, width * run.size))
    }

    fn trim_start(&self, from: usize) -> f32 {
        if from == 0 || self.bidi { 0.0 } else { self.units[from].trim_start }
    }

    /// How wide the line `from..to` is as it is set.
    fn width(&self, from: usize, to: usize) -> f32 {
        let end = self.visible_end(from, to);
        if end <= from {
            return 0.0;
        }
        let mut width = self.widths[end] - self.widths[from] - self.trim_start(from) - self.units[end - 1].trim_end;
        if end == to
            && let Some((_, hyphen)) = self.hyphen(to)
        {
            width += hyphen;
        }
        width
    }

    /// The room a line that starts at `from` has.
    fn room(&self, from: usize) -> f32 {
        let indent = if from == 0 { self.spec.indent } else { 0.0 };
        (self.spec.width - indent).max(1.0)
    }

    /// How a justified line `from..to` takes up `slack`: what every space and every gap
    /// between East Asian characters gets, how far the line is from what it likes to be (1
    /// is a space half as wide again), and whether the line ends at the margin so: where
    /// the spaces would open too wide they stay as they are, and the line ends where it
    /// does, as in a text that is not justified.
    fn stretch(&self, from: usize, to: usize, slack: f32) -> (f32, f32, f32, bool) {
        let end = self.visible_end(from, to);
        let spaces = (self.spaces[end] - self.spaces[from]) as f32;
        let space_width = self.space_widths[end] - self.space_widths[from];
        let gaps = if end >= from + 2 { (self.gaps[end - 1] - self.gaps[from]) as f32 } else { 0.0 };
        if slack < 0.0 {
            // A little too long: the spaces give way.
            let most = space_width * 0.2;
            if most <= 0.0 {
                return (0.0, 0.0, f32::INFINITY, false);
            }
            let ratio = -slack / most;
            return (slack / spaces.max(1.0), 0.0, ratio, ratio <= 1.0);
        }
        if gaps >= 2.0 && gaps >= spaces * 3.0 {
            // An East Asian line: every gap takes the same.
            let each = slack / (gaps + spaces);
            let ratio = each / (self.spec.size * 0.1);
            let fits = each <= self.spec.size * 0.3;
            return if fits { (each, each, ratio, true) } else { (0.0, 0.0, ratio, false) };
        }
        if spaces > 0.0 {
            // The widest gap is as wide as four spaces: seldom more than a line that ends
            // before a long word needs.
            let ratio = slack / (space_width * 0.5);
            let fits = ratio <= 6.0;
            return (if fits { slack / spaces } else { 0.0 }, 0.0, ratio, fits);
        }
        (0.0, 0.0, slack / (self.spec.size * 0.14), slack < 0.01)
    }

    /// What a line costs: the less, the better it looks. `None` where it does not fit.
    fn cost(&self, from: usize, to: usize, last: bool) -> Option<f32> {
        let room = self.room(from);
        let width = self.width(from, to);
        let slack = room - width;
        let hyphen = if self.units[to - 1].flags & SHY != 0 { 50.0f32 } else { 0.0 };
        let justified = self.spec.flow == Flow::Justified;
        if slack < -0.01 {
            if !justified {
                return None;
            }
            let (_, _, ratio, fits) = self.stretch(from, to, slack);
            if !fits {
                return None;
            }
            return Some((10.0 + 100.0 * ratio.powi(3)).powi(2) + hyphen * hyphen);
        }
        if last {
            // A last line of a word or less is a blemish worth a looser line before it.
            let runt = width < (self.spec.size * 2.5).min(room * 0.2) && from > 0;
            return Some(if runt { 6000.0 } else { 0.0 });
        }
        let badness = if justified {
            // A line that will be left ragged still counts by how far it is from full, so
            // that the white is not all thrown into one line to make the others perfect.
            let (_, _, ratio, fits) = self.stretch(from, to, slack);
            (100.0 * ratio.powi(3)).min(1.0e7) + if fits { 0.0 } else { 3000.0 }
        } else {
            100.0 * (slack / room)
        };
        Some((10.0 + badness).powi(2) + hyphen * hyphen)
    }

    /// Where a line may end between `start` and `end`, with what it costs to end it there.
    fn candidates(&self, start: usize, end: usize) -> Vec<(u32, f32)> {
        let narrowest = (self.spec.width - self.spec.indent).max(1.0);
        let mut found = Vec::new();
        let mut chunk = start;
        for to in start + 1..=end {
            if self.units[to - 1].flags & BREAK == 0 && to != end {
                continue;
            }
            if to - chunk > 1 && self.width(chunk, to) > narrowest {
                // A word wider than the line is broken wherever it must be.
                for inside in chunk + 1..to {
                    found.push((inside as u32, 200.0));
                }
            }
            found.push((to as u32, 0.0));
            chunk = to;
        }
        found
    }

    /// The line ends that make the paragraph look best as a whole.
    fn break_best(&self, start: usize, end: usize) -> Vec<usize> {
        let candidates = self.candidates(start, end);
        // Node 0 is the start; node n is the candidate n - 1.
        let position = |node: usize| if node == 0 { start } else { candidates[node - 1].0 as usize };
        let mut best = vec![f32::INFINITY; candidates.len() + 1];
        let mut from = vec![0u32; candidates.len() + 1];
        best[0] = 0.0;
        for node in 1..=candidates.len() {
            let to = position(node);
            let last = to == end;
            let penalty = candidates[node - 1].1;
            let mut tried = 0;
            for before in (0..node).rev() {
                tried += 1;
                match self.cost(position(before), to, last) {
                    Some(cost) => {
                        let total = best[before] + cost + penalty * penalty;
                        if total < best[node] {
                            best[node] = total;
                            from[node] = before as u32;
                        }
                    }
                    None => break,
                }
                if tried > 4000 {
                    break;
                }
            }
            if !best[node].is_finite() {
                // Nothing fits: a single unit wider than the line stands alone.
                best[node] = best[node - 1] + 1.0e9;
                from[node] = node as u32 - 1;
            }
        }
        let mut ends = Vec::new();
        let mut node = candidates.len();
        while node > 0 {
            ends.push(position(node));
            node = from[node] as usize;
        }
        ends.reverse();
        ends
    }

    /// As much on every line as fits.
    fn break_greedy(&self, start: usize, end: usize) -> Vec<usize> {
        let candidates = self.candidates(start, end);
        let mut ends = Vec::new();
        let mut from = start;
        let mut fitting: Option<usize> = None;
        for (to, _) in candidates {
            let to = to as usize;
            if self.width(from, to) > self.room(from) + 0.01 {
                let at = fitting.unwrap_or(to);
                ends.push(at);
                from = at;
                fitting = (to > at).then_some(to);
            } else {
                fitting = Some(to);
            }
        }
        if ends.last() != Some(&end) {
            ends.push(end);
        }
        ends
    }

    /// The order the units `from..to` are drawn in from the left.
    fn visual_order(&self, from: usize, to: usize) -> Vec<usize> {
        let mut order: Vec<usize> = (from..to).collect();
        if !self.bidi {
            return order;
        }
        let level = |index: usize| self.units[index].level;
        let highest = order.iter().map(|i| level(*i)).max().unwrap_or(0);
        let lowest_odd = order.iter().map(|i| level(*i)).filter(|l| l % 2 == 1).min().unwrap_or(u8::MAX);
        if lowest_odd == u8::MAX {
            return order;
        }
        for at_least in (lowest_odd..=highest).rev() {
            let mut index = 0;
            while index < order.len() {
                if level(order[index]) >= at_least {
                    let mut stop = index;
                    while stop < order.len() && level(order[stop]) >= at_least {
                        stop += 1;
                    }
                    order[index..stop].reverse();
                    index = stop;
                } else {
                    index += 1;
                }
            }
        }
        order
    }

    /// Sets the line `from..to`.
    fn fill(&self, from: usize, to: usize, last: bool) -> Line {
        let spec = self.spec;
        let end = self.visible_end(from, to);
        let room = self.room(from);
        let width = self.width(from, to);
        let slack = room - width;
        let mut flow = spec.flow;
        if self.rtl {
            flow = match flow {
                Flow::Start => Flow::End,
                Flow::End => Flow::Start,
                other => other,
            };
        }
        let (mut per_space, mut per_gap) = (0.0, 0.0);
        let mut offset = 0.0;
        if flow == Flow::Justified && (!last || slack < 0.0) {
            let (space, gap, _, fits) = self.stretch(from, to, slack);
            if fits || slack > 0.0 {
                (per_space, per_gap) = (space, gap);
            }
            if !fits && self.rtl {
                let spaces = (self.spaces[end] - self.spaces[from]) as f32;
                let gaps = if end >= from + 2 { (self.gaps[end - 1] - self.gaps[from]) as f32 } else { 0.0 };
                offset = (slack - per_space * spaces - per_gap * gaps).max(0.0);
            }
        } else if flow == Flow::Justified && self.rtl {
            offset = slack.max(0.0);
        }
        match flow {
            Flow::Center => offset = (slack / 2.0).max(0.0),
            Flow::End => offset = slack.max(0.0),
            _ => {}
        }
        let indent = if from == 0 { spec.indent } else { 0.0 };
        let line_left = spec.left + if self.rtl { 0.0 } else { indent };
        let mut x = line_left + offset - self.trim_start(from);
        let limit = spec.left + spec.width;

        let mut line = Line {
            start: self.units[from].start,
            end: self.units[to - 1].end,
            height: spec.line_height,
            baseline: spec.baseline,
            clusters: Vec::with_capacity(to - from),
            ..Line::default()
        };
        let mut run_key: Option<(Font, u32, bool)> = None;
        let mut stroke_key: [Option<(u32, f32)>; 2] = [None, None];
        let mut link_key: Option<(u32, f32)> = None;
        for index in self.visual_order(from, end) {
            let unit = &self.units[index];
            let run = &self.runs[unit.run as usize];
            let piece = &self.pieces[run.piece as usize];
            let mut advance = unit.width;
            if index + 1 == end {
                advance -= unit.trim_end;
            } else {
                if unit.flags & STRETCH != 0 {
                    advance += per_space;
                } else if per_gap != 0.0 && self.gaps[index + 1] > self.gaps[index] {
                    advance += per_gap;
                }
            }
            let x0 = x;
            let x1 = x + advance;
            if unit.flags & PICTURE != 0 {
                if let Some((picture, width, height, above)) = piece.picture {
                    line.pictures.push(InlinePicture { picture, x: x0, above, width, height });
                }
            } else if unit.glyphs.1 > unit.glyphs.0 {
                let key = (run.font, unit.run, piece.link.is_some());
                if run_key != Some(key) {
                    line.runs.push(GlyphRun { font: run.font, size: run.size, link: piece.link.is_some(), glyphs: Vec::new() });
                    run_key = Some(key);
                }
                let bolder = if run.font.embolden { run.size * EMBOLDEN / 2.0 } else { 0.0 };
                if let Some(glyphs) = line.runs.last_mut() {
                    for glyph in &self.glyphs[unit.glyphs.0 as usize..unit.glyphs.1 as usize] {
                        glyphs.glyphs.push(Glyph { id: glyph.id, x: x0 + glyph.x + unit.shift + bolder, rise: piece.rise + glyph.y });
                    }
                }
            }
            // The white of an opening bracket that was given up at the start of the line is
            // not part of what the text covers.
            let shown = x0.max(spec.left);
            line.clusters.push(Cluster { start: unit.start, end: unit.end, x0: shown, x1: x1.max(shown) });
            for (slot, mark) in [piece.underline, piece.strike].into_iter().enumerate() {
                match mark {
                    Some((below, thickness)) => {
                        let continues = stroke_key[slot].is_some_and(|(piece, at)| piece == run.piece && (at - x0).abs() < 0.01);
                        if continues && let Some(stroke) = line.strokes.iter_mut().rev().find(|s| (s.below - (below - piece.rise)).abs() < 1e-4 && (s.x1 - x0).abs() < 0.01) {
                            stroke.x1 = x1;
                        } else {
                            line.strokes.push(Stroke { x0, x1, below: below - piece.rise, thickness, link: piece.link.is_some() });
                        }
                        stroke_key[slot] = Some((run.piece, x1));
                    }
                    None => stroke_key[slot] = None,
                }
            }
            match piece.link {
                Some(span) => {
                    if link_key.is_some_and(|(s, at)| s == span && (at - x0).abs() < 0.01)
                        && let Some(link) = line.links.last_mut()
                    {
                        link.x1 = x1;
                    } else {
                        line.links.push(LinkSpan { x0, x1, span });
                    }
                    link_key = Some((span, x1));
                }
                None => link_key = None,
            }
            x = x1;
        }
        if end == to
            && end > from
            && let Some((glyph, _)) = self.hyphen(to)
        {
            let unit = &self.units[to - 1];
            let run = &self.runs[unit.run as usize];
            let piece = &self.pieces[run.piece as usize];
            line.runs.push(GlyphRun {
                font: run.font,
                size: run.size,
                link: piece.link.is_some(),
                glyphs: vec![Glyph { id: glyph, x, rise: piece.rise }],
            });
        }
        // The blanks the line ends in take no room, and nothing reaches past the line.
        let stop = if self.bidi { limit } else { x.min(limit).max(line_left) };
        for unit in &self.units[end..to] {
            line.clusters.push(Cluster { start: unit.start, end: unit.end, x0: stop, x1: stop });
        }
        if self.bidi {
            line.clusters.sort_by_key(|cluster| cluster.start);
        }
        line
    }
}
