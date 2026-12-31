//! The second engine: pdfium-rs, PDFium rewritten in Rust.
//!
//! Its documents stay on one thread, so all of them live on a thread of their own, which is asked
//! from any other. It is younger than PDFium, and never the only one: whatever it does not answer
//! (a page it leaves out, one that takes too long, a panic) the caller asks of PDFium.

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use pdfium_rs::crates::fxcrt::{FloatRect, PointF, Rect};
use pdfium_rs::{Document, Page, Rotation, Target, Text};

use crate::common::{MAX_LINKS, PAGE_UNITS, Viewport, image_size, until_zero, warm_up_pdf};
use crate::unicode::to_utf8;
use crate::words::{Cut, LineBox, TOLERANCE, Words};
use crate::{Image, OpenError, OpenFailure, PageLink, PagePoint, PageRect, PixelOrder, PlacedLink, TextMatch, TextSelection};

/// How long a page may be drawn before PDFium draws it instead.
const DRAWING_TIME: Duration = Duration::from_secs(8);
/// How long an answer may take, with those asked for before it. After that the thread is given up.
const ANSWER_TIME: Duration = Duration::from_secs(20);
/// Deeply nested files take much stack. Memory that is not used costs nothing.
const STACK: usize = 64 << 20;

struct Shown {
    index: i32,
    page: Page,
    text: Option<Text>,
}

struct Open {
    document: Document,
    // The page used last: selecting text asks for the same one again and again.
    shown: Option<Shown>,
}

impl Open {
    fn page(&mut self, index: i32) -> Option<&mut Shown> {
        if self.shown.as_ref().is_none_or(|shown| shown.index != index) {
            self.shown = None;
            let page = self.document.page(usize::try_from(index).ok()?)?;
            self.shown = Some(Shown { index, page, text: None });
        }
        self.shown.as_mut()
    }
}

type Documents = HashMap<u64, Open>;
type Job = Box<dyn FnOnce(&mut Documents) + Send>;

/// The thread the documents are on.
#[derive(Clone)]
struct Worker {
    jobs: Sender<Job>,
    // Set when an answer did not come in time: nobody asks this thread again.
    given_up: Arc<AtomicBool>,
}

static WORKER: Mutex<Option<Worker>> = Mutex::new(None);

impl Worker {
    fn current() -> Option<Self> {
        let mut current = WORKER.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(worker) = current.as_ref().filter(|worker| !worker.given_up.load(Ordering::Relaxed)) {
            return Some(worker.clone());
        }
        let (jobs, received) = channel::<Job>();
        std::thread::Builder::new()
            .name("pdfium-rs".to_owned())
            .stack_size(STACK)
            .spawn(move || {
                let mut documents = Documents::new();
                for job in received {
                    job(&mut documents);
                }
            })
            .ok()?;
        let worker = Self { jobs, given_up: Arc::new(AtomicBool::new(false)) };
        *current = Some(worker.clone());
        Some(worker)
    }

    /// Runs `work` on the thread. None if it panicked, or did not end in time.
    fn ask<T: Send + 'static>(&self, id: u64, work: impl FnOnce(&mut Documents) -> T + Send + 'static) -> Option<T> {
        if self.given_up.load(Ordering::Relaxed) {
            return None;
        }
        let (answer, answered) = channel();
        self.jobs
            .send(Box::new(move |documents| {
                let result = catch_unwind(AssertUnwindSafe(|| work(documents)));
                if result.is_err() {
                    // It may be left half changed.
                    documents.remove(&id);
                }
                let _ = answer.send(result.ok());
            }))
            .ok()?;
        match answered.recv_timeout(ANSWER_TIME) {
            Ok(result) => result,
            Err(_) => {
                self.given_up.store(true, Ordering::Relaxed);
                None
            }
        }
    }
}

/// A document the engine has open. Every answer is None where PDFium is to be asked instead.
pub(crate) struct RustDocument {
    worker: Worker,
    id: u64,
    pages: i32,
    // Pages the engine gave no answer for, or that are PDFium's to draw.
    undrawn: Mutex<HashSet<i32>>,
    unread: Mutex<HashSet<i32>>,
}

impl Drop for RustDocument {
    fn drop(&mut self) {
        let id = self.id;
        // Nobody waits for it.
        let _ = self.worker.jobs.send(Box::new(move |documents| drop(documents.remove(&id))));
    }
}

fn contains(set: &Mutex<HashSet<i32>>, page: i32) -> bool {
    set.lock().unwrap_or_else(PoisonError::into_inner).contains(&page)
}

fn insert(set: &Mutex<HashSet<i32>>, page: i32) {
    set.lock().unwrap_or_else(PoisonError::into_inner).insert(page);
}

impl RustDocument {
    #[cfg(any(feature = "pdfium", test))]
    pub fn open(path: &Path, password: &str) -> Option<Self> {
        Self::try_open(path, password).ok()
    }

    /// The document, or why there is none.
    pub fn try_open(path: &Path, password: &str) -> Result<Self, OpenError> {
        let failed = |message: &str| OpenError { failure: OpenFailure::Failed, message: message.to_owned() };
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let worker = Worker::current().ok_or_else(|| failed("无法打开 PDF"))?;
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let (path, password) = (path.to_owned(), password.to_owned());
        let opened = worker.ask(id, move |documents| {
            let document = Document::open_with_password(path, &password).map_err(|error| match error {
                pdfium_rs::Error::Password if password.is_empty() =>
                    OpenError { failure: OpenFailure::PasswordMissing, message: "需要密码才能打开这个 PDF".to_owned() },
                pdfium_rs::Error::Password =>
                    OpenError { failure: OpenFailure::PasswordWrong, message: "密码不正确，请重新输入".to_owned() },
                pdfium_rs::Error::Io(_) => failed("找不到文件，或文件无法读取"),
                pdfium_rs::Error::Format => failed("文件不是有效的 PDF，或 PDF 已损坏"),
                pdfium_rs::Error::Encryption => failed("PDF 的安全设置不受支持"),
            })?;
            let pages = i32::try_from(document.page_count()).map_err(|_| failed("无法打开 PDF"))?;
            documents.insert(id, Open { document, shown: None });
            Ok(pages)
        });
        let pages = opened.ok_or_else(|| failed("无法打开 PDF"))??;
        Ok(Self { worker, id, pages, undrawn: Mutex::default(), unread: Mutex::default() })
    }

    pub fn page_count(&self) -> i32 {
        self.pages
    }

    /// What `read` makes of the document itself.
    #[cfg(not(feature = "pdfium"))]
    pub fn whole<T: Send + 'static>(&self, read: impl FnOnce(&Document) -> T + Send + 'static) -> Option<T> {
        let id = self.id;
        self.worker.ask(id, move |documents| documents.get(&id).map(|open| read(&open.document)))?
    }

    /// Whether the text of a page may be asked for.
    #[cfg(any(feature = "pdfium", test))]
    pub fn can_read(&self, page: i32) -> bool {
        (0..self.pages).contains(&page) && !contains(&self.unread, page)
    }

    /// Whether the engine draws a page as PDFium does.
    #[cfg(feature = "pdfium")]
    pub fn can_draw(&self, page: i32) -> bool {
        if contains(&self.undrawn, page) {
            return false;
        }
        let id = self.id;
        let drawn = self.worker.ask(id, move |documents| {
            documents.get_mut(&id).and_then(|open| open.page(page)).is_some_and(|shown| !needs_pdfium(&shown.page))
        });
        if drawn != Some(true) {
            insert(&self.undrawn, page);
        }
        drawn == Some(true)
    }

    /// The page with red first, `quarters` of a turn clockwise.
    pub fn render(&self, page: i32, viewport: Viewport, quarters: i32) -> Option<Image> {
        if contains(&self.undrawn, page) {
            return None;
        }
        let id = self.id;
        let given_up = self.worker.given_up.clone();
        let image = self.worker.ask(id, move |documents| {
            let page = &documents.get_mut(&id)?.page(page)?.page;
            if needs_pdfium(page) {
                return None;
            }
            let (width, height) = image_size(page.size(), quarters % 2 == 1, &viewport);
            let end = Instant::now() + DRAWING_TIME;
            let cancel = || given_up.load(Ordering::Relaxed) || Instant::now() >= end;
            let image = page.render(&pdfium_rs::RenderOptions {
                rotation: match quarters {
                    0 => Rotation::None,
                    1 => Rotation::Quarter,
                    2 => Rotation::Half,
                    _ => Rotation::ThreeQuarters,
                },
                cancel: Some(&cancel),
                ..pdfium_rs::RenderOptions::new(width as u32, height as u32)
            })?;
            Some(Image {
                width: image.width as u32,
                height: image.height as u32,
                pixels: image.pixels,
                order: PixelOrder::Rgba,
            })
        });
        if !matches!(image, Some(Some(_))) {
            insert(&self.undrawn, page);
        }
        image?
    }

    pub fn read<T: Send + 'static>(&self, page: i32, read: impl FnOnce(&RustText<'_>) -> T + Send + 'static) -> Option<T> {
        let id = self.id;
        let answer = self.worker.ask(id, move |documents| {
            let shown = documents.get_mut(&id)?.page(page)?;
            let text = shown.text.get_or_insert_with(|| shown.page.text());
            Some(read(&RustText { page: &shown.page, text }))
        });
        if !matches!(answer, Some(Some(_))) {
            insert(&self.unread, page);
        }
        answer?
    }

    pub fn search(&self, page: i32, wanted: &[u16]) -> Option<Vec<TextMatch>> {
        if wanted.is_empty() {
            return Some(Vec::new());
        }
        let wanted = wanted.to_vec();
        self.read(page, move |text| text.search(&wanted))
    }

    pub fn select(&self, page: i32, from: PagePoint, to: PagePoint, word: bool) -> Option<TextSelection> {
        self.read(page, move |text| text.select(from, to, word))
    }

    pub fn parts(&self, page: i32, cut: Cut) -> Option<Vec<TextSelection>> {
        self.read(page, move |text| text.parts(cut))
    }

    pub fn link_at(&self, page: i32, point: PagePoint) -> Option<Option<PageLink>> {
        let Some((mut link, position)) = self.read(page, move |text| text.link_at(point))? else { return Some(None) };
        if let Some(position) = position {
            let rect = FloatRect { left: position.x, bottom: position.y, right: position.x, top: position.y };
            let place = self.read(link.page, move |text| text.rect(&rect)).unwrap_or_default();
            (link.x, link.y) = (place.x.clamp(0.0, 1.0), place.y.clamp(0.0, 1.0));
        }
        Some(Some(link))
    }

    pub fn links(&self, page: i32) -> Option<Vec<PlacedLink>> {
        self.read(page, |text| text.links())
    }
}

/// Whether PDFium shows something on a page that this engine does not: the fields of a form.
fn needs_pdfium(page: &Page) -> bool {
    // Where there is no PDFium, the page without the fields is better than none.
    cfg!(feature = "pdfium") && page.inner().get_dict().get_array_for("Annots").is_some_and(|annotations| {
        (0..annotations.size())
            .filter_map(|index| annotations.get_dict_at(index))
            .any(|annotation| annotation.get_byte_string_for("Subtype") == "Widget")
    })
}

pub(crate) struct RustText<'a> {
    page: &'a Page,
    text: &'a Text,
}

/// The square on which positions are measured, as for PDFium.
const SQUARE: Rect = Rect { left: 0, top: 0, right: PAGE_UNITS, bottom: PAGE_UNITS };

impl RustText<'_> {
    fn rect(&self, rect: &FloatRect) -> PageRect {
        let device = |x, y| {
            let point = self.page.inner().page_to_device(&SQUARE, 0, PointF::new(x, y));
            (point.x.round() as i32, point.y.round() as i32)
        };
        let ((x0, y0), (x1, y1)) = (device(rect.left, rect.top), device(rect.right, rect.bottom));
        const UNIT: f32 = 1.0 / PAGE_UNITS as f32;
        PageRect {
            x: x0.min(x1) as f32 * UNIT,
            y: y0.min(y1) as f32 * UNIT,
            width: x1.wrapping_sub(x0).wrapping_abs() as f32 * UNIT,
            height: y1.wrapping_sub(y0).wrapping_abs() as f32 * UNIT,
        }
    }

    /// The link at a point, and the place on its page it leads to, in that page's own measure.
    fn link_at(&self, point: PagePoint) -> Option<(PageLink, Option<PointF>)> {
        let (x, y) = self.position(point);
        let position = PointF::new(x as f32, y as f32);
        // The last one is on top.
        let link = self.page.links().into_iter().rev().find(|link| link.rect.contains_point(position));
        if let Some(Target::Page { index, position }) = link.as_ref().and_then(|link| link.target.as_ref()) {
            let position = position.as_ref().map(|position| PointF::new(position.x, position.y));
            return Some((PageLink::page(i32::try_from(*index).ok()?, (0.0, 0.0)), position));
        }
        if let Some(link) = link.and_then(|link| leads(link.target?)) {
            return Some((link, None));
        }
        let written = self.text.web_links().into_iter().find(|link| {
            link.rects.iter().any(|rect| {
                !(x < f64::from(rect.left) || x > f64::from(rect.right) || y < f64::from(rect.bottom) || y > f64::from(rect.top))
            })
        })?;
        Some((PageLink::address(written.url), None))
    }

    fn links(&self) -> Vec<PlacedLink> {
        let mut links: Vec<PlacedLink> = self
            .page
            .links()
            .into_iter()
            .filter_map(|link| Some(PlacedLink { rects: vec![self.rect(&link.rect)], link: leads(link.target?)? }))
            .take(MAX_LINKS)
            .collect();
        for written in self.text.web_links() {
            let rects: Vec<_> = written.rects.iter().map(|rect| self.rect(rect)).collect();
            if links.len() < MAX_LINKS && !rects.is_empty()
                && !rects.iter().any(|rect| links.iter().any(|other| other.covers(rect)))
            {
                links.push(PlacedLink { rects, link: PageLink::address(written.url) });
            }
        }
        links
    }
}

fn leads(target: Target) -> Option<PageLink> {
    match target {
        Target::Page { index, .. } => Some(PageLink::page(i32::try_from(index).ok()?, (0.0, 0.0))),
        Target::Uri(address) => {
            let address = address.split('\0').next().unwrap_or_default();
            (!address.is_empty()).then(|| PageLink::address(address.to_owned()))
        }
    }
}

impl Words for RustText<'_> {
    fn count(&self) -> i32 {
        i32::try_from(self.text.char_count()).unwrap_or(i32::MAX)
    }

    fn unicode(&self, index: i32) -> u32 {
        usize::try_from(index).ok().and_then(|index| self.text.inner().get_unicode(index)).unwrap_or(0)
    }

    fn text(&self, start: i32, length: i32) -> Vec<u16> {
        let start = start.max(0);
        let length = length.min(self.count() - start);
        if length <= 0 {
            return Vec::new();
        }
        self.text.inner().get_text(start as usize, length as usize)
    }

    fn rects(&self, start: i32, length: i32) -> Vec<PageRect> {
        let (Ok(start), Ok(length)) = (usize::try_from(start), usize::try_from(length)) else {
            return Vec::new();
        };
        self.text.rects(start, length).iter().map(|rect| self.rect(rect)).collect()
    }

    fn position(&self, point: PagePoint) -> (f64, f64) {
        // Whole units, as PDFium takes them.
        let unit = |value: f32| ((value * PAGE_UNITS as f32) as i32) as f32;
        let position = self.page.inner().device_to_page(&SQUARE, 0, PointF::new(unit(point.x), unit(point.y)));
        (f64::from(position.x), f64::from(position.y))
    }

    fn index_at(&self, x: f64, y: f64) -> i32 {
        let index = self.text.inner().get_char_index_at_pos(x, y, TOLERANCE, TOLERANCE);
        index.and_then(|index| i32::try_from(index).ok()).unwrap_or(-1)
    }

    fn line_box(&self, index: i32) -> Option<LineBox> {
        let area = self.text.inner().get_loose_char_box(usize::try_from(index).ok()?)?;
        Some(LineBox { left: area.left, bottom: area.bottom, right: area.right, top: area.top })
    }

    fn shown(&self, area: &LineBox) -> PageRect {
        self.rect(&FloatRect { left: area.left, bottom: area.bottom, right: area.right, top: area.top })
    }

    fn font(&self, index: i32) -> (String, i32) {
        let found = usize::try_from(index).ok().and_then(|index| self.text.inner().get_font_info(index));
        found.map(|(name, flags)| (String::from_utf8_lossy(name.as_bytes()).into_owned(), flags as i32)).unwrap_or_default()
    }

    fn find(&self, wanted: &[u16]) -> Vec<(i32, i32)> {
        let mut find = self.text.inner().find_start(&to_utf8(until_zero(wanted)), Default::default(), Some(0));
        let mut found = Vec::new();
        while find.find_next() {
            found.push((find.get_cur_order(), find.get_matched_count()));
        }
        found
    }
}

/// Finds the fonts of the computer and draws a small page once, so that the first page of a
/// document does not wait for it.
pub(crate) fn warm_up() {
    let Some(worker) = Worker::current() else {
        return;
    };
    worker.ask(0, |_| {
        let document = Document::from_bytes(warm_up_pdf().into_bytes(), "").ok()?;
        document.page(0)?.render(&pdfium_rs::RenderOptions::new(64, 64))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_costs_the_document_and_not_the_thread() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/book.pdf");
        let (first, second) = (RustDocument::open(&file, "").unwrap(), RustDocument::open(&file, "").unwrap());
        assert_eq!(first.page_count(), 6);
        assert_eq!(first.worker.ask(first.id, |_| -> i32 { panic!("a panic of the test") }), None);
        // The first one is gone and says so, so that PDFium is asked; the second one goes on.
        assert!(first.search(1, &[b'a'.into()]).is_none());
        assert!(!first.can_read(1) && first.can_read(2));
        assert_eq!(second.search(1, &"golden".encode_utf16().collect::<Vec<_>>()).unwrap().len(), 1);
    }
}
