//! HTML as books hold it, turned into the blocks of the model. The tags are followed as they
//! come, with a stack of what is open; nothing here recurses, and nothing trusts the nesting.

use std::rc::Rc;

use crate::css::{Element, Props, Sheet, cascade};
use crate::inline::Line;
use crate::markup::{Kind, MAX_DEPTH, Tag, Token, is_space, tokens, unescape};
use crate::model::{Align, Block, BlockKind, Script, Span, Target};

/// What the reader of a format knows and the reader of HTML asks for.
pub(crate) trait Host {
    /// Where an `a` leads.
    fn link(&mut self, tag: &Tag<'_>) -> Option<Target>;
    /// The picture an `img` or an SVG `image` names.
    fn picture(&mut self, tag: &Tag<'_>) -> Option<usize>;
    /// The style sheet a `link` names.
    fn stylesheet(&mut self, href: &str) -> Option<Rc<Sheet>>;
    /// A drawing written into the page, as a picture of its own.
    fn drawing(&mut self, svg: &str) -> Option<usize>;
}

struct List {
    ordered: bool,
    next: i64,
    numbering: char,
    unmarked: bool,
}

struct Frame {
    tag: String,
    id: String,
    class: String,
    /// The style text has here, as a span without text.
    style: Span,
    align: Align,
    indent: u8,
    quote: bool,
    pre: bool,
    hidden: bool,
    heading: u8,
    svg: bool,
    /// `align` names a side of the page, not the start or the end of the line.
    by_side: bool,
    /// Within a cell of a table row that is set as one paragraph.
    in_row: bool,
    /// Ends a paragraph where it starts and where it ends.
    block: bool,
    /// A block within a table row: it only parts words.
    soft: bool,
    list: Option<List>,
    is_item: bool,
    marker: Option<String>,
    break_after: bool,
    quoted: bool,
    simple_row: bool,
    cells: u32,
}

/// Whether the text is written from right to left, as its first letter tells.
fn starts_from_the_right(block: &Block) -> bool {
    let first = block.spans.iter().flat_map(|span| span.text.chars()).find(|c| c.is_alphabetic());
    first.is_some_and(|c| matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF))
}

impl Frame {
    fn root() -> Self {
        Self {
            tag: String::new(),
            id: String::new(),
            class: String::new(),
            style: Span::default(),
            align: Align::Auto,
            by_side: false,
            indent: 0,
            quote: false,
            pre: false,
            hidden: false,
            heading: 0,
            svg: false,
            in_row: false,
            block: false,
            soft: false,
            list: None,
            is_item: false,
            marker: None,
            break_after: false,
            quoted: false,
            simple_row: false,
            cells: 0,
        }
    }

    fn child(&self, tag: &Tag<'_>) -> Self {
        Self {
            tag: tag.name.to_string(),
            id: tag.attr("id").unwrap_or("").to_string(),
            class: tag.attr("class").unwrap_or("").to_string(),
            style: self.style.clone(),
            align: self.align,
            by_side: self.by_side,
            indent: self.indent,
            quote: self.quote,
            pre: self.pre,
            hidden: self.hidden,
            heading: self.heading,
            svg: self.svg,
            in_row: self.in_row,
            ..Self::root()
        }
    }
}

struct Open {
    block: Block,
    line: Line,
    pre: bool,
    /// The block stands at a side of the page: see [`Frame::by_side`].
    by_side: bool,
    /// The list item whose marker this block takes, by its place in the stack.
    item: Option<usize>,
}

struct Cx<'h> {
    host: &'h mut dyn Host,
    stack: Vec<Frame>,
    /// Elements opened beyond the depth that is followed.
    overflow: usize,
    open: Option<Open>,
    out: Vec<Block>,
    /// The anchors that wait for the block they belong to.
    pending: Vec<String>,
    sheets: Vec<Rc<Sheet>>,
}

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "br" | "hr" | "img" | "image" | "meta" | "link" | "base" | "col" | "wbr" | "input" | "param" | "source" | "track" | "area" | "embed" | "basefont" | "frame" | "mbp:pagebreak"
    )
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "html" | "body" | "div" | "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "ul" | "ol" | "menu" | "dir" | "li" | "dl" | "dt" | "dd" | "pre" | "listing"
            | "xmp" | "plaintext" | "center" | "address" | "table" | "thead" | "tbody" | "tfoot" | "tr" | "td" | "th" | "caption" | "section" | "article" | "aside" | "header"
            | "footer" | "nav" | "main" | "form" | "fieldset" | "legend" | "details" | "summary" | "hgroup" | "figure" | "figcaption" | "noscript" | "mbp:section"
            | "mbp:frameset" | "mbp:slave-frame"
    )
}

fn heading_level(name: &str) -> u8 {
    match name.as_bytes() {
        [b'h', digit @ b'1'..=b'6'] => digit - b'0',
        _ => 0,
    }
}

fn bullet(level: usize) -> &'static str {
    match level {
        0 | 1 => "•",
        2 => "◦",
        _ => "▪",
    }
}

fn roman(mut number: i64) -> String {
    if !(1..4000).contains(&number) {
        return number.to_string();
    }
    let mut out = String::new();
    for (value, letters) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while number >= value {
            out.push_str(letters);
            number -= value;
        }
    }
    out
}

fn letters(mut number: i64) -> String {
    if number < 1 {
        return number.to_string();
    }
    let mut out = Vec::new();
    while number > 0 && out.len() < 8 {
        number -= 1;
        out.push(b'a' + (number % 26) as u8);
        number /= 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

fn numbered(number: i64, numbering: char) -> String {
    match numbering {
        'a' => letters(number),
        'A' => letters(number).to_uppercase(),
        'i' => roman(number),
        'I' => roman(number).to_uppercase(),
        _ => number.to_string(),
    }
}

/// Whether the table row that opens at `at` is short enough to be set as one paragraph.
fn row_is_simple(toks: &[Token<'_>], at: usize) -> bool {
    let mut cells = 0;
    let mut text = 0;
    for token in toks[at + 1..].iter().take(2000) {
        match &token.kind {
            Kind::Open(tag) => match tag.name.as_ref() {
                "td" | "th" => cells += 1,
                "tr" => return cells >= 1,
                "table" | "ul" | "ol" | "dl" | "pre" | "blockquote" | "hr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => return false,
                _ => {}
            },
            Kind::Close(name) if name == "tr" || name == "table" => return cells >= 1,
            Kind::Text(part) | Kind::Raw(part) => {
                text += part.len();
                if text > 600 {
                    return false;
                }
            }
            _ => {}
        }
    }
    false
}

/// The blocks of a page of HTML. `places` are names for places in the source, by their byte
/// offset and in rising order: each becomes an anchor of the block that is open there or that
/// follows.
pub(crate) fn convert(source: &str, host: &mut dyn Host, places: &[(usize, String)]) -> Vec<Block> {
    let toks = tokens(source, true);
    let mut cx = Cx { host, stack: vec![Frame::root()], overflow: 0, open: None, out: Vec::new(), pending: Vec::new(), sheets: Vec::new() };
    let mut next_place = 0;
    let mut at = 0;
    while at < toks.len() {
        let token = &toks[at];
        while next_place < places.len() && places[next_place].0 < token.end {
            cx.pending.push(places[next_place].1.clone());
            next_place += 1;
        }
        match &token.kind {
            Kind::Open(tag) => {
                if let Some(skip) = cx.open(tag, at, &toks, source) {
                    at = skip;
                    continue;
                }
            }
            Kind::Close(name) => cx.close(name),
            Kind::Text(text) => cx.text(&unescape(text)),
            Kind::Raw(text) => cx.text(text),
        }
        at += 1;
    }
    for place in &places[next_place..] {
        cx.pending.push(place.1.clone());
    }
    cx.finish()
}

impl Cx<'_> {
    fn top(&self) -> &Frame {
        // The root frame is never taken off.
        self.stack.last().expect("the stack holds its root")
    }

    fn open(&mut self, tag: &Tag<'_>, at: usize, toks: &[Token<'_>], source: &str) -> Option<usize> {
        let name = tag.name.as_ref();
        let block = is_block(name);
        let cell = name == "td" || name == "th";
        let mut ids: Vec<String> = Vec::new();
        if let Some(id) = tag.attr("id").filter(|id| !id.is_empty()) {
            ids.push(id.to_string());
        }
        if name == "a"
            && let Some(id) = tag.attr("name").filter(|id| !id.is_empty())
            && tag.attr("id") != Some(id)
        {
            ids.push(id.to_string());
        }
        // The name of a block is the name of what it starts, not of what stood before it.
        if !block && name != "hr" {
            self.pending.append(&mut ids);
        }
        let hidden = self.top().hidden;
        match name {
            "link" => {
                let rel = tag.attr("rel").unwrap_or("").to_ascii_lowercase();
                if rel.split_ascii_whitespace().any(|word| word == "stylesheet")
                    && !rel.contains("alternate")
                    && let Some(href) = tag.attr("href")
                    && let Some(sheet) = self.host.stylesheet(href)
                    && !sheet.is_empty()
                {
                    self.sheets.push(sheet);
                }
                return None;
            }
            "br" => {
                self.line_break();
                return None;
            }
            "hr" => {
                if !hidden {
                    self.flush();
                    self.pending.append(&mut ids);
                    let anchors = std::mem::take(&mut self.pending);
                    self.out.push(Block { kind: BlockKind::Rule, anchors, ..Block::default() });
                }
                return None;
            }
            "mbp:pagebreak" => {
                if !hidden {
                    self.page_break();
                }
                return None;
            }
            "img" | "image" => {
                self.picture(tag);
                return None;
            }
            "style" => {
                if let Some(Token { kind: Kind::Raw(css) | Kind::Text(css), .. }) = toks.get(at + 1) {
                    let sheet = Sheet::parse(css, &mut |_| None);
                    if !sheet.is_empty() {
                        self.sheets.push(Rc::new(sheet));
                    }
                }
            }
            _ if is_void(name) => return None,
            _ => {}
        }

        // What HTML closes without being told.
        match name {
            "li" => self.close_open(&["li"], &["ul", "ol", "menu", "dir", "table"]),
            "dt" | "dd" => self.close_open(&["dt", "dd"], &["dl", "table"]),
            "tr" => self.close_open(&["tr"], &["table"]),
            "td" | "th" => self.close_open(&["td", "th"], &["tr", "table"]),
            _ => {}
        }
        if block
            && !self.top().in_row
            && let Some(index) = self.stack.iter().rposition(|frame| frame.block)
            && index > 0
            && self.stack[index].tag == "p"
        {
            self.pop_to(index);
        }

        let mut frame = self.top().child(tag);
        match name {
            "b" | "strong" => frame.style.bold = true,
            "i" | "em" | "cite" | "dfn" | "var" | "address" => frame.style.italic = true,
            "u" | "ins" => frame.style.underline = true,
            "s" | "del" | "strike" => frame.style.strike = true,
            "code" | "tt" | "kbd" | "samp" => frame.style.code = true,
            "sup" => frame.style.script = Script::Superscript,
            "sub" => frame.style.script = Script::Subscript,
            "th" => frame.style.bold = true,
            "a" => {
                if tag.attr_local("href").is_some() || tag.attr("filepos").is_some() {
                    frame.style.link = self.host.link(tag);
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => frame.heading = heading_level(name),
            "blockquote" => {
                frame.quote = true;
                frame.indent = frame.indent.saturating_add(1).min(12);
            }
            "ul" | "ol" | "menu" | "dir" => {
                frame.indent = frame.indent.saturating_add(1).min(12);
                let start = tag.attr("start").and_then(|start| start.trim().parse::<i64>().ok()).unwrap_or(1);
                let numbering = tag.attr("type").and_then(|kind| kind.chars().next()).unwrap_or('1');
                frame.list = Some(List { ordered: name == "ol", next: start, numbering, unmarked: false });
            }
            "li" => frame.is_item = true,
            "dd" => frame.indent = frame.indent.saturating_add(1).min(12),
            "pre" | "listing" | "xmp" | "plaintext" => frame.pre = true,
            "center" => frame.align = Align::Center,
            "head" | "script" | "style" | "title" | "template" | "rt" | "rp" | "select" | "object" | "iframe" | "audio" | "video" | "canvas" | "applet" | "map" | "datalist" | "guide"
            | "textarea" => frame.hidden = true,
            "q" => frame.quoted = true,
            // Of an EPUB's `switch` only the default is for a reader that knows none of the
            // languages its cases are in.
            "case" | "epub:case" | "ops:case" if self.stack.iter().any(|frame| frame.tag.ends_with("switch")) => frame.hidden = true,
            _ => {}
        }
        if tag.attr("hidden").is_some() || tag.attr("epub:type").is_some_and(|kind| kind.contains("pagebreak")) || tag.attr("role") == Some("doc-pagebreak") {
            frame.hidden = true;
        }
        if block && let Some(align) = tag.attr("align") {
            frame.by_side = true;
            match align.trim().to_ascii_lowercase().as_str() {
                "center" | "middle" => frame.align = Align::Center,
                "right" => frame.align = Align::End,
                "left" => frame.align = Align::Start,
                "justify" => frame.align = Align::Auto,
                _ => {}
            }
        }

        let mut props = Props::default();
        if !self.sheets.is_empty() {
            let mut path: Vec<Element<'_>> = self.stack[1..].iter().map(|frame| Element { tag: &frame.tag, id: &frame.id, class: &frame.class }).collect();
            path.push(Element { tag: name, id: &frame.id, class: &frame.class });
            cascade(&self.sheets, &path, &mut props);
        }
        if let Some(style) = tag.attr("style") {
            props.merge(&Props::parse(style));
        }
        if props.hidden == Some(true) {
            frame.hidden = true;
        }
        if let Some(align) = props.align {
            frame.align = align;
            frame.by_side = props.by_side == Some(true);
        }
        if let Some(bold) = props.bold {
            frame.style.bold = bold;
        }
        if let Some(italic) = props.italic {
            frame.style.italic = italic;
        }
        if let Some(underline) = props.underline {
            frame.style.underline = underline;
        }
        if let Some(strike) = props.strike {
            frame.style.strike = strike;
        }
        if let Some(script) = props.script {
            frame.style.script = script;
        }
        if props.mono == Some(true) {
            frame.style.code = true;
        }
        if let Some(pre) = props.pre {
            frame.pre = pre;
        }
        if let Some(list) = &mut frame.list {
            list.unmarked = props.no_marker == Some(true);
        }
        if frame.is_item {
            let level = self.stack.iter().filter(|frame| frame.list.is_some()).count();
            match self.stack.iter_mut().rev().find_map(|frame| frame.list.as_mut()) {
                Some(list) => {
                    let marker = if list.ordered {
                        let number = tag.attr("value").and_then(|value| value.trim().parse::<i64>().ok()).unwrap_or(list.next);
                        list.next = number.saturating_add(1);
                        format!("{}.", numbered(number, list.numbering))
                    } else {
                        bullet(level).to_string()
                    };
                    if !list.unmarked && props.no_marker != Some(true) {
                        frame.marker = Some(marker);
                    }
                }
                None => {
                    frame.indent = frame.indent.saturating_add(1).min(12);
                    frame.marker = Some(bullet(1).to_string());
                }
            }
        }

        if name == "svg" && !frame.hidden {
            if tag.empty {
                return None;
            }
            // A drawing without pictures in it is a picture itself; one with pictures stands
            // for them.
            let mut depth = 1;
            let mut has_image = false;
            let mut draws = false;
            let mut close = None;
            for (index, token) in toks.iter().enumerate().skip(at + 1).take(20_000) {
                match &token.kind {
                    Kind::Open(inner) if inner.name == "svg" && !inner.empty => depth += 1,
                    Kind::Open(inner) if inner.name == "image" => has_image = true,
                    Kind::Open(inner) => draws |= !matches!(inner.name.as_ref(), "svg" | "g" | "defs" | "title" | "desc" | "metadata" | "style"),
                    Kind::Close(inner) if inner == "svg" => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(index);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(close) = close
                && !has_image
            {
                // One with nothing in it, as converters leave of a cover, would be an empty page.
                if draws && let Some(index) = self.host.drawing(&source[toks[at].start..toks[close].end]) {
                    self.put_picture(index, "");
                }
                return Some(close + 1);
            }
            frame.svg = true;
        }

        if block {
            if self.top().in_row && name != "tr" && !cell {
                frame.soft = true;
                self.soft_space();
            } else if cell && let Some(row) = self.simple_row() {
                if self.stack[row].cells > 0 && self.open.as_ref().is_some_and(|open| open.line.ink) {
                    let style = Span::default();
                    if let Some(open) = &mut self.open {
                        open.line.push(" │ ", &style);
                    }
                }
                self.stack[row].cells += 1;
                frame.in_row = true;
            } else {
                frame.block = true;
                self.flush();
                if props.break_before == Some(true) && !frame.hidden {
                    self.page_break();
                }
                frame.break_after = props.break_after == Some(true) && !frame.hidden;
                if name == "tr" {
                    frame.simple_row = row_is_simple(toks, at);
                }
            }
        }
        self.pending.append(&mut ids);

        if self.stack.len() >= MAX_DEPTH {
            if !tag.empty {
                self.overflow += 1;
            }
            return None;
        }
        let quoted = frame.quoted;
        self.stack.push(frame);
        if quoted {
            self.text("“");
        }
        if tag.empty {
            self.pop_to(self.stack.len() - 1);
        }
        None
    }

    /// The table row that is open, where it is set as one paragraph.
    fn simple_row(&self) -> Option<usize> {
        let row = self.stack.iter().rposition(|frame| frame.tag == "tr" || frame.tag == "table")?;
        (self.stack[row].tag == "tr" && self.stack[row].simple_row).then_some(row)
    }

    /// Closes the nearest open element of one of `names`, unless one of `barriers` is nearer.
    fn close_open(&mut self, names: &[&str], barriers: &[&str]) {
        for index in (1..self.stack.len()).rev() {
            let tag = self.stack[index].tag.as_str();
            if names.contains(&tag) {
                self.pop_to(index);
                return;
            }
            if barriers.contains(&tag) {
                return;
            }
        }
    }

    fn close(&mut self, name: &str) {
        if is_void(name) {
            return;
        }
        if self.overflow > 0 {
            self.overflow -= 1;
            return;
        }
        if let Some(index) = self.stack.iter().rposition(|frame| frame.tag == name)
            && index > 0
        {
            self.pop_to(index);
        }
    }

    /// Takes the frames from `index` up off the stack, ending what each of them holds.
    fn pop_to(&mut self, index: usize) {
        while self.stack.len() > index.max(1) {
            if self.top().quoted {
                self.text("”");
            }
            let (soft, block, break_after) = {
                let frame = self.top();
                (frame.soft, frame.block, frame.break_after)
            };
            if soft {
                self.soft_space();
            } else if block {
                self.flush();
                if break_after {
                    self.page_break();
                }
            }
            self.stack.pop();
        }
    }

    fn ensure_block(&mut self) {
        if self.open.is_some() {
            return;
        }
        let top = self.top();
        let kind = if top.pre {
            BlockKind::Preformatted
        } else if top.heading > 0 {
            BlockKind::Heading(top.heading)
        } else {
            BlockKind::Paragraph
        };
        let block = Block { kind, align: top.align, indent: top.indent, quote: top.quote, ..Block::default() };
        let item = self.stack.iter().rposition(|frame| frame.is_item);
        self.open = Some(Open { block, line: Line::default(), pre: top.pre, by_side: top.by_side, item });
    }

    fn text(&mut self, text: &str) {
        let top = self.top();
        if top.hidden || top.svg || text.is_empty() {
            return;
        }
        if top.pre {
            self.ensure_block();
            let Self { stack, open, .. } = self;
            if let (Some(open), Some(top)) = (open, stack.last()) {
                let text = if open.line.spans.is_empty() { text.strip_prefix("\r\n").or(text.strip_prefix('\n')).unwrap_or(text) } else { text };
                open.line.verbatim(text, &top.style);
            }
            return;
        }
        if self.open.is_none() && text.chars().all(is_space) {
            return;
        }
        self.ensure_block();
        let Self { stack, open, .. } = self;
        if let (Some(open), Some(top)) = (open, stack.last()) {
            if open.pre {
                open.line.verbatim(text, &top.style);
            } else {
                open.line.push(text, &top.style);
            }
        }
    }

    fn soft_space(&mut self) {
        if let Some(open) = &mut self.open {
            open.line.soft_space();
        }
    }

    fn line_break(&mut self) {
        let top = self.top();
        if top.hidden || top.svg {
            return;
        }
        if top.pre {
            self.ensure_block();
            let Self { stack, open, .. } = self;
            if let (Some(open), Some(top)) = (open, stack.last()) {
                open.line.verbatim("\n", &top.style);
            }
        } else if top.heading > 0 || top.in_row {
            self.soft_space();
        } else {
            self.flush();
        }
    }

    fn put_picture(&mut self, index: usize, alt: &str) {
        self.ensure_block();
        let Self { stack, open, .. } = self;
        if let (Some(open), Some(top)) = (open, stack.last()) {
            open.line.picture(index, alt, &top.style);
        }
    }

    fn picture(&mut self, tag: &Tag<'_>) {
        if self.top().hidden {
            return;
        }
        let alt = tag.attr("alt").unwrap_or("");
        match self.host.picture(tag) {
            Some(index) => self.put_picture(index, alt),
            None if !self.top().svg => self.text(alt),
            None => {}
        }
    }

    /// Ends the block that is open: it joins the others if there is something to see in it.
    fn flush(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        if !open.line.ink {
            return;
        }
        let mut block = open.block;
        match open.line.lone_picture().filter(|_| !open.pre) {
            Some(picture) => block.kind = BlockKind::Picture(picture),
            None => block.spans = open.line.finish(open.pre),
        }
        if open.by_side && starts_from_the_right(&block) {
            block.align = match block.align {
                Align::Start => Align::End,
                Align::End => Align::Start,
                other => other,
            };
        }
        if let Some(frame) = open.item.and_then(|item| self.stack.get_mut(item))
            && frame.is_item
            && let Some(marker) = frame.marker.take()
        {
            block.marker = marker;
        }
        block.anchors = std::mem::take(&mut self.pending);
        self.out.push(block);
    }

    fn page_break(&mut self) {
        self.flush();
        if self.out.last().is_some_and(|last| last.kind != BlockKind::PageBreak) {
            self.out.push(Block { kind: BlockKind::PageBreak, ..Block::default() });
        }
    }

    fn finish(mut self) -> Vec<Block> {
        self.pop_to(1);
        self.flush();
        while self.out.last().is_some_and(|last| last.kind == BlockKind::PageBreak) {
            self.out.pop();
        }
        if let Some(last) = self.out.last_mut() {
            last.anchors.append(&mut self.pending);
        }
        self.out
    }
}
