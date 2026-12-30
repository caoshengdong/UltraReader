//! Documents of word processors, DOCX and ODT. They are read as the HTML they amount to: what
//! is a heading, a list, a note or a picture stays one, and how large its letters were does not.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::css::Sheet;
use crate::encoding::decode_markup;
use crate::epub::outside_link;
use crate::finish::outline_from_headings;
use crate::html::{self, Host};
use crate::markup::{Doc, El, Part, Tag, collapse, local_name};
use crate::model::{Book, Kind, Section, Target};
use crate::pictures::Store;
use crate::source::Source;
use crate::zip::{Archive, folder_of, join_path};
use crate::Error;

/// Elements in one another deeper than this are passed over: no writer needs as many.
const DEEPEST: usize = 100;

struct Office {
    store: Store,
}

impl Host for Office {
    fn link(&mut self, tag: &Tag<'_>) -> Option<Target> {
        let href = tag.attr("href")?.trim();
        match href.strip_prefix('#') {
            Some(anchor) => Some(Target::Place { section: 0, anchor: anchor.to_owned() }),
            None => outside_link(href),
        }
    }

    /// The writers below name a picture by its entry in the archive.
    fn picture(&mut self, tag: &Tag<'_>) -> Option<usize> {
        Some(self.store.entry(tag.attr("src")?.parse().ok()?))
    }

    fn stylesheet(&mut self, _: &str) -> Option<Rc<Sheet>> {
        None
    }

    fn drawing(&mut self, _: &str) -> Option<usize> {
        None
    }
}

fn escape(text: &str, html: &mut String) {
    for letter in text.chars() {
        match letter {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            // What a tab reaches is not known here: it only parts words.
            '\t' => html.push_str("&#160; "),
            _ => html.push(letter),
        }
    }
}

fn read(archive: &Archive, name: &str) -> Option<String> {
    archive.find(name).and_then(|entry| archive.read(entry, false).ok()).map(|bytes| decode_markup(&bytes))
}

/// The value of an attribute with whatever prefix the file has for it.
fn value<'d>(element: &El<'d, '_>, name: &str) -> &'d str {
    element.attr_local(name).unwrap_or("")
}

fn child<'d, 'a>(element: &El<'d, 'a>, name: &str) -> Option<El<'d, 'a>> {
    element.children().find(|child| local_name(child.name()) == name)
}

fn all<'d, 'a>(element: &El<'d, 'a>, name: &str, found: &mut Vec<El<'d, 'a>>, depth: usize) {
    for child in element.children() {
        if local_name(child.name()) == name {
            found.push(child);
        }
        if depth < DEEPEST {
            all(&child, name, found, depth + 1);
        }
    }
}

/// As [`all`], but none that lies in another one.
fn outermost<'d, 'a>(element: &El<'d, 'a>, name: &str, found: &mut Vec<El<'d, 'a>>, depth: usize) {
    for child in element.children() {
        if local_name(child.name()) == name {
            found.push(child);
        } else if depth < DEEPEST {
            outermost(&child, name, found, depth + 1);
        }
    }
}

/// The names of the pictures of a drawing, without those in its text boxes, which come with their text.
fn own_pictures(element: &El<'_, '_>, found: &mut Vec<String>, depth: usize) {
    for child in element.children() {
        match local_name(child.name()) {
            "txbxcontent" => {}
            "blip" => found.push(value(&child, "embed").to_owned()),
            "imagedata" => found.push(value(&child, "id").to_owned()),
            // One drawing in two languages.
            "alternatecontent" => if let Some(choice) = self::child(&child, "choice").or_else(|| self::child(&child, "fallback")).filter(|_| depth < DEEPEST) {
                own_pictures(&choice, found, depth + 1);
            },
            _ if depth < DEEPEST => own_pictures(&child, found, depth + 1),
            _ => {}
        }
    }
}

fn find_all<'d, 'a>(element: &El<'d, 'a>, name: &str) -> Vec<El<'d, 'a>> {
    let mut found = Vec::new();
    all(element, name, &mut found, 0);
    found
}

fn first<'d, 'a>(element: &El<'d, 'a>, name: &str) -> Option<El<'d, 'a>> {
    find_all(element, name).into_iter().next()
}

fn book(html: &str, archive: Arc<Archive>, stem: &str, title: String, author: String, language: String, right_to_left: bool) -> Book {
    let mut office = Office { store: Store::of_archive(archive) };
    let blocks = html::convert(html, &mut office, &[]);
    let mut sections = vec![Section { name: String::new(), blocks }];
    let outline = outline_from_headings(&mut sections, 3);
    let title = if title.trim().is_empty() { stem.to_owned() } else { collapse(&title) };
    Book {
        title, author: collapse(&author), language, kind: Kind::Text, sections, outline, pictures: Arc::new(office.store), cover: None, right_to_left,
    }
}

/// How letters are set, where it matters for reading.
#[derive(Clone, Copy, Default, PartialEq)]
struct Look {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    /// 1 above the line, -1 below it.
    script: i8,
    hidden: bool,
}

impl Look {
    fn tags(self) -> impl DoubleEndedIterator<Item = &'static str> {
        [(self.bold, "b"), (self.italic, "i"), (self.underline, "u"), (self.strike, "s"), (self.script > 0, "sup"), (self.script < 0, "sub")]
            .into_iter().filter_map(|(on, tag)| on.then_some(tag))
    }

    fn open(self, html: &mut String) {
        self.tags().for_each(|tag| { html.push('<'); html.push_str(tag); html.push('>'); });
    }

    fn close(self, html: &mut String) {
        self.tags().rev().for_each(|tag| { html.push_str("</"); html.push_str(tag); html.push('>'); });
    }
}

/// The lists that are open, from the outermost.
#[derive(Default)]
struct Lists {
    open: Vec<bool>,
    /// By list and level, the number of its latest item.
    counts: HashMap<(String, usize), i64>,
}

impl Lists {
    fn close_to(&mut self, depth: usize, html: &mut String) {
        while self.open.len() > depth {
            html.push_str(if self.open.pop() == Some(true) { "</li></ol>" } else { "</li></ul>" });
        }
    }

    /// Begins an item, `level` from 0.
    fn item(&mut self, list: &str, level: usize, ordered: bool, start: i64, html: &mut String) {
        let level = level.min(8);
        self.close_to(level + 1, html);
        let number = self.counts.get(&(list.to_owned(), level)).map_or(start, |count| count + 1);
        self.counts.insert((list.to_owned(), level), number);
        self.counts.retain(|(other, deep), _| other != list || *deep <= level);
        if self.open.len() == level + 1 {
            if self.open.last() == Some(&ordered) {
                // The list may begin anew at another number.
                if ordered { html.push_str(&format!("</li><li value=\"{number}\">")) } else { html.push_str("</li><li>") }
                return;
            }
            self.close_to(level, html);
        }
        while self.open.len() <= level {
            let own = self.open.len() == level;
            let ordered = own && ordered;
            if ordered { html.push_str(&format!("<ol start=\"{number}\"><li>")) } else { html.push_str("<ul><li>") }
            self.open.push(ordered);
        }
    }
}

// ---------------------------------------------------------------- DOCX

#[derive(Clone, Default)]
struct WordStyle {
    name: String,
    /// 1 to 6, or 0.
    heading: u8,
    look: Look,
    list: Option<(String, usize)>,
    align: String,
}

struct Level {
    ordered: bool,
    start: i64,
}

struct Word<'a> {
    archive: &'a Archive,
    styles: HashMap<String, WordStyle>,
    /// By list and level.
    levels: HashMap<(String, usize), Level>,
    /// The part that is read, and where its relations lead: the target, and whether it is outside.
    folder: String,
    relations: HashMap<String, (String, bool)>,
    lists: Lists,
    /// The notes in the order they are referred to: `f3` or `e3`, and the letters they are called by.
    notes: Vec<String>,
    /// The headings are an outline of their own: a table of contents with page numbers is of no use.
    skip_contents: bool,
    html: String,
}

fn relations(archive: &Archive, part: &str) -> HashMap<String, (String, bool)> {
    let folder = folder_of(part);
    let file = part.rsplit('/').next().unwrap_or(part);
    let Some(text) = read(archive, &join_path(folder, &format!("_rels/{file}.rels"))) else { return HashMap::new() };
    let doc = Doc::parse(&text);
    find_all(&doc.root(), "relationship").iter()
        .map(|relation| (value(relation, "id").to_owned(), (value(relation, "target").to_owned(), value(relation, "targetmode").eq_ignore_ascii_case("external")))).collect()
}

/// Whether a property that is there is on: `<w:b/>`, and not `<w:b w:val="0"/>`.
fn on(properties: &El<'_, '_>, name: &str) -> Option<bool> {
    child(properties, name).map(|property| !matches!(value(&property, "val"), "0" | "false" | "off" | "none"))
}

fn word_look(properties: &El<'_, '_>, before: Look) -> Look {
    let script = child(properties, "vertalign").map(|property| match value(&property, "val") {
        "superscript" => 1,
        "subscript" => -1,
        _ => 0,
    });
    Look {
        bold: on(properties, "b").unwrap_or(before.bold),
        italic: on(properties, "i").unwrap_or(before.italic),
        underline: on(properties, "u").unwrap_or(before.underline),
        strike: on(properties, "strike").unwrap_or(before.strike),
        script: script.unwrap_or(before.script),
        hidden: on(properties, "vanish").unwrap_or(before.hidden),
    }
}

fn list_of(properties: &El<'_, '_>) -> Option<(String, usize)> {
    let list = child(properties, "numpr")?;
    let level = child(&list, "ilvl").and_then(|level| value(&level, "val").parse().ok()).unwrap_or(0);
    Some((child(&list, "numid").map(|id| value(&id, "val").to_owned()).unwrap_or_default(), level))
}

fn word_styles(archive: &Archive) -> HashMap<String, WordStyle> {
    let Some(text) = read(archive, "word/styles.xml") else { return HashMap::new() };
    let doc = Doc::parse(&text);
    let elements: HashMap<&str, El<'_, '_>> = find_all(&doc.root(), "style").into_iter().map(|style| (value(&style, "styleid"), style)).collect();
    let mut styles = HashMap::new();
    for (id, element) in &elements {
        // From the style that it is based on at last to itself.
        let mut line = vec![*element];
        while let Some(base) = child(&line[line.len() - 1], "basedon").and_then(|base| elements.get(value(&base, "val"))) {
            if line.len() > 20 {
                break;
            }
            line.push(*base);
        }
        let mut style = WordStyle::default();
        for element in line.iter().rev() {
            style.name = child(element, "name").map(|name| value(&name, "val").to_lowercase()).unwrap_or_default();
            if let Some(level) = style.name.strip_prefix("heading ").and_then(|level| level.trim().parse::<u8>().ok()) {
                style.heading = level.clamp(1, 6);
            }
            if let Some(properties) = child(element, "rpr") {
                style.look = word_look(&properties, style.look);
            }
            if let Some(properties) = child(element, "ppr") {
                if let Some(level) = child(&properties, "outlinelvl").and_then(|level| value(&level, "val").parse::<u8>().ok()) {
                    style.heading = if level < 6 { level + 1 } else { 0 };
                }
                style.list = list_of(&properties).or(style.list);
                style.align = child(&properties, "jc").map(|align| value(&align, "val").to_owned()).unwrap_or(style.align);
            }
        }
        // What is based on the title, such as the author below it, is none.
        if style.name == "title" {
            style.heading = 1;
        }
        styles.insert((*id).to_owned(), style);
    }
    styles
}

/// Lists have no more levels than these.
const LEVELS: usize = 9;

fn word_levels(archive: &Archive) -> HashMap<(String, usize), Level> {
    let Some(text) = read(archive, "word/numbering.xml") else { return HashMap::new() };
    let doc = Doc::parse(&text);
    let kinds: HashMap<&str, El<'_, '_>> = find_all(&doc.root(), "abstractnum").into_iter().map(|kind| (value(&kind, "abstractnumid"), kind)).collect();
    let mut levels = HashMap::new();
    for list in find_all(&doc.root(), "num") {
        let id = value(&list, "numid");
        let Some(kind) = child(&list, "abstractnumid").and_then(|kind| kinds.get(value(&kind, "val"))) else { continue };
        let own = list.children().filter(|own| local_name(own.name()) == "lvloverride").collect::<Vec<_>>();
        for level in kind.children().filter(|level| local_name(level.name()) == "lvl").take(LEVELS) {
            let deep = value(&level, "ilvl").parse().unwrap_or(0);
            if deep >= LEVELS {
                continue;
            }
            let number = |element: &El<'_, '_>, name: &str| child(element, name).and_then(|start| value(&start, "val").parse().ok());
            let start = own.iter().filter(|own| value(own, "ilvl").parse() == Ok(deep)).find_map(|own| number(own, "startoverride"))
                .or_else(|| number(&level, "start")).unwrap_or(1);
            let ordered = !matches!(child(&level, "numfmt").map(|format| value(&format, "val").to_owned()).as_deref(), Some("bullet" | "none") | None);
            levels.insert((id.to_owned(), deep), Level { ordered, start });
        }
    }
    levels
}

impl Word<'_> {
    fn blocks(&mut self, parent: &El<'_, '_>, depth: usize) {
        if depth > DEEPEST {
            return;
        }
        for element in parent.children() {
            match local_name(element.name()) {
                "p" => self.paragraph(&element, depth),
                "tbl" => {
                    self.lists.close_to(0, &mut self.html);
                    self.html.push_str("<table>");
                    for row in element.children().filter(|row| local_name(row.name()) == "tr") {
                        self.html.push_str("<tr>");
                        for cell in find_cells(&row) {
                            self.html.push_str("<td>");
                            self.blocks(&cell, depth + 1);
                            self.lists.close_to(0, &mut self.html);
                            self.html.push_str("</td>");
                        }
                        self.html.push_str("</tr>");
                    }
                    self.html.push_str("</table>");
                }
                "del" | "movefrom" | "sectpr" | "sdtpr" => {}
                _ => self.blocks(&element, depth + 1),
            }
        }
    }

    fn paragraph(&mut self, element: &El<'_, '_>, depth: usize) {
        let properties = child(element, "ppr");
        let style = properties.as_ref().and_then(|properties| child(properties, "pstyle"))
            .and_then(|style| self.styles.get(value(&style, "val")).cloned()).unwrap_or_default();
        if self.skip_contents && style.name.starts_with("toc ") {
            return;
        }
        let heading = properties.as_ref().and_then(|properties| child(properties, "outlinelvl")).and_then(|level| value(&level, "val").parse::<u8>().ok())
            .map_or(style.heading, |level| if level < 6 { level + 1 } else { 0 });
        let align = properties.as_ref().and_then(|properties| child(properties, "jc")).map(|align| value(&align, "val").to_owned()).unwrap_or(style.align.clone());
        let list = properties.as_ref().and_then(list_of).or(style.list.clone()).filter(|(id, _)| !id.is_empty() && id != "0");
        if properties.as_ref().is_some_and(|properties| on(properties, "pagebreakbefore") == Some(true)) {
            self.lists.close_to(0, &mut self.html);
            self.html.push_str("<mbp:pagebreak/>");
        }
        let level = list.as_ref().and_then(|(id, level)| self.levels.get(&(id.clone(), *level)));
        // A numbered heading is a heading.
        let tag = if heading > 0 {
            self.lists.close_to(0, &mut self.html);
            format!("h{heading}")
        } else if let (Some((id, deep)), Some(level)) = (&list, level) {
            let (ordered, start) = (level.ordered, level.start);
            self.lists.item(id, *deep, ordered, start, &mut self.html);
            "div".to_owned()
        } else {
            self.lists.close_to(0, &mut self.html);
            "p".to_owned()
        };
        self.html.push('<');
        self.html.push_str(&tag);
        self.html.push_str(match align.as_str() {
            "center" => " style=\"text-align:center\">",
            "right" | "end" => " style=\"text-align:right\">",
            _ => ">",
        });
        // A heading is bold as headings are.
        let look = if heading > 0 { Look { bold: false, ..style.look } } else { style.look };
        let mut apart = Vec::new();
        self.runs(element, look, heading > 0, &mut apart, depth);
        self.html.push_str(&format!("</{tag}>"));
        // The text of a box beside a paragraph follows it.
        for content in apart {
            self.blocks(&content, depth + 1);
        }
    }

    fn runs<'d, 'a>(&mut self, parent: &El<'d, 'a>, look: Look, heading: bool, apart: &mut Vec<El<'d, 'a>>, depth: usize) {
        if depth > DEEPEST {
            return;
        }
        for element in parent.children() {
            match local_name(element.name()) {
                "r" => self.run(&element, look, heading, apart, depth + 1),
                "hyperlink" => {
                    let to = match self.relations.get(value(&element, "id")) {
                        Some((target, true)) => target.clone(),
                        _ if !value(&element, "anchor").is_empty() => format!("#{}", value(&element, "anchor")),
                        _ => String::new(),
                    };
                    self.html.push_str("<a href=\"");
                    escape(&to, &mut self.html);
                    self.html.push_str("\">");
                    self.runs(&element, Look { underline: false, ..look }, heading, apart, depth + 1);
                    self.html.push_str("</a>");
                }
                "bookmarkstart" => {
                    let name = value(&element, "name");
                    if !name.is_empty() && name != "_GoBack" {
                        self.html.push_str("<a id=\"");
                        escape(name, &mut self.html);
                        self.html.push_str("\"></a>");
                    }
                }
                "omath" | "omathpara" => {
                    self.html.push_str("<i>");
                    formula(&element, &mut self.html, depth + 1);
                    self.html.push_str("</i>");
                }
                "del" | "movefrom" | "ppr" | "sdtpr" => {}
                _ => self.runs(&element, look, heading, apart, depth + 1),
            }
        }
    }

    fn run<'d, 'a>(&mut self, element: &El<'d, 'a>, look: Look, heading: bool, apart: &mut Vec<El<'d, 'a>>, depth: usize) {
        let mut look = look;
        if let Some(properties) = child(element, "rpr") {
            if let Some(style) = child(&properties, "rstyle").and_then(|style| self.styles.get(value(&style, "val"))) {
                let own = style.look;
                look = Look {
                    bold: look.bold || own.bold, italic: look.italic || own.italic, underline: look.underline || own.underline && style.name != "hyperlink",
                    strike: look.strike || own.strike, script: if own.script != 0 { own.script } else { look.script }, hidden: look.hidden || own.hidden,
                };
            }
            look = word_look(&properties, look);
            look.bold &= !heading;
        }
        if look.hidden {
            return;
        }
        look.open(&mut self.html);
        self.run_parts(element, look, apart, depth);
        look.close(&mut self.html);
    }

    fn run_parts<'d, 'a>(&mut self, element: &El<'d, 'a>, look: Look, apart: &mut Vec<El<'d, 'a>>, depth: usize) {
        if depth > DEEPEST {
            return;
        }
        for part in element.children() {
            match local_name(part.name()) {
                "t" => part.parts().for_each(|part| if let Part::Text(text) = part { escape(&text, &mut self.html) }),
                "tab" | "ptab" => escape("\t", &mut self.html),
                "cr" => self.html.push_str("<br/>"),
                "br" if value(&part, "type") == "page" => {
                    // A paragraph goes on after it: it is closed and opened again by the reader of HTML.
                    look.close(&mut self.html);
                    self.html.push_str("<mbp:pagebreak/>");
                    look.open(&mut self.html);
                }
                "br" => self.html.push_str("<br/>"),
                "nobreakhyphen" => self.html.push('\u{2011}'),
                "sym" => {
                    let letter = u32::from_str_radix(value(&part, "char"), 16).ok().and_then(char::from_u32);
                    // Those of the fonts of symbols have no letter of their own.
                    if let Some(letter) = letter.filter(|letter| !('\u{E000}'..='\u{F8FF}').contains(letter)) {
                        escape(letter.encode_utf8(&mut [0; 4]), &mut self.html);
                    }
                }
                name @ ("footnotereference" | "endnotereference") => {
                    let note = format!("{}{}", &name[..1], value(&part, "id"));
                    let number = self.notes.iter().position(|other| *other == note).unwrap_or_else(|| {
                        self.notes.push(note.clone());
                        self.notes.len() - 1
                    }) + 1;
                    let raised = if look.script > 0 { ("", "") } else { ("<sup>", "</sup>") };
                    self.html.push_str(&format!("{}<a id=\"back-{note}\" href=\"#note-{note}\">{number}</a>{}", raised.0, raised.1));
                }
                "drawing" | "pict" | "object" => {
                    let mut pictures = Vec::new();
                    own_pictures(&part, &mut pictures, 0);
                    for id in pictures {
                        if let Some(entry) = self.relations.get(&id).filter(|(_, outside)| !outside)
                            .and_then(|(target, _)| self.archive.find(&join_path(&self.folder, target))) {
                            self.html.push_str(&format!("<img src=\"{entry}\" alt=\"\"/>"));
                        }
                    }
                    outermost(&part, "txbxcontent", apart, 0);
                }
                // One drawing in two languages: the first is the one with the picture.
                "alternatecontent" => if let Some(choice) = child(&part, "choice").or_else(|| child(&part, "fallback")) {
                    self.run_parts(&choice, look, apart, depth + 1);
                },
                _ => {}
            }
        }
    }

    /// The notes that were referred to, after the text.
    fn put_notes(&mut self) {
        let notes = std::mem::take(&mut self.notes);
        if notes.is_empty() {
            return;
        }
        self.html.push_str("<mbp:pagebreak/>");
        for (kind, part) in [("f", "footnotes"), ("e", "endnotes")] {
            let name = format!("word/{part}.xml");
            let Some(text) = read(self.archive, &name) else { continue };
            let doc = Doc::parse(&text);
            self.relations = relations(self.archive, &name);
            let written: HashMap<String, El<'_, '_>> = find_all(&doc.root(), &part[..part.len() - 1]).into_iter()
                .map(|note| (format!("{kind}{}", value(&note, "id")), note)).collect();
            for (at, note) in notes.iter().enumerate() {
                let Some(element) = written.get(note) else { continue };
                self.html.push_str(&format!("<div id=\"note-{note}\"><a href=\"#back-{note}\">[{}]</a> ", at + 1));
                let mut apart = Vec::new();
                for (at, paragraph) in element.children().filter(|child| local_name(child.name()) == "p").enumerate() {
                    if at > 0 {
                        self.html.push_str("<br/>");
                    }
                    self.runs(&paragraph, Look::default(), false, &mut apart, 0);
                }
                self.html.push_str("</div>");
            }
        }
    }
}

/// A formula in one line: `(a+b)/c`, `√(x)`, and what stands above and below as such.
fn formula(parent: &El<'_, '_>, html: &mut String, depth: usize) {
    if depth > DEEPEST {
        return;
    }
    let part = |element: &El<'_, '_>, name: &str| {
        let mut own = String::new();
        if let Some(part) = child(element, name) {
            formula(&part, &mut own, depth + 1);
        }
        own
    };
    // What is one letter or number needs no brackets.
    let bracketed = |text: String| {
        let plain = text.split(['<', '>']).step_by(2).flat_map(str::chars).all(char::is_alphanumeric);
        if plain { text } else { format!("({text})") }
    };
    let raised = |tag: &str, text: String| if text.is_empty() { text } else { format!("<{tag}>{text}</{tag}>") };
    let sign = |element: &El<'_, '_>, properties: &str, name: &str, usual: &str| {
        child(element, properties).and_then(|properties| child(&properties, name)).map_or_else(|| usual.to_owned(), |sign| {
            let mut own = String::new();
            escape(value(&sign, "val"), &mut own);
            own
        })
    };
    for element in parent.children() {
        match local_name(element.name()) {
            "t" => escape(&element.text(), html),
            "f" => {
                let (above, below) = (bracketed(part(&element, "num")), bracketed(part(&element, "den")));
                html.push_str(&format!("{above}/{below}"));
            }
            name @ ("ssup" | "ssub" | "ssubsup" | "spre") => {
                let marks = raised("sub", part(&element, "sub")) + &raised("sup", part(&element, "sup"));
                let base = part(&element, "e");
                html.push_str(&if name == "spre" { marks + &base } else { base + &marks });
            }
            "rad" => {
                let degree = raised("sup", part(&element, "deg"));
                html.push_str(&format!("{degree}√{}", bracketed(part(&element, "e"))));
            }
            "nary" => {
                html.push_str(&sign(&element, "narypr", "chr", "∫"));
                html.push_str(&raised("sub", part(&element, "sub")));
                html.push_str(&raised("sup", part(&element, "sup")));
                html.push(' ');
                html.push_str(&part(&element, "e"));
            }
            "d" => {
                html.push_str(&sign(&element, "dpr", "begchr", "("));
                let between = sign(&element, "dpr", "sepchr", "|");
                for (at, inside) in element.children().filter(|inside| local_name(inside.name()) == "e").enumerate() {
                    if at > 0 {
                        html.push_str(&between);
                    }
                    formula(&inside, html, depth + 1);
                }
                html.push_str(&sign(&element, "dpr", "endchr", ")"));
            }
            "limlow" => html.push_str(&format!("{}{} ", part(&element, "e"), raised("sub", part(&element, "lim")))),
            "limupp" => html.push_str(&format!("{}{} ", part(&element, "e"), raised("sup", part(&element, "lim")))),
            "acc" => {
                html.push_str(&part(&element, "e"));
                html.push_str(&sign(&element, "accpr", "chr", "\u{302}"));
            }
            "m" | "eqarr" => {
                let rows = element.children().filter(|row| matches!(local_name(row.name()), "mr" | "e"));
                for (at, row) in rows.enumerate() {
                    if at > 0 {
                        html.push_str("; ");
                    }
                    if local_name(row.name()) == "e" {
                        formula(&row, html, depth + 1);
                        continue;
                    }
                    for (at, cell) in row.children().filter(|cell| local_name(cell.name()) == "e").enumerate() {
                        if at > 0 {
                            html.push_str(", ");
                        }
                        formula(&cell, html, depth + 1);
                    }
                }
            }
            _ => formula(&element, html, depth + 1),
        }
    }
}

fn find_cells<'d, 'a>(row: &El<'d, 'a>) -> Vec<El<'d, 'a>> {
    row.children().flat_map(|child| match local_name(child.name()) {
        "tc" => vec![child],
        "sdt" => {
            let mut cells = Vec::new();
            outermost(&child, "tc", &mut cells, 0);
            cells
        }
        _ => Vec::new(),
    }).collect()
}

fn about(archive: &Archive, name: &str) -> (String, String, String) {
    let Some(text) = read(archive, name) else { return Default::default() };
    let doc = Doc::parse(&text);
    let field = |name: &str| first(&doc.root(), name).map(|element| element.text()).unwrap_or_default();
    let author = Some(field("creator")).filter(|author| !author.trim().is_empty()).unwrap_or_else(|| field("initial-creator"));
    (field("title"), author, field("language"))
}

pub(crate) fn is_docx(names: &[String]) -> bool {
    names.iter().any(|name| name == "word/document.xml")
}

pub(crate) fn open_docx(source: Arc<Source>, stem: &str) -> Result<Book, Error> {
    let archive = Arc::new(Archive::open(source)?);
    const PART: &str = "word/document.xml";
    let text = decode_markup(&archive.read_named(PART)?);
    let doc = Doc::parse(&text);
    let body = first(&doc.root(), "body").ok_or_else(|| Error::Damaged("the document has no text".into()))?;
    let styles = word_styles(&archive);
    let headings = find_all(&body, "pstyle").iter().any(|style| styles.get(value(style, "val")).is_some_and(|style| style.heading > 0));
    let mut word = Word {
        archive: &archive, styles, levels: word_levels(&archive), folder: folder_of(PART).to_owned(), relations: relations(&archive, PART),
        lists: Lists::default(), notes: Vec::new(), skip_contents: headings, html: String::with_capacity(text.len() / 3),
    };
    word.blocks(&body, 0);
    word.lists.close_to(0, &mut word.html);
    word.put_notes();
    let html = word.html;
    let right_to_left = first(&body, "ppr").is_some_and(|properties| on(&properties, "bidi") == Some(true));
    let (title, author, language) = about(&archive, "docProps/core.xml");
    Ok(book(&html, archive.clone(), stem, title, author, language, right_to_left))
}

// ----------------------------------------------------------------- ODT

#[derive(Clone, Default)]
struct OpenStyle {
    parent: String,
    look: Look,
    align: String,
    breaks: bool,
}

struct Open<'a> {
    archive: &'a Archive,
    styles: HashMap<String, OpenStyle>,
    /// By list style and level, whether it is numbered.
    ordered: HashMap<(String, usize), bool>,
    skip_contents: bool,
    /// The notes: how each is called, and what it says.
    notes: Vec<(String, String)>,
    html: String,
}

impl Open<'_> {
    fn learn(&mut self, text: &str) {
        let doc = Doc::parse(text);
        for element in find_all(&doc.root(), "style") {
            let mut style = OpenStyle { parent: value(&element, "parent-style-name").to_owned(), ..OpenStyle::default() };
            if let Some(letters) = child(&element, "text-properties") {
                let set = |name: &str| !matches!(value(&letters, name), "" | "none");
                style.look = Look {
                    bold: matches!(value(&letters, "font-weight"), "bold" | "600" | "700" | "800" | "900"),
                    italic: matches!(value(&letters, "font-style"), "italic" | "oblique"),
                    underline: set("text-underline-style"),
                    strike: set("text-line-through-style"),
                    script: match value(&letters, "text-position") {
                        at if at.starts_with("super") => 1,
                        at if at.starts_with("sub") || at.starts_with('-') => -1,
                        at if at.split_whitespace().next().is_some_and(|at| at.ends_with('%') && !at.starts_with('0')) => 1,
                        _ => 0,
                    },
                    hidden: value(&letters, "display") == "none",
                };
            }
            if let Some(lines) = child(&element, "paragraph-properties") {
                style.align = value(&lines, "text-align").to_owned();
                style.breaks = value(&lines, "break-before") == "page";
            }
            self.styles.insert(value(&element, "name").to_owned(), style);
        }
        for list in find_all(&doc.root(), "list-style") {
            for level in list.children() {
                let deep = value(&level, "level").parse().unwrap_or(1);
                let ordered = local_name(level.name()) == "list-level-style-number" && !value(&level, "num-format").is_empty();
                self.ordered.insert((value(&list, "name").to_owned(), deep), ordered);
            }
        }
    }

    /// The style of that name with what it has from those it is based on.
    fn style(&self, name: &str) -> OpenStyle {
        let mut style = self.styles.get(name).cloned().unwrap_or_default();
        let mut parent = style.parent.clone();
        for _ in 0..20 {
            let Some(base) = self.styles.get(&parent) else { break };
            style.look = Look {
                bold: style.look.bold || base.look.bold, italic: style.look.italic || base.look.italic,
                underline: style.look.underline || base.look.underline, strike: style.look.strike || base.look.strike,
                script: if style.look.script != 0 { style.look.script } else { base.look.script }, hidden: style.look.hidden || base.look.hidden,
            };
            if style.align.is_empty() {
                style.align = base.align.clone();
            }
            parent = base.parent.clone();
        }
        style
    }

    fn blocks(&mut self, parent: &El<'_, '_>, list: &str, level: usize, depth: usize) {
        if depth > DEEPEST {
            return;
        }
        for element in parent.children() {
            match local_name(element.name()) {
                name @ ("p" | "h") => {
                    let style = self.style(value(&element, "style-name"));
                    if style.breaks && level == 0 {
                        self.html.push_str("<mbp:pagebreak/>");
                    }
                    let heading = name == "h";
                    let tag = if heading { format!("h{}", value(&element, "outline-level").parse::<u8>().unwrap_or(1).clamp(1, 6)) }
                        else if level > 0 { "div".to_owned() } else { "p".to_owned() };
                    self.html.push_str(&format!("<{tag}{}>", match style.align.as_str() {
                        "center" => " style=\"text-align:center\"",
                        "end" | "right" => " style=\"text-align:right\"",
                        _ => "",
                    }));
                    let look = Look { bold: style.look.bold && !heading, ..style.look };
                    look.open(&mut self.html);
                    self.text(&element, heading, depth + 1);
                    look.close(&mut self.html);
                    self.html.push_str(&format!("</{tag}>"));
                }
                "list" => {
                    let own = value(&element, "style-name");
                    let list = if own.is_empty() { list } else { own };
                    let ordered = self.ordered.get(&(list.to_owned(), level + 1)).copied().unwrap_or(false);
                    self.html.push_str(if ordered { "<ol>" } else { "<ul>" });
                    for item in element.children().filter(|item| matches!(local_name(item.name()), "list-item" | "list-header")) {
                        self.html.push_str("<li>");
                        self.blocks(&item, list, level + 1, depth + 1);
                        self.html.push_str("</li>");
                    }
                    self.html.push_str(if ordered { "</ol>" } else { "</ul>" });
                }
                "table" => {
                    self.html.push_str("<table>");
                    // Those of a table in a cell come with the cell.
                    let mut rows = Vec::new();
                    outermost(&element, "table-row", &mut rows, 0);
                    for row in rows {
                        self.html.push_str("<tr>");
                        for cell in row.children().filter(|cell| local_name(cell.name()) == "table-cell") {
                            self.html.push_str("<td>");
                            self.blocks(&cell, "", 0, depth + 1);
                            self.html.push_str("</td>");
                        }
                        self.html.push_str("</tr>");
                    }
                    self.html.push_str("</table>");
                }
                "tracked-changes" | "annotation" | "forms" | "sequence-decls" | "variable-decls" => {}
                "table-of-content" if self.skip_contents => {}
                "frame" => {
                    self.html.push_str("<p>");
                    self.frame(&element, depth);
                    self.html.push_str("</p>");
                }
                _ => self.blocks(&element, list, level, depth + 1),
            }
        }
    }

    fn frame(&mut self, frame: &El<'_, '_>, depth: usize) {
        let entry = frame.children().filter(|image| local_name(image.name()) == "image")
            .find_map(|image| self.archive.find(value(&image, "href").trim_start_matches("./")));
        if let Some(entry) = entry {
            self.html.push_str(&format!("<img src=\"{entry}\" alt=\"\"/>"));
        } else if let Some(text) = child(frame, "text-box") {
            self.blocks(&text, "", 0, depth + 1);
        }
    }

    fn text(&mut self, parent: &El<'_, '_>, heading: bool, depth: usize) {
        if depth > DEEPEST {
            return;
        }
        for part in parent.parts() {
            let element = match part {
                Part::Text(text) => {
                    escape(&text, &mut self.html);
                    continue;
                }
                Part::El(element) => element,
            };
            match local_name(element.name()) {
                "s" => (0..value(&element, "c").parse::<usize>().unwrap_or(1).min(100)).for_each(|_| self.html.push('\u{a0}')),
                "tab" => escape("\t", &mut self.html),
                "line-break" => self.html.push_str("<br/>"),
                "span" => {
                    let look = self.style(value(&element, "style-name")).look;
                    if look.hidden {
                        continue;
                    }
                    let look = Look { bold: look.bold && !heading, ..look };
                    look.open(&mut self.html);
                    self.text(&element, heading, depth + 1);
                    look.close(&mut self.html);
                }
                "a" => {
                    self.html.push_str("<a href=\"");
                    let to = value(&element, "href");
                    // A heading is named with what it is: `#Chapter 1|outline`.
                    escape(to.split('|').next().unwrap_or(to), &mut self.html);
                    self.html.push_str("\">");
                    self.text(&element, heading, depth + 1);
                    self.html.push_str("</a>");
                }
                "bookmark" | "bookmark-start" | "reference-mark" | "reference-mark-start" => {
                    self.html.push_str("<a id=\"");
                    escape(value(&element, "name"), &mut self.html);
                    self.html.push_str("\"></a>");
                }
                "note" => {
                    let number = self.notes.len() + 1;
                    let name = child(&element, "note-citation").map(|name| name.text()).filter(|name| !name.trim().is_empty())
                        .unwrap_or_else(|| number.to_string());
                    let before = std::mem::take(&mut self.html);
                    // Its place is taken first: a note in a note comes after it.
                    self.notes.push((name.clone(), String::new()));
                    let mut lines = Vec::new();
                    if let Some(body) = child(&element, "note-body") {
                        outermost(&body, "p", &mut lines, 0);
                    }
                    for (at, line) in lines.into_iter().enumerate() {
                        if at > 0 {
                            self.html.push_str("<br/>");
                        }
                        self.text(&line, false, depth + 1);
                    }
                    self.notes[number - 1].1 = std::mem::replace(&mut self.html, before);
                    self.html.push_str(&format!("<sup><a id=\"back-{number}\" href=\"#note-{number}\">"));
                    escape(&name, &mut self.html);
                    self.html.push_str("</a></sup>");
                }
                "frame" => self.frame(&element, depth),
                "annotation" | "annotation-end" | "soft-page-break" => {}
                _ => self.text(&element, heading, depth + 1),
            }
        }
    }
}

pub(crate) fn is_odt(mimetype: &[u8]) -> bool {
    mimetype.starts_with(b"application/vnd.oasis.opendocument.text")
}

pub(crate) fn open_odt(source: Arc<Source>, stem: &str) -> Result<Book, Error> {
    let archive = Arc::new(Archive::open(source)?);
    if read(&archive, "META-INF/manifest.xml").is_some_and(|manifest| manifest.contains("encryption-data")) {
        return Err(Error::Unsupported("the document is locked with a password".into()));
    }
    let content = decode_markup(&archive.read_named("content.xml")?);
    let doc = Doc::parse(&content);
    let body = first(&doc.root(), "body").and_then(|body| child(&body, "text")).ok_or_else(|| Error::Damaged("the document has no text".into()))?;
    let mut open = Open {
        archive: &archive, styles: HashMap::new(), ordered: HashMap::new(), skip_contents: !find_all(&body, "h").is_empty(), notes: Vec::new(),
        html: String::with_capacity(content.len() / 2),
    };
    if let Some(styles) = read(&archive, "styles.xml") {
        open.learn(&styles);
    }
    open.learn(&content);
    open.blocks(&body, "", 0, 0);
    let notes = std::mem::take(&mut open.notes);
    if !notes.is_empty() {
        open.html.push_str("<mbp:pagebreak/>");
    }
    for (at, (name, text)) in notes.iter().enumerate() {
        open.html.push_str(&format!("<div id=\"note-{0}\"><a href=\"#back-{0}\">[", at + 1));
        escape(name, &mut open.html);
        open.html.push_str(&format!("]</a> {text}</div>"));
    }
    let html = open.html;
    let (title, author, language) = about(&archive, "meta.xml");
    Ok(book(&html, archive.clone(), stem, title, author, language, false))
}
