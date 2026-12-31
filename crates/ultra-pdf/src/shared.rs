//! The one document of the process, for an application that shows one at a time: what
//! `ultra_pdf_open` and its companions were. Every function may be called from any thread.
//!
//! A call works on the document that was open when it began, and that document stays alive
//! until the call ends, whatever is opened or closed meanwhile.

use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::{Document, Engine, Image, OpenError, PagePoint, PageSize, SearchResults, TextSelection, json};

struct Open {
    document: Arc<Document>,
    // Read once when the document is opened: both are asked for often.
    sizes: Vec<PageSize>,
    title: String,
}

static OPEN: Mutex<Option<Open>> = Mutex::new(None);
static ENGINE: AtomicU8 = AtomicU8::new(0);

fn open_now<T>(read: impl FnOnce(Option<&Open>) -> T) -> T {
    read(OPEN.lock().unwrap_or_else(PoisonError::into_inner).as_ref())
}

/// The open document, if there is one.
pub fn document() -> Option<Arc<Document>> {
    open_now(|open| open.map(|open| open.document.clone()))
}

/// Opens the PDF at `path` in place of the open document. An open document stays open when
/// another one cannot be opened. An empty password is none.
pub fn open(path: impl AsRef<Path>, password: &str) -> Result<(), OpenError> {
    let document = Document::open(path, password)?;
    document.set_engine(engine());
    let opened = Open { sizes: document.page_sizes(), title: document.title(), document: Arc::new(document) };
    let before = OPEN.lock().unwrap_or_else(PoisonError::into_inner).replace(opened);
    // Closed here, where nothing waits for it.
    drop(before);
    Ok(())
}

/// The engine for the open document and those opened later.
pub fn engine() -> Engine {
    Engine::from_index(ENGINE.load(Ordering::Relaxed).into())
}

/// Chooses the engine, also for the open document. Call it from a thread that may wait: the first
/// time, an engine finds the fonts of the computer.
pub fn set_engine(engine: Engine) {
    ENGINE.store(engine as u8, Ordering::Relaxed);
    if engine == Engine::PdfiumRs {
        crate::rust_engine::warm_up();
    }
    if let Some(document) = document() {
        document.set_engine(engine);
    }
}

/// Closes the open document.
pub fn close() {
    let before = OPEN.lock().unwrap_or_else(PoisonError::into_inner).take();
    drop(before);
}

/// Draws a small page once, so that the first page of a document does not wait. Call it from
/// another thread when the application starts.
pub fn warm() {
    crate::warm_up_renderer();
}

/// The number of pages, 0 without a document.
pub fn page_count() -> i32 {
    open_now(|open| open.map_or(0, |open| open.sizes.len() as i32))
}

/// The title of the document, empty without one.
pub fn title() -> String {
    open_now(|open| open.map(|open| open.title.clone()).unwrap_or_default())
}

/// What the pages are called, where that is not only their number.
pub fn labels() -> Vec<String> {
    document().map_or_else(Vec::new, |document| document.labels())
}

/// Whether the pages follow each other from right to left.
pub fn right_to_left() -> bool {
    document().is_some_and(|document| document.right_to_left())
}

/// What the open document says of itself: names as in its file, such as `Author`, and texts.
pub fn about() -> Vec<(&'static str, String)> {
    let Some(document) = document() else { return Vec::new() };
    let mut about: Vec<(&'static str, String)> = [
        ("Title", c"Title"), ("Author", c"Author"), ("Subject", c"Subject"), ("Keywords", c"Keywords"), ("Creator", c"Creator"),
        ("Producer", c"Producer"), ("CreationDate", c"CreationDate"), ("ModDate", c"ModDate"),
    ].into_iter().map(|(name, key)| (name, document.meta(key))).collect();
    about.push(("Version", document.version().unwrap_or_default()));
    about.retain(|(_, text)| !text.trim().is_empty());
    about
}

/// The size of a page in points.
pub fn page_size(page: i32) -> Option<PageSize> {
    open_now(|open| usize::try_from(page).ok().and_then(|page| open?.sizes.get(page).copied()))
}

/// The size of every page in points.
pub fn page_sizes() -> Vec<PageSize> {
    open_now(|open| open.map(|open| open.sizes.clone()).unwrap_or_default())
}

/// `[{"title","page","depth"}]`, pages from 0 and -1 for a heading without one.
pub fn outline_json() -> String {
    document().map_or_else(|| json::outline(&[]), |document| document.outline_json())
}

/// An outline made from the headings of the document, as [`outline_json`] gives one, or `[]`. It
/// takes `time` at the most, and ends early with `[]` once another document is open.
pub fn headings_json(time: std::time::Duration) -> String {
    let Some(document) = document() else { return json::outline(&[]) };
    let open = || self::document().is_some_and(|now| Arc::ptr_eq(&now, &document));
    json::outline(&document.headings(std::time::Instant::now() + time, open))
}

/// Searches from `page` on for a short time, so that pages can be drawn in between.
/// `{"matches": [{"page","before","text","after","rects"}], "next": the page to go on with}`
pub fn search_json(query: &str, page: i32) -> String {
    document().map_or_else(
        || json::search(&SearchResults { matches: Vec::new(), next: page.max(0).saturating_add(1) }),
        |document| document.search_json(query, page),
    )
}

/// `{"text","rects"}` between two points of a page, or for the word at the first one.
pub fn select_json(page: i32, from_x: f32, from_y: f32, to_x: f32, to_y: f32, word: bool) -> String {
    document().map_or_else(
        || json::selection(&TextSelection::default()),
        |document| document.select_json(page, from_x, from_y, to_x, to_y, word),
    )
}

/// The parts that `cut` divides the text of a page into, in reading order.
pub fn parts(page: i32, cut: crate::Cut) -> Vec<crate::TextSelection> {
    document().map_or_else(Vec::new, |document| document.parts(page, cut))
}

/// The links of a page. Where it has none to other pages, what its text names leads there too:
/// a figure, a table, an equation, an entry of the bibliography.
fn all_links(document: &Document, page: i32) -> Vec<crate::PlacedLink> {
    let mut links = document.links(page);
    if !links.iter().any(|link| link.link.page >= 0) {
        links.extend(document.references(page));
    }
    links
}

/// `[{"rects","page","address"}]`: the links of a page, for showing where they are.
pub fn links_json(page: i32) -> String {
    let Some(document) = document() else { return json::links(&[]) };
    json::links(&all_links(&document, page))
}

/// `{"page","address","y"}`, or `null` where there is no link.
pub fn link_json(page: i32, x: f32, y: f32) -> String {
    let Some(document) = document() else { return json::link(None) };
    let link = document.link_at(page, PagePoint::new(x, y)).or_else(|| {
        let named = all_links(&document, page).into_iter().rev().find(|link| link.link.page >= 0 && link.rects.iter().any(|rect| x >= rect.x && x <= rect.x + rect.width && y >= rect.y && y <= rect.y + rect.height));
        named.map(|link| link.link)
    });
    json::link(link.as_ref())
}

/// `{"x","y","width","height"}` of what is printed on a page, 0..1, or `null` for an empty page.
pub fn content_box_json(page: i32) -> String {
    document().map_or_else(|| json::content_box(None), |document| document.content_box_json(page))
}

/// `[{"x","y","width","height"}]`: the columns of a page and what goes over all of them, in reading order.
pub fn reading_parts_json(page: i32) -> String {
    document().map_or_else(|| "[]".to_owned(), |document| document.reading_parts_json(page))
}

/// RGBA pixels of a page in the page colors of that number: 0 original, 1 sepia, 2 dark. A page
/// too large for the limits comes with fewer pixels than asked for.
pub fn render(page: i32, viewport_width: i32, viewport_height: i32, rotation: i32, pixel_ratio: f32,
              colors: i32) -> Result<Image, String> {
    match document() {
        Some(document) => document.render_page(page, viewport_width, viewport_height, rotation, pixel_ratio, colors),
        None => Err("没有可渲染的 PDF 页面".to_owned()),
    }
}
