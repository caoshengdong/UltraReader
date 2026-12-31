//! An open PDF where there is no PDFium: pdfium-rs answers everything, or nobody does.

use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::common::*;
use crate::rust_engine::{RustDocument, warm_up};
use crate::unicode::to_utf16;
use crate::words::{Cut, Words};
use crate::{
    Answer, Engine, Field, Image, Mark, OutlineItem, PageColors, PageLink, PagePoint, PageRect, PageSize, PixelOrder,
    PlacedLink, SearchResults, TextMatch, TextSelection, apply_page_colors, darken, json,
};

/// Finds the fonts and draws a small page once, so that the first page of a document does not wait.
pub fn warm_up_renderer() {
    warm_up();
}

/// An open PDF. Dropping it closes the file.
pub struct Document {
    engine: RustDocument,
    path: PathBuf,
    // Where what the text names is. Read when it is first asked for.
    pub(crate) places: OnceLock<crate::refs::Places>,
}

impl std::fmt::Debug for Document {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Document").field("path", &self.path).finish_non_exhaustive()
    }
}

impl Document {
    /// Opens the PDF at `path`. An empty password is none.
    pub fn open(path: impl AsRef<Path>, password: &str) -> Result<Self, OpenError> {
        let path = path.as_ref();
        let engine = RustDocument::try_open(path, password)?;
        if engine.page_count() <= 0 {
            return Err(OpenError { failure: OpenFailure::Failed, message: "PDF 没有可以显示的页面".to_owned() });
        }
        Ok(Self { engine, path: path.to_owned(), places: OnceLock::new() })
    }

    pub fn engine(&self) -> Engine {
        Engine::PdfiumRs
    }

    /// There is no other engine to choose.
    pub fn set_engine(&self, _engine: Engine) {}

    pub fn engine_of_page(&self, _page: i32) -> Engine {
        Engine::PdfiumRs
    }

    /// The number of pages.
    pub fn page_count(&self) -> i32 {
        self.engine.page_count()
    }

    /// The title the document gives itself, or else the name of its file.
    pub fn title(&self) -> String {
        self.engine.whole(|document| document.title()).filter(|title| !title.is_empty())
            .unwrap_or_else(|| self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default())
    }

    /// What the document says of itself under a name such as `Author`, or an empty text.
    pub fn meta(&self, name: &CStr) -> String {
        let name = name.to_string_lossy().into_owned();
        self.engine.whole(move |document| document.information(&name)).unwrap_or_default()
    }

    /// Not told by this engine.
    pub fn version(&self) -> Option<String> {
        None
    }

    /// Whether the document asks for its pages to follow each other from right to left.
    pub fn right_to_left(&self) -> bool {
        self.engine
            .whole(|document| pdfium_rs::crates::fpdfdoc::ViewerPreferences::new(document.inner()).is_direction_r2l())
            .unwrap_or(false)
    }

    /// What the pages are called in the document (`iv`, `A-3`), or nothing where that is only
    /// their number.
    pub fn labels(&self) -> Vec<String> {
        let labels: Vec<String> = self.engine
            .whole(|document| (0..document.page_count()).map(|page| document.page_label(page).unwrap_or_default()).collect())
            .unwrap_or_default();
        let plain = labels.iter().enumerate().all(|(page, label)| label.is_empty() || *label == (page + 1).to_string());
        if plain { Vec::new() } else { labels }
    }

    /// The file the document was opened from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The size of every page in points.
    pub fn page_sizes(&self) -> Vec<PageSize> {
        let letter = PageSize { width: 612.0, height: 792.0 };
        self.engine
            .whole(move |document| {
                (0..document.page_count())
                    .map(|page| {
                        document.page_size(page).filter(|(width, height)| *width > 0.0 && *height > 0.0)
                            .map_or(letter, |(width, height)| PageSize { width, height })
                    })
                    .collect()
            })
            .unwrap_or_else(|| vec![letter; self.page_count().max(0) as usize])
    }

    /// The page on white paper, opaque, as large as fits into the viewport, times `zoom` (0.5 to
    /// 4) and `pixel_ratio`. `rotation` is in degrees clockwise.
    #[allow(clippy::too_many_arguments)]
    pub fn render(&self, page: i32, viewport_width: i32, viewport_height: i32, rotation: i32, zoom: f32,
                  pixel_ratio: f32, order: PixelOrder) -> Result<Image, String> {
        if !(0..self.page_count()).contains(&page) {
            return Err("没有可渲染的 PDF 页面".to_owned());
        }
        let viewport = Viewport { width: viewport_width, height: viewport_height, zoom, pixel_ratio };
        let mut image = self.engine.render(page, viewport, rotation.rem_euclid(360) / 90).ok_or("PDF 渲染失败")?;
        if order == PixelOrder::Bgra {
            image.pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
            image.order = order;
        }
        Ok(image)
    }

    /// The page as the interface shows it: red first, at the size that fits, in the page colors of
    /// that number (see [`PageColors::from_index`]), to which 256 is added for each step its text is made
    /// darker (see [`crate::darken`]), up to 3.
    pub fn render_page(&self, page: i32, viewport_width: i32, viewport_height: i32, rotation: i32,
                       pixel_ratio: f32, colors: i32) -> Result<Image, String> {
        let mut image =
            self.render(page, viewport_width, viewport_height, rotation, 1.0, pixel_ratio, PixelOrder::Rgba)?;
        darken(&mut image.pixels, (colors.max(0) >> 8 & 3) as u32);
        apply_page_colors(&mut image, PageColors::from_index(colors.max(0) & 0xff));
        Ok(image)
    }

    /// The headings of the document in reading order.
    pub fn outline(&self) -> Vec<OutlineItem> {
        self.engine
            .whole(|document| {
                document.outline().into_iter().take(MAXIMUM_OUTLINE_ITEMS)
                    .filter(|item| item.depth <= MAXIMUM_OUTLINE_DEPTH as usize)
                    .map(|item| OutlineItem {
                        title: item.title,
                        page: match item.target {
                            Some(pdfium_rs::Target::Page { index, .. }) => i32::try_from(index).unwrap_or(-1),
                            _ => -1,
                        },
                        depth: item.depth as i32,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Where `query` is on a page, whatever its case.
    pub fn search(&self, page: i32, query: &str) -> Vec<TextMatch> {
        self.engine.search(page, &to_utf16(query.as_bytes())).unwrap_or_default()
    }

    /// Searches from `page` on for as long as `time` allows, and one page at the least.
    pub fn search_from(&self, query: &str, page: i32, time: Duration) -> SearchResults {
        let end = Instant::now() + time;
        let mut matches = Vec::new();
        let mut page = page.max(0);
        loop {
            matches.extend(self.search(page, query).into_iter().map(|found| (page, found)));
            page = page.saturating_add(1);
            if page >= self.page_count() || Instant::now() >= end {
                break;
            }
        }
        SearchResults { matches, next: page }
    }

    /// What `read` makes of the text of a page.
    pub(crate) fn with_text<T: Send + 'static>(&self, page: i32, read: impl FnOnce(&dyn Words) -> T + Send + 'static) -> Option<T> {
        self.engine.read(page, move |text| read(text))
    }

    /// The text between two points in reading order, or the word at the first one. A point with
    /// x below 0 stands for the start of the page, one with x above 1 for its end.
    pub fn select(&self, page: i32, from: PagePoint, to: PagePoint, word: bool) -> TextSelection {
        self.engine.select(page, from, to, word).unwrap_or_default()
    }

    /// The parts that `cut` divides the text of a page into, in reading order.
    pub fn parts(&self, page: i32, cut: Cut) -> Vec<TextSelection> {
        self.engine.parts(page, cut).unwrap_or_default()
    }

    /// The part of a page that is not empty paper, with a little room around it. None for an
    /// empty page.
    pub fn content_box(&self, page: i32) -> Option<PageRect> {
        let image = self.render(page, 240, 240, 0, 1.0, 1.0, PixelOrder::Bgra).ok()?;
        printed_area(&image)
    }

    /// Only asked for to find the source of a document, which is not on a phone.
    pub fn on_sheet(&self, _page: i32, _point: PagePoint) -> Option<(f64, f64)> {
        None
    }

    /// The link at a point of a page: one of the document's own, or else an address written in
    /// the text.
    pub fn link_at(&self, page: i32, point: PagePoint) -> Option<PageLink> {
        self.engine.link_at(page, point).flatten()
    }

    /// The links of a page, for showing where they are.
    pub fn links(&self, page: i32) -> Vec<PlacedLink> {
        self.engine.links(page).unwrap_or_default()
    }

    /// The fields of a form are not known here.
    pub fn has_form(&self) -> bool {
        false
    }

    pub fn fields(&self, _page: i32) -> Vec<Field> {
        Vec::new()
    }

    pub fn fill(&self, _page: i32, _index: i32, _answer: &Answer) -> Result<(), String> {
        Err("无法填写这一栏".to_owned())
    }

    pub fn save_with_marks(&self, _marks: &[Mark], _target: &Path) -> Result<(), String> {
        Err("无法把批注写入 PDF".to_owned())
    }

    /// [`Document::outline`] as JSON.
    pub fn outline_json(&self) -> String {
        json::outline(&self.outline())
    }

    /// [`Document::search_from`] as JSON.
    pub fn search_json(&self, query: &str, page: i32) -> String {
        json::search(&self.search_from(query, page, SEARCH_TIME))
    }

    /// [`Document::select`] as JSON.
    pub fn select_json(&self, page: i32, from_x: f32, from_y: f32, to_x: f32, to_y: f32, word: bool) -> String {
        json::selection(&self.select(page, PagePoint::new(from_x, from_y), PagePoint::new(to_x, to_y), word))
    }

    /// [`Document::links`] as JSON.
    pub fn links_json(&self, page: i32) -> String {
        json::links(&self.links(page))
    }

    /// [`Document::link_at`] as JSON.
    pub fn link_json(&self, page: i32, x: f32, y: f32) -> String {
        json::link(self.link_at(page, PagePoint::new(x, y)).as_ref())
    }

    /// [`Document::content_box`] as JSON.
    pub fn content_box_json(&self, page: i32) -> String {
        json::content_box(self.content_box(page).as_ref())
    }
}
