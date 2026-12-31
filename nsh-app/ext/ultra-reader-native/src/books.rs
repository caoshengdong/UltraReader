//! Books whose pages are made here: EPUB, FB2, MOBI, plain text and comics. The file is read
//! into a book, the book is laid out on pages, and the pages answer what the pages of a PDF
//! answer, so that the reader treats both alike.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use ultra_book::chinese::{self, Script};
use ultra_book::model::{Block, BlockKind, Book, Kind, OutlineEntry, Section};
use ultra_typeset::{Colors, Family, Link, Place, Rect, Settings, Typeset};

/// A book as the reader has it open: laid out with the settings of that moment.
pub struct OpenBook {
    path: String,
    /// Of the file as it was read: when it was written, and its size.
    stamp: Stamp,
    /// As it is in its file, and in the characters the reader wants. Mostly the same.
    source: Arc<Book>,
    book: Arc<Book>,
    typeset: Arc<Typeset>,
    /// What `book` and `typeset` were made with.
    wanted: (Settings, Option<Script>),
    /// For a PDF that is set anew: the page each block comes from. Empty for a book.
    origins: Arc<Vec<i32>>,
}

type Stamp = Option<(std::time::SystemTime, u64)>;

fn stamp(path: &str) -> Stamp {
    let data = std::fs::metadata(path).ok()?;
    Some((data.modified().ok()?, data.len()))
}

/// The open document, when it is a book.
static OPEN: Mutex<Option<Arc<OpenBook>>> = Mutex::new(None);
/// The books read last, so that coming back to a tab does not read and lay out its file again.
static RECENT: Mutex<Vec<Arc<OpenBook>>> = Mutex::new(Vec::new());
const RECENT_BOOKS: usize = 3;
/// How the reader wants books set, and in which characters Chinese ones. `None`: as they are.
static SETTINGS: Mutex<Option<(Settings, Option<Script>)>> = Mutex::new(None);

fn settings() -> (Settings, Option<Script>) {
    SETTINGS.lock().unwrap().clone().unwrap_or_default()
}

/// A text as a search compares it in a Chinese book: a word is found in both kinds of characters.
pub fn alike(text: &str) -> String {
    chinese::convert_text(text, Script::Simplified)
}

/// A book in the characters the reader wants, where it is a Chinese one.
fn written(source: &Arc<Book>, script: Option<Script>) -> Arc<Book> {
    match script {
        Some(script) if source.kind == Kind::Text && chinese::is_chinese(source) => Arc::new(chinese::convert(source, script)),
        _ => source.clone(),
    }
}

/// Whether the file is one of the books read here, by what is in it.
pub fn reads(path: &str) -> bool {
    ultra_book::format_of(Path::new(path)).is_some()
}

/// The file extensions of the books read here, lower case.
pub fn extensions() -> &'static [&'static str] {
    ultra_book::EXTENSIONS
}

pub fn current() -> Option<Arc<OpenBook>> {
    OPEN.lock().unwrap().clone()
}

/// The open document is no book any more.
pub fn close() {
    *OPEN.lock().unwrap() = None;
}

fn message(error: ultra_book::Error) -> String {
    match error {
        ultra_book::Error::Io(_) => "无法读取这个文件",
        ultra_book::Error::Unsupported(_) => "不支持这种文件格式",
        ultra_book::Error::Damaged(_) => "文件已损坏，无法打开",
        ultra_book::Error::Protected => "这本书有 DRM 保护，无法打开",
    }.to_owned()
}

fn remember(open: &Arc<OpenBook>) {
    let mut recent = RECENT.lock().unwrap();
    recent.retain(|other| other.path != open.path);
    recent.push(open.clone());
    if recent.len() > RECENT_BOOKS {
        recent.remove(0);
    }
}

/// Reads a book and lays it out. The book that was open stays open when this fails.
pub fn open(path: &str) -> Result<Arc<OpenBook>, String> {
    let wanted = settings();
    // Before it is read: what is written meanwhile makes it another one.
    let stamp = stamp(path);
    // A file that was written anew is read anew.
    let known = RECENT.lock().unwrap().iter().find(|book| book.path == path && book.stamp == stamp).cloned();
    let open = match known {
        Some(known) if known.wanted == wanted => known,
        known => {
            let source = match known {
                Some(known) => known.source.clone(),
                None => Arc::new(ultra_book::open(Path::new(path)).map_err(message)?),
            };
            Arc::new(OpenBook::set(path.to_owned(), stamp, source, wanted, Arc::default()))
        }
    };
    remember(&open);
    *OPEN.lock().unwrap() = Some(open.clone());
    Ok(open)
}

/// The figures of a PDF, drawn when they are shown.
struct Figures {
    document: Arc<ultra_pdf::Document>,
    parts: Vec<(i32, ultra_pdf::PageRect)>,
}

impl ultra_book::model::Pictures for Figures {
    fn len(&self) -> usize {
        self.parts.len()
    }

    fn bytes(&self, index: usize) -> Option<Vec<u8>> {
        /// Pixels for each point: sharp on a screen with two for each of its own.
        const SCALE: f32 = 3.0;
        let (page, part) = *self.parts.get(index)?;
        let size = *self.document.page_sizes().get(page as usize)?;
        let scale = SCALE.min(5000.0 / size.width.max(size.height));
        let image = self.document.render_page(page, (size.width * scale) as i32, (size.height * scale) as i32, 0, 1.0, 0).ok()?;
        let area = [part.x, part.y, part.width, part.height].map(f64::from);
        crate::part_as_png(image.pixels.as_slice(), image.width, image.height, area, 0).ok()
    }

    fn name(&self, index: usize) -> String {
        format!("figure {index}")
    }
}

/// Sets the open PDF anew, as a book: its text flows, and its figures stand where they are told of.
pub fn open_text(path: &str) -> Result<Arc<OpenBook>, String> {
    let document = crate::pdf::document().ok_or("没有打开的 PDF")?;
    let still_open = || crate::pdf::document().is_some_and(|now| Arc::ptr_eq(&now, &document));
    let parts = document.flow(still_open).filter(|parts| !parts.is_empty()).ok_or("这份 PDF 里没有可以重排的文字，可能是扫描件")?;
    let mut figures = Vec::new();
    let mut outline = Vec::new();
    let mut origins = Vec::with_capacity(parts.len());
    let blocks = parts.into_iter().enumerate().map(|(index, part)| {
        origins.push(part.page);
        match part.kind {
            ultra_pdf::FlowKind::Heading(depth, text) => {
                let anchor = format!("h{index}");
                let depth = depth.clamp(0, 5) as u8;
                outline.push(OutlineEntry { title: text.clone(), depth, section: 0, anchor: anchor.clone() });
                Block { anchors: vec![anchor], ..Block::heading(depth + 1, text) }
            }
            ultra_pdf::FlowKind::Paragraph(text) => Block::paragraph(text),
            ultra_pdf::FlowKind::Picture(area) => {
                figures.push((part.page, area));
                Block { kind: BlockKind::Picture(figures.len() - 1), ..Block::default() }
            }
        }
    }).collect();
    let book = Arc::new(Book {
        outline, pictures: Arc::new(Figures { document: document.clone(), parts: figures }),
        ..Book::of_text(crate::pdf::title(), vec![Section { name: String::new(), blocks }])
    });
    let open = Arc::new(OpenBook::set(path.to_owned(), None, book, settings(), Arc::new(origins)));
    *OPEN.lock().unwrap() = Some(open.clone());
    Ok(open)
}

pub fn place_text(place: Place) -> String {
    format!("{}:{}:{}", place.section, place.block, place.offset)
}

fn place_of(text: &str) -> Option<Place> {
    let mut parts = text.split(':').map(|part| part.parse::<u32>().ok());
    let place = Place { section: parts.next()??, block: parts.next()??, offset: parts.next()?? };
    parts.next().is_none().then_some(place)
}

fn rects(rects: &[Rect]) -> Value {
    rects.iter().map(|rect| json!({"x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height}))
        .collect()
}

impl OpenBook {
    fn set(path: String, stamp: Stamp, source: Arc<Book>, wanted: (Settings, Option<Script>), origins: Arc<Vec<i32>>) -> Self {
        let book = written(&source, wanted.1);
        let typeset = Arc::new(Typeset::new(book.clone(), wanted.0.clone()));
        Self { path, stamp, source, book, typeset, wanted, origins }
    }

    /// What the reader is told about a document it opened: `kind` is `book` or `comic`, and
    /// `places` has the place in the text that each page of a book starts with.
    pub fn describe(&self, id: &str, fallback_title: &str) -> Value {
        let pages: Vec<Value> = (0..self.typeset.page_count()).map(|page| {
            let (width, height) = self.typeset.page_size(page);
            json!({"width": width, "height": height})
        }).collect();
        let outline: Vec<Value> = self.typeset.outline().into_iter()
            .map(|entry| json!({"title": entry.title, "page": entry.page, "depth": entry.depth}))
            .collect();
        let title = if self.book.title.trim().is_empty() { fallback_title } else { self.book.title.trim() };
        let comic = self.book.kind == Kind::Pictures;
        // The place each page starts with: what the reader keeps to find a page in another layout.
        let places: Vec<String> = if comic { Vec::new() } else {
            (0..self.typeset.page_count()).map(|page| place_text(self.typeset.place(page))).collect()
        };
        // The page of the PDF each page comes from.
        let origins: Vec<i32> = if self.origins.is_empty() { Vec::new() } else {
            (0..self.typeset.page_count()).map(|page| {
                self.origins.get(self.typeset.place(page).block as usize).or(self.origins.last()).copied().unwrap_or(0)
            }).collect()
        };
        json!({
            "origins": origins, "id": id, "title": title, "author": self.book.author, "pages": pages, "outline": outline,
            "kind": if comic { "comic" } else { "book" }, "places": places,
            "rightToLeft": self.book.right_to_left, "chinese": !comic && chinese::is_chinese(&self.source), "hyphens": !comic && ultra_typeset::hyphenates(&self.book.language),
        })
    }

    /// What the book says of itself: `[[name, text]]`.
    pub fn about(&self) -> Vec<(&'static str, String)> {
        [("Title", &self.book.title), ("Author", &self.book.author), ("Language", &self.book.language)]
            .into_iter().filter(|(_, text)| !text.trim().is_empty()).map(|(name, text)| (name, text.trim().to_owned())).collect()
    }

    pub fn page_count(&self) -> usize {
        self.typeset.page_count()
    }

    /// As it is in its file, and as it is shown.
    pub fn source(&self) -> &Book {
        &self.source
    }

    pub fn book(&self) -> &Book {
        &self.book
    }

    /// It is a PDF that is set anew.
    pub fn is_reflowed(&self) -> bool {
        !self.origins.is_empty()
    }

    /// Where a text is in this layout: `{"page", "rects"}` of the page it starts on.
    pub fn shown(&self, from: Place, to: Place) -> Value {
        let found = self.typeset.rects_between(from, to);
        found.first().map_or_else(|| json!({"page": self.typeset.page_of(from), "rects": []}), |(page, on_page)| json!({"page": page, "rects": rects(on_page)}))
    }

    /// Likewise a text of a page of the PDF this was made of. `find` tells the bytes of a block it is.
    pub fn on_origin(&self, page: i32, find: impl Fn(&str) -> Option<(u32, u32)>) -> Value {
        let blocks = || self.origins.iter().enumerate().filter(|(_, origin)| **origin == page).map(|(block, _)| block);
        let place = |block: usize, offset: u32| Place { section: 0, block: block as u32, offset };
        for block in blocks() {
            if let Some((from, to)) = find(&self.book.sections[0].blocks[block].plain_text()) {
                return self.shown(place(block, from), place(block, to));
            }
        }
        blocks().next().map_or(Value::Null, |block| json!({"page": self.typeset.page_of(place(block, 0)), "rects": []}))
    }

    /// The size of a page in points.
    pub fn page_size(&self, page: u32) -> Option<(f32, f32)> {
        ((page as usize) < self.typeset.page_count()).then(|| self.typeset.page_size(page as usize))
    }

    /// A page as large as fits into `width` × `height` points, in RGBA: its pixels and size.
    pub fn render(&self, page: u32, width: u32, height: u32, rotation: u32, pixel_ratio: f32,
                  colors: u32) -> Result<(Vec<u8>, u32, u32), String> {
        let page = page as usize;
        if page >= self.typeset.page_count() {
            return Err("页面不存在".to_owned());
        }
        let (page_width, page_height) = self.typeset.page_size(page);
        let turned = rotation % 180 == 90;
        let (across, down) = if turned { (page_height, page_width) } else { (page_width, page_height) };
        let scale = (width as f32 / across).min(height as f32 / down) * pixel_ratio;
        let pixels = |length: f32| (length * scale).round().clamp(1.0, 8192.0) as u32;
        let place = |length: u32| (length as f32 * pixel_ratio).round() as u32;
        let (wide, high) = if turned { (place(height), place(width)) } else { (place(width), place(height)) };
        let drawn_width = ultra_pdf::whole_place(pixels(page_width), wide, pixel_ratio);
        let drawn_height = ultra_pdf::whole_place(pixels(page_height), high, pixel_ratio);
        // The page colors of a PDF.
        let colors = match ultra_pdf::PageColors::from_index((colors & 0xff) as i32).tone() {
            None => Colors { paper: [255, 255, 255], ink: [24, 24, 26], link: [20, 86, 180], dim_pictures: false },
            Some(tone) if tone.is_dark() => Colors { paper: tone.paper, ink: tone.ink, link: [122, 176, 255], dim_pictures: true },
            Some(tone) => Colors { paper: tone.paper, ink: tone.ink, link: [28, 92, 170], dim_pictures: false },
        };
        let drawn = self.typeset.render(page, drawn_width, drawn_height, &colors);
        Ok(turn(drawn, drawn_width, drawn_height, rotation))
    }

    /// `{"matches": [...], "next": page}` like the search of a PDF, for about 30 ms.
    pub fn search(&self, query: &str, page: u32) -> String {
        let deadline = Instant::now() + Duration::from_millis(30);
        let (matches, next) = if chinese::is_chinese(&self.source) {
            self.typeset.search_as(query, page as usize, deadline, alike)
        } else {
            self.typeset.search(query, page as usize, deadline)
        };
        let matches: Vec<Value> = matches.iter().map(|found| json!({
            "page": found.page, "before": found.before, "text": found.text, "after": found.after,
            "rects": rects(&found.rects),
        })).collect();
        json!({"matches": matches, "next": next}).to_string()
    }

    /// `{"text", "rects", "from", "to"}`: the places name the text whatever the layout.
    pub fn select(&self, page: u32, from: (f32, f32), to: (f32, f32), word: bool) -> String {
        match self.typeset.select(page as usize, from, to, word) {
            Some(selection) => json!({
                "text": selection.text, "rects": rects(&selection.rects),
                "from": place_text(selection.from), "to": place_text(selection.to),
            }).to_string(),
            None => json!({"text": "", "rects": []}).to_string(),
        }
    }

    /// The sentences of a page and where they are.
    pub fn sentences(&self, page: u32) -> Vec<(String, Value)> {
        self.typeset.parts(page as usize, crate::speech::sentences).into_iter().map(|part| (part.text, rects(&part.rects))).collect()
    }

    /// `[{"rects", "page", "address"}]`: the links of a page.
    pub fn links(&self, page: u32) -> String {
        let links: Vec<Value> = self.typeset.links(page as usize).into_iter().map(|(rect, link)| {
            let (page, address) = match link {
                Link::Url(address) => (-1, address),
                Link::Page { page, .. } => (page as i64, String::new()),
            };
            json!({"rects": rects(&[rect]), "page": page, "address": address})
        }).collect();
        Value::from(links).to_string()
    }

    /// `{"page", "address", "y"}` like the link of a PDF: a page from 0, or -1 with an address.
    pub fn link(&self, page: u32, x: f32, y: f32) -> String {
        match self.typeset.link(page as usize, x, y) {
            Some(Link::Url(address)) => json!({"page": -1, "address": address, "y": 0}).to_string(),
            Some(Link::Page { page, y }) => json!({"page": page, "address": "", "y": y}).to_string(),
            None => "null".to_owned(),
        }
    }

    /// The picture at a point of a page: `{"uri", "width", "height"}`, or `null`.
    pub fn picture(&self, page: u32, x: f32, y: f32) -> Result<String, String> {
        let Some(index) = self.typeset.picture(page as usize, x, y) else { return Ok("null".to_owned()) };
        let (bytes, width, height) = crate::shelf::picture(&self.book, index)?;
        Ok(json!({"uri": format!("data:image/png;base64,{}", STANDARD.encode(bytes)), "width": width, "height": height}).to_string())
    }

    /// The text area of a page: what is left when the margins are cut off. Comics have none.
    pub fn content_box(&self, page: u32) -> String {
        if self.book.kind == Kind::Pictures {
            return "null".to_owned();
        }
        let settings = self.typeset.settings();
        let (width, height) = self.typeset.page_size(page as usize);
        let (x, y) = (settings.margin / width, settings.margin / height);
        json!({"x": x, "y": y, "width": 1.0 - 2.0 * x, "height": 1.0 - 2.0 * y}).to_string()
    }

    /// Where places of the text are in this layout. Takes
    /// `{"position": place, "bookmarks": [place], "highlights": [[from, to]]}` and returns
    /// `{"page", "bookmarks": [page], "highlights": [[{"page", "rects"}]]}`; a place that cannot be
    /// read gives page 0 or no rectangles.
    pub fn locate(&self, places: &Value) -> Value {
        let page = |value: &Value| value.as_str().and_then(place_of).map(|place| self.typeset.page_of(place));
        let bookmarks: Vec<Value> = places["bookmarks"].as_array().into_iter().flatten()
            .map(|place| json!(page(place).unwrap_or(0))).collect();
        let highlights: Vec<Value> = places["highlights"].as_array().into_iter().flatten().map(|ends| {
            let (from, to) = (ends[0].as_str().and_then(place_of), ends[1].as_str().and_then(place_of));
            match (from, to) {
                (Some(from), Some(to)) => self.typeset.rects_between(from, to).iter()
                    .map(|(page, found)| json!({"page": page, "rects": rects(found)})).collect(),
                _ => Value::Array(Vec::new()),
            }
        }).collect();
        json!({"page": page(&places["position"]).unwrap_or(0), "bookmarks": bookmarks, "highlights": highlights})
    }
}

/// The picture turned clockwise by a multiple of 90 degrees, with its new size.
pub fn turn(pixels: Vec<u8>, width: u32, height: u32, rotation: u32) -> (Vec<u8>, u32, u32) {
    let (w, h) = (width as usize, height as usize);
    let quarter = rotation / 90 % 4;
    if quarter == 0 || pixels.len() != w * h * 4 {
        return (pixels, width, height);
    }
    let mut turned = vec![0u8; pixels.len()];
    let (new_width, new_height) = if quarter == 2 { (w, h) } else { (h, w) };
    for y in 0..h {
        for x in 0..w {
            let (to_x, to_y) = match quarter {
                1 => (h - 1 - y, x),
                2 => (w - 1 - x, h - 1 - y),
                _ => (y, w - 1 - x),
            };
            let (from, to) = ((y * w + x) * 4, (to_y * new_width + to_x) * 4);
            turned[to..to + 4].copy_from_slice(&pixels[from..from + 4]);
        }
    }
    (turned, new_width as u32, new_height as u32)
}

/// Sets how books are laid out from now on, from
/// `{"pageWidth", "pageHeight", "fontSize", "lineHeight", "margin", "family": "serif" | "sans", "font", "justify", "paragraphGap",
/// "indent", "letterSpacing", "weight", "hyphenate", "characters": "simplified" | "traditional" | null}`.
/// `null` for the room between paragraphs and before them is what the language of the book has.
/// The open book stays as it is.
pub fn expect(wanted: &Value) {
    let mut next = Settings::default();
    let number = |name: &str, low: f32, high: f32, default: f32| {
        wanted[name].as_f64().map(|value| (value as f32).clamp(low, high)).unwrap_or(default)
    };
    // A phone sets its books on pages as large as its screen.
    next.page_width = number("pageWidth", 160.0, 2000.0, next.page_width);
    next.page_height = number("pageHeight", 160.0, 2000.0, next.page_height);
    next.font_size = number("fontSize", 6.0, 40.0, next.font_size);
    next.line_height = number("lineHeight", 1.0, 3.0, next.line_height);
    next.margin = number("margin", 8.0, 120.0, next.margin);
    next.family = if wanted["family"] == "sans" { Family::Sans } else { Family::Serif };
    next.justify = wanted["justify"].as_bool().unwrap_or(next.justify);
    next.hyphenate = wanted["hyphenate"].as_bool().unwrap_or(next.hyphenate);
    next.font = wanted["font"].as_str().unwrap_or_default().to_owned();
    next.paragraph_gap = wanted["paragraphGap"].as_f64().map(|gap| (gap as f32).clamp(0.0, 3.0));
    next.indent = wanted["indent"].as_f64().map(|indent| (indent as f32).clamp(0.0, 6.0));
    next.letter_spacing = number("letterSpacing", 0.0, 0.5, next.letter_spacing);
    next.weight = number("weight", 0.0, 0.08, next.weight);
    let script = match wanted["characters"].as_str() {
        Some("simplified") => Some(Script::Simplified),
        Some("traditional") => Some(Script::Traditional),
        _ => None,
    };
    *SETTINGS.lock().unwrap() = Some((next, script));
}

/// Does as `expect`, and lays the open book out anew. Returns whether its layout changed.
pub fn typeset(wanted: &Value) -> bool {
    expect(wanted);
    let next = settings();
    let Some(open) = current().filter(|open| open.wanted != next) else {
        return false;
    };
    if open.book.kind == Kind::Pictures {
        return false;
    }
    let again = Arc::new(OpenBook::set(open.path.clone(), open.stamp, open.source.clone(), next, open.origins.clone()));
    // The PDF of one that is set anew may be another one the next time.
    if again.origins.is_empty() {
        remember(&again);
    }
    *OPEN.lock().unwrap() = Some(again);
    true
}

/// `[{"name", "native", "east"}]`: the families of this system a book can be set in.
pub fn fonts() -> String {
    let fonts: Vec<Value> = ultra_typeset::installed_fonts().iter()
        .map(|font| json!({"name": font.name, "native": font.native, "east": font.east}))
        .collect();
    Value::from(fonts).to_string()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn sample(name: &str) -> String {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tests/data/books").join(name)
            .to_string_lossy().into_owned()
    }

    /// The books share the settings and the open book, so what uses them goes one after the other.
    pub static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// An image of any other size is stretched, which blurs the letters.
    #[test]
    fn a_page_has_the_pixels_of_its_place_on_the_screen() {
        let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        typeset(&json!({}));
        let book = open(&sample("sample.epub")).unwrap();
        for (width, height) in [(670, 950), (671, 951), (500, 708)] {
            for ratio in [1.0, 1.5, 2.0] {
                let wanted = ((width as f32 * ratio).round() as u32, (height as f32 * ratio).round() as u32);
                let (pixels, across, down) = book.render(1, width, height, 0, ratio, 0).unwrap();
                assert_eq!((across, down), wanted);
                assert_eq!(pixels.len(), across as usize * down as usize * 4);
                let (_, across, down) = book.render(1, height, width, 90, ratio, 0).unwrap();
                assert_eq!((down, across), wanted);
            }
        }
    }

    #[test]
    fn every_kind_of_book_opens_and_shows_its_pages() {
        let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        typeset(&json!({}));
        for (name, kind) in [("sample.epub", "book"), ("sample.fb2", "book"), ("sample.mobi", "book"),
                             ("sample.azw3", "book"), ("sample-gbk.txt", "book"), ("sample.cbz", "comic")] {
            assert!(reads(&sample(name)), "{name} is a book");
            let book = open(&sample(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
            let told = book.describe("id", "the file's name");
            assert_eq!(told["kind"], kind, "{name}");
            let pages = told["pages"].as_array().unwrap();
            assert!(!pages.is_empty() && pages.len() == book.page_count(), "{name}");
            assert!(pages.iter().all(|page| page["width"].as_f64().unwrap() > 10.0 && page["height"].as_f64().unwrap() > 10.0));
            assert!(!told["title"].as_str().unwrap().is_empty(), "{name} has a title");
            assert_eq!(told["places"].as_array().unwrap().len(), if kind == "comic" { 0 } else { pages.len() }, "{name}");
            // Every page is drawn as large as asked, and something is on at least one of them.
            let mut inked = false;
            for page in 0..pages.len() as u32 {
                let (pixels, width, height) = book.render(page, 300, 400, 0, 2.0, 0).unwrap();
                assert_eq!(pixels.len(), (width * height * 4) as usize, "{name} page {page}");
                assert!(width <= 600 && height <= 800 && (width == 600 || height == 800), "{name}: {width}x{height}");
                inked |= pixels.chunks_exact(4).any(|pixel| pixel[0] < 128 && pixel[3] == 255);
            }
            assert!(inked, "{name} shows something");
            assert!(book.render(pages.len() as u32, 300, 400, 0, 1.0, 0).is_err());
            // A page turned on its side has its sides swapped.
            let (_, width, height) = book.render(0, 400, 300, 90, 1.0, 2).unwrap();
            assert!(width > height || kind == "comic", "{name}: {width}x{height}");
        }
        // A PDF says of itself what it is, whatever its name.
        assert!(crate::is_pdf(&sample("../two-pages.pdf")) && !crate::is_pdf(&sample("sample.epub")));
        assert!(open(&sample("missing.epub")).is_err());
    }

    #[test]
    fn a_book_is_searched_selected_and_followed_like_a_pdf() {
        let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        typeset(&json!({}));
        let book = open(&sample("sample.epub")).unwrap();
        let told = book.describe("id", "");
        assert_eq!(told["title"], "The Lantern Keeper & 守灯人");
        let outline = told["outline"].as_array().unwrap();
        let entry = |title: &str| outline.iter().find(|entry| entry["title"] == title)
            .unwrap_or_else(|| panic!("no outline entry {title}: {outline:?}"));
        assert!(entry("第二章 潮信")["page"].as_i64().unwrap() > entry("Chapter One: The Lantern Keeper")["page"].as_i64().unwrap());
        assert_eq!(entry("The Harbour · 港口")["depth"], 1);

        // Search: in the words of a PDF's answer, and to the end of the book.
        let mut found = Vec::new();
        let mut page = 0;
        while (page as usize) < book.page_count() {
            let answer: Value = serde_json::from_str(&book.search("玛伦", page)).unwrap();
            found.extend(answer["matches"].as_array().unwrap().iter().cloned());
            page = answer["next"].as_u64().unwrap() as u32;
        }
        assert!(!found.is_empty(), "the name is in the second chapter");
        let first = &found[0];
        assert_eq!(first["text"], "玛伦");
        assert!(first["page"].as_i64().unwrap() >= entry("第二章 潮信")["page"].as_i64().unwrap());
        let rect = &first["rects"][0];
        let (x, y) = (rect["x"].as_f64().unwrap() as f32, rect["y"].as_f64().unwrap() as f32);
        let (width, height) = (rect["width"].as_f64().unwrap() as f32, rect["height"].as_f64().unwrap() as f32);
        assert!(x >= 0.0 && y >= 0.0 && x + width <= 1.0 && y + height <= 1.0 && width > 0.0 && height > 0.0);

        // Selecting what was found gives its text back, with places that find it again.
        let page = first["page"].as_u64().unwrap() as u32;
        let middle = y + height / 2.0;
        let selected: Value = serde_json::from_str(&book.select(page, (x + 0.001, middle), (x + width - 0.001, middle), false)).unwrap();
        assert_eq!(selected["text"], "玛伦", "{selected}");
        let places = json!({"position": told["places"][page as usize], "bookmarks": [told["places"][page as usize]],
                            "highlights": [[selected["from"], selected["to"]]]});
        let located = book.locate(&places);
        assert_eq!(located["page"], page);
        assert_eq!(located["bookmarks"][0], page);
        assert_eq!(located["highlights"][0][0]["page"], page);
        // The same rectangles, as far as a number survives being written and read.
        for side in ["x", "y", "width", "height"] {
            let (found, kept) = (&located["highlights"][0][0]["rects"][0][side], &selected["rects"][0][side]);
            assert!((found.as_f64().unwrap() - kept.as_f64().unwrap()).abs() < 1e-6, "{side}: {found} {kept}");
        }
        assert_eq!(located["highlights"][0][0]["rects"].as_array().unwrap().len(), selected["rects"].as_array().unwrap().len());
        assert_eq!(book.select(page, (0.001, 0.001), (0.002, 0.002), false), r#"{"rects":[],"text":""}"#);

        // Larger type: more pages, and the same words are found on their new page.
        assert!(typeset(&json!({"fontSize": 20})));
        let larger = current().unwrap();
        assert!(larger.page_count() > book.page_count());
        let moved = larger.locate(&places);
        let now = moved["highlights"][0][0]["page"].as_u64().unwrap() as u32;
        assert!(now >= page);
        let rect = &moved["highlights"][0][0]["rects"][0];
        let (x, y) = (rect["x"].as_f64().unwrap() as f32, rect["y"].as_f64().unwrap() as f32);
        let (width, height) = (rect["width"].as_f64().unwrap() as f32, rect["height"].as_f64().unwrap() as f32);
        let again: Value = serde_json::from_str(
            &larger.select(now, (x + 0.001, y + height / 2.0), (x + width - 0.001, y + height / 2.0), false)).unwrap();
        assert_eq!(again["text"], "玛伦");
        assert_eq!((again["from"].clone(), again["to"].clone()), (selected["from"].clone(), selected["to"].clone()));
        // The same settings again change nothing, and places that cannot be read harm nothing.
        assert!(!typeset(&json!({"fontSize": 20})));
        assert_eq!(larger.locate(&json!({"position": "nonsense", "bookmarks": [""], "highlights": [["", "1:2:3"]]})),
                   json!({"page": 0, "bookmarks": [0], "highlights": [[]]}));

        // A link in the text leads to a page of the book or to an address.
        let mut inside = 0;
        let mut outside = 0;
        for page in 0..larger.page_count() as u32 {
            for step in 0..4000 {
                let (x, y) = ((step % 50) as f32 / 50.0 + 0.01, (step / 50) as f32 / 80.0 + 0.006);
                match serde_json::from_str::<Value>(&larger.link(page, x, y)).unwrap() {
                    Value::Null => {}
                    link if link["page"].as_i64().unwrap() >= 0 => inside += 1,
                    link => {
                        assert!(link["address"].as_str().unwrap().starts_with("http"), "{link}");
                        outside += 1;
                    }
                }
            }
        }
        assert!(inside > 0 && outside > 0, "links inside the book: {inside}, to the web: {outside}");

        // A Chinese book in the other characters: the same places, and its own text again afterwards.
        typeset(&json!({}));
        let chinese = open(&sample("sample-gbk.txt")).unwrap();
        assert_eq!(chinese.describe("", "")["chinese"], true);
        let text = |book: &OpenBook| (0..book.page_count() as u32).flat_map(|page| book.sentences(page)).map(|(text, _)| text).collect::<String>();
        let own = text(&chinese);
        assert!(typeset(&json!({"characters": "traditional"})));
        let turned = current().unwrap();
        assert_eq!(text(&turned), chinese::convert_text(&own, Script::Traditional));
        assert_ne!(text(&turned), own);
        assert_eq!(turned.describe("", "")["places"], chinese.describe("", "")["places"]);
        assert!(Arc::ptr_eq(&open(&sample("sample-gbk.txt")).unwrap(), &turned));
        // A word is found in both kinds of characters, whichever the book is shown in.
        for book in [&chinese, &turned] {
            for word in ["守灯的人", "守燈的人"] {
                let found: Value = serde_json::from_str(&book.search(word, 0)).unwrap();
                assert!(!found["matches"].as_array().unwrap().is_empty(), "{word}");
            }
        }
        // What is told before a book is opened is what it is laid out with, and the open one stays as it is.
        expect(&json!({"characters": "traditional", "fontSize": 18}));
        assert!(Arc::ptr_eq(&current().unwrap(), &turned));
        assert_eq!(open(&sample("sample-gbk.txt")).unwrap().wanted.0.font_size, 18.0);
        assert!(!typeset(&json!({"characters": "traditional", "fontSize": 18})));
        assert!(typeset(&json!({})));
        assert_eq!(text(&current().unwrap()), own);
        typeset(&json!({}));
        close();
        assert!(current().is_none());
    }

    #[test]
    fn places_are_written_and_read_back() {
        let place = Place { section: 3, block: 14, offset: 159 };
        assert_eq!(place_of(&place_text(place)), Some(place));
        assert_eq!(place_of("1:2"), None);
        assert_eq!(place_of("1:2:3:4"), None);
        assert_eq!(place_of("a:2:3"), None);
    }

    #[test]
    fn a_book_that_was_written_anew_is_read_anew() {
        let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let path = std::env::temp_dir().join(format!("ultrareader-anew-{}.md", std::process::id()));
        let name = path.to_str().unwrap();
        std::fs::write(&path, "# One\n\nThe first text.").unwrap();
        let first = open(name).unwrap();
        assert!(Arc::ptr_eq(&first.book, &open(name).unwrap().book), "it is not read again without need");
        std::fs::write(&path, "# Two\n\nAnother text, and a longer one.").unwrap();
        let second = open(name).unwrap();
        assert_eq!(second.typeset.outline().first().map(|item| item.title.clone()), Some("Two".to_owned()));
        std::fs::remove_file(&path).unwrap();
        close();
    }

    #[test]
    fn a_picture_turns_by_quarters() {
        // Two pixels side by side: 1 then 2.
        let picture = vec![1, 1, 1, 255, 2, 2, 2, 255];
        let (turned, width, height) = turn(picture.clone(), 2, 1, 90);
        assert_eq!((width, height), (1, 2));
        assert_eq!(turned, vec![1, 1, 1, 255, 2, 2, 2, 255], "the left pixel is on top after a clockwise turn");
        let (turned, width, height) = turn(picture.clone(), 2, 1, 180);
        assert_eq!((width, height, turned), (2, 1, vec![2, 2, 2, 255, 1, 1, 1, 255]));
        let (turned, _, _) = turn(picture.clone(), 2, 1, 270);
        assert_eq!(turned, vec![2, 2, 2, 255, 1, 1, 1, 255]);
        assert_eq!(turn(picture.clone(), 2, 1, 0).0, picture);
    }
}
