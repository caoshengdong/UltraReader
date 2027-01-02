use std::ffi::{CStr, CString, c_char, c_int};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nsh_core::file_dialog::{FileFilter, OpenDialog, SaveDialog};
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

use ultra_pdf::{OpenFailure, shared as pdf};

#[cfg(target_os = "ios")]
use no_camera::*;
#[cfg(target_os = "ios")]
use phone::speech as system_voice;
#[cfg(not(target_os = "ios"))]
use speech_program as system_voice;

mod books;
mod knowledge;
#[cfg(target_os = "ios")]
mod no_camera;
mod print;
mod shelf;
mod source;
#[cfg(target_os = "ios")]
mod phone;
mod speech;
#[cfg(not(target_os = "ios"))]
mod speech_program;
mod voices;
mod sync;
mod words;

/// Mirrors `UltraImage` in `src/ffi.cpp`: keep both in the same order.
#[repr(C)]
struct RawImage {
    data: *mut u8,
    width: c_int,
    height: c_int,
    size: usize,
}

impl Default for RawImage {
    fn default() -> Self {
        Self { data: std::ptr::null_mut(), width: 0, height: 0, size: 0 }
    }
}

unsafe impl Send for RawImage {}

/// Mirrors `UltraGesture` in `src/ffi.cpp`: keep both in the same order.
#[repr(C)]
struct RawGesture {
    event: c_int,
    source: c_int,
    mode: c_int,
    hold_direction: c_int,
    hand_x: f32,
    hand_y: f32,
    hold_progress: f32,
    turn_progress: f32,
    scroll_delta: f32,
    zoom_delta: f32,
    pointer_x: f32,
    pointer_y: f32,
    aspect: f32,
    landmarks: [f32; 42],
    hand_visible: bool,
    awaiting_second_pinch: bool,
    has_preview: bool,
}

#[cfg(test)]
unsafe extern "C" {
    fn ultra_image_size() -> usize;
    fn ultra_gesture_size() -> usize;
}

#[cfg(not(target_os = "ios"))]
unsafe extern "C" {
    fn ultra_image_free(image: *mut RawImage);
    fn ultra_gesture_start(palm: *const c_char, landmark: *const c_char,
                           sensitivity: f32, preview: bool,
                           camera: *const c_char) -> bool;
    fn ultra_gesture_stop();
    fn ultra_gesture_poll(output: *mut RawGesture) -> bool;
    fn ultra_gesture_status() -> *const c_char;
    fn ultra_gesture_camera() -> *const c_char;
    fn ultra_gesture_cameras() -> *const c_char;
    fn ultra_gesture_select_camera(name: *const c_char);
    fn ultra_gesture_preview(output: *mut RawImage) -> bool;
    fn ultra_gesture_sensitivity(sensitivity: f32);
    fn ultra_gesture_allow(kinds: u32);
    fn ultra_gesture_rotation(degrees: c_int);
    fn ultra_screen_turn(x: f64, y: f64) -> c_int;
    fn ultra_gesture_reset();
    fn ultra_gesture_recording() -> *const c_char;
    fn ultra_gesture_record(directory: *const c_char);
    fn ultra_gesture_label(label: *const c_char);
}

fn error(pointer: *const c_char, fallback: &str) -> String {
    if pointer.is_null() {
        fallback.to_owned()
    } else {
        unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned()
    }
}

fn path(value: &str) -> Result<CString, String> {
    CString::new(value).map_err(|_| "路径包含无效字符".to_owned())
}

/// Names a document by its content, so that a moved or renamed file is still the same one.
fn fingerprint(file: &str) -> String {
    use std::io::{Read, Seek, SeekFrom};
    const PART: u64 = 64 * 1024;
    let mut bytes = Vec::new();
    let mut size = 0;
    if let Ok(mut input) = std::fs::File::open(file) {
        size = input.metadata().map(|data| data.len()).unwrap_or(0);
        let _ = input.by_ref().take(PART).read_to_end(&mut bytes);
        if size > PART && input.seek(SeekFrom::Start(PART.max(size.saturating_sub(PART)))).is_ok() {
            let _ = input.take(PART).read_to_end(&mut bytes);
        }
    }
    // FNV-1a: the same on every computer and in every version.
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{size:x}-{hash:016x}")
}

/// The document that is open, by its fingerprint.
static SHOWN: Mutex<String> = Mutex::new(String::new());

/// Whether the file says of itself that it is a PDF.
fn is_pdf(file: &str) -> bool {
    use std::io::Read;
    let mut start = Vec::new();
    let read = std::fs::File::open(file).and_then(|input| input.take(1024).read_to_end(&mut start));
    read.is_ok() && start.windows(5).any(|bytes| bytes == b"%PDF-")
}

/// The pages of the document before are of no use any more.
fn forget_pages() {
    DOCUMENT.fetch_add(1, Ordering::Relaxed);
    PAGES.lock().unwrap().clear();
}

fn expect_layout(typeset: &str) {
    if let Ok(wanted) = serde_json::from_str(typeset) {
        books::expect(&wanted);
    }
}

/// While another document takes the place of the one before, neither is shown: what reads its text must know.
fn open_file(source: &str, password: &str) -> Result<String, String> {
    let before = std::mem::take(&mut *SHOWN.lock().unwrap());
    let opened = open_shown(source, password);
    let mut shown = SHOWN.lock().unwrap();
    if shown.is_empty() {
        *shown = before;
    }
    opened
}

fn open_shown(source: &str, password: &str) -> Result<String, String> {
    if !is_pdf(source) && books::reads(source) {
        let book = books::open(source)?;
        forget_pages();
        let name = Path::new(source).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        let id = fingerprint(source);
        SHOWN.lock().unwrap().clone_from(&id);
        return Ok(book.describe(&id, &name).to_string());
    }
    if let Err(failure) = pdf::open(source, password) {
        return match failure.failure {
            // A locked document is no failure: the reader is asked for its password.
            OpenFailure::PasswordMissing => Ok(serde_json::json!({"locked": "missing"}).to_string()),
            OpenFailure::PasswordWrong => Ok(serde_json::json!({"locked": "wrong"}).to_string()),
            OpenFailure::Failed if failure.message.is_empty() => Err("无法打开 PDF".to_owned()),
            OpenFailure::Failed => Err(failure.message),
        };
    }
    let title = pdf::title();
    let pages: Vec<serde_json::Value> = pdf::page_sizes().iter()
        .map(|size| serde_json::json!({"width": size.width, "height": size.height})).collect();
    let outline: serde_json::Value = serde_json::from_str(&pdf::outline_json())
        .unwrap_or_else(|_| serde_json::json!([]));
    books::close();
    forget_pages();
    let id = fingerprint(source);
    SHOWN.lock().unwrap().clone_from(&id);
    Ok(serde_json::json!({"id": id, "title": title, "pages": pages, "outline": outline, "kind": "pdf",
        "labels": pdf::labels(), "rightToLeft": pdf::right_to_left(),
        "source": source::beside(Path::new(source)).is_some(),
        "form": pdf::document().is_some_and(|document| document.has_form())}).to_string())
}

fn fields_json(fields: &[ultra_pdf::Field]) -> serde_json::Value {
    use ultra_pdf::FieldKind;
    fields.iter().map(|field| serde_json::json!({
        "index": field.index,
        "kind": match field.kind {
            FieldKind::Text => "text", FieldKind::Check => "check", FieldKind::Radio => "radio", FieldKind::Choice => "choice", FieldKind::List => "list",
        },
        "rect": {"x": field.rect.x, "y": field.rect.y, "width": field.rect.width, "height": field.rect.height},
        "label": field.label, "value": field.value, "options": field.options, "chosen": field.chosen, "checked": field.checked,
        "multiline": field.multiline, "secret": field.secret, "editable": field.editable, "several": field.several, "most": field.most,
    })).collect()
}

/// What to fill in, as `Pdf::fill` takes it.
fn answers_of(json: &str) -> Result<Vec<(i32, i32, ultra_pdf::Answer)>, String> {
    use ultra_pdf::Answer;
    let answers: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|error| error.to_string())?;
    Ok(answers.iter().filter_map(|item| {
        let answer = &item["answer"];
        let answer = answer["text"].as_str().map(|text| Answer::Text(text.to_owned()))
            .or_else(|| answer["checked"].as_bool().map(Answer::Checked))
            .or_else(|| Some(Answer::Chosen(answer["chosen"].as_array()?.iter().filter_map(|at| Some(at.as_u64()? as usize)).collect())))?;
        Some((item["page"].as_i64()? as i32, item["field"].as_i64()? as i32, answer))
    }).collect())
}

/// The camera preview as a PNG data URI, from its RGB pixels.
fn png_data_uri(mut image: RawImage) -> Result<String, String> {
    if image.data.is_null() || image.width <= 0 || image.height <= 0 {
        return Err("原生渲染器返回了空图像".to_owned());
    }
    let pixels = unsafe { std::slice::from_raw_parts(image.data, image.size) };
    let mut rgba = Vec::with_capacity(image.width as usize * image.height as usize * 4);
    for pixel in pixels.chunks_exact(3) {
        rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
    }
    unsafe { ultra_image_free(&mut image) };

    let mut encoded = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut encoded, image.width as u32, image.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
    }
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(encoded)))
}

/// What a rendered page depends on.
#[derive(Clone, Copy, PartialEq)]
struct PageKey {
    /// Counts the documents opened: a page of the one before is another page.
    document: u64,
    page: u32,
    width: u32,
    height: u32,
    rotation: u32,
    pixel_ratio: f32,
    colors: u32,
}

#[derive(Clone)]
struct RenderedPage {
    source: ImageSrc,
    width: u32,
    height: u32,
    bytes: usize,
}

/// The pages drawn last, the latest at the end, so that turning to a neighbor or back shows at once.
static PAGES: Mutex<Vec<(PageKey, RenderedPage)>> = Mutex::new(Vec::new());
/// The pages being drawn, so that nobody draws one of them a second time.
static DRAWING: Mutex<Vec<PageKey>> = Mutex::new(Vec::new());
static DRAWN: Condvar = Condvar::new();
static DOCUMENT: AtomicU64 = AtomicU64::new(0);
/// Thumbnails are small: this is a few pages at the size of the window, or one on a large screen.
const PAGE_CACHE_BYTES: usize = if cfg!(target_os = "ios") { 72 << 20 } else { 320 << 20 };

fn cached_page(key: &PageKey) -> Option<RenderedPage> {
    let mut pages = PAGES.lock().unwrap();
    let at = pages.iter().position(|(known, _)| known == key)?;
    let found = pages.remove(at);
    pages.push(found.clone());
    Some(found.1)
}

/// Draws a page, or returns it as it was drawn before.
fn rendered_page(key: PageKey) -> Result<RenderedPage, String> {
    {
        let mut drawing = DRAWING.lock().unwrap();
        while drawing.contains(&key) {
            drawing = DRAWN.wait(drawing).unwrap();
        }
        if let Some(page) = cached_page(&key) {
            return Ok(page);
        }
        drawing.push(key);
    }
    let result = draw_page(&key).inspect(|page| {
        // A page drawn for a document that was closed meanwhile is of no use to the next one.
        if key.document != DOCUMENT.load(Ordering::Relaxed) {
            return;
        }
        let mut pages = PAGES.lock().unwrap();
        pages.push((key, page.clone()));
        let mut held: usize = pages.iter().map(|(_, page)| page.bytes).sum();
        while held > PAGE_CACHE_BYTES && pages.len() > 1 {
            held -= pages.remove(0).1.bytes;
        }
    });
    DRAWING.lock().unwrap().retain(|other| other != &key);
    DRAWN.notify_all();
    result
}

/// A part of a page of the open document as the `data:` address of a PNG.
fn part_of_page(page: u32, [x, y, width, height]: [f64; 4], scale: f64, turn: u32) -> Result<String, String> {
    const LONGEST: f64 = 6000.0;
    let book = books::current();
    let (wide, high) = match &book {
        Some(book) => book.page_size(page).ok_or("没有这一页")?,
        None => pdf::document().and_then(|document| document.page_sizes().get(page as usize).map(|size| (size.width, size.height))).ok_or("没有这一页")?,
    };
    let (wide, high) = (f64::from(wide), f64::from(high));
    let scale = scale.clamp(0.1, 10.0).min(LONGEST / wide.max(high));
    let (wide, high) = ((wide * scale).round().max(1.0) as u32, (high * scale).round().max(1.0) as u32);
    let (pixels, wide, high) = match book {
        Some(book) => book.render(page, wide, high, 0, 1.0, 0)?,
        None => {
            let image = pdf::render(page as i32, wide as i32, high as i32, 0, 1.0, 0)?;
            (image.pixels.as_slice().to_vec(), image.width, image.height)
        }
    };
    let png = part_as_png(&pixels, wide, high, [x, y, width, height], turn)?;
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

/// A part of an image, given in 0..1 of it, as a PNG. It is turned clockwise by `turn` degrees, as the page is.
fn part_as_png(pixels: &[u8], wide: u32, high: u32, [x, y, width, height]: [f64; 4], turn: u32) -> Result<Vec<u8>, String> {
    let edge = |share: f64, size: u32| (share.clamp(0.0, 1.0) * f64::from(size)).round() as u32;
    let (left, top) = (edge(x, wide), edge(y, high));
    let (right, bottom) = (edge(x + width, wide), edge(y + height, high));
    if right <= left || bottom <= top {
        return Err("区域太小".to_owned());
    }
    let part: Vec<u8> = (top..bottom).flat_map(|row| {
        let start = (row as usize * wide as usize + left as usize) * 4;
        pixels[start..start + (right - left) as usize * 4].iter().copied()
    }).collect();
    let (wide, high) = (right - left, bottom - top);
    let (part, wide, high) = books::turn(part, wide, high, turn);
    shelf::png_of(part, wide, high)
}

/// Writes a file so that the one that was there is only replaced once the new one is complete.
fn write_whole(path: &Path, content: &[u8]) -> Result<(), String> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let name = path.file_name().ok_or("文件名不正确")?.to_string_lossy().into_owned();
    let started = path.with_file_name(format!(".{name}.part"));
    let written = std::fs::write(&started, content).and_then(|()| {
        if let Ok(data) = std::fs::metadata(&path) {
            std::fs::set_permissions(&started, data.permissions())?;
        }
        std::fs::rename(&started, &path)
    });
    written.map_err(|error| {
        let _ = std::fs::remove_file(&started);
        error.to_string()
    })
}

/// Shows a file in the file manager, or opens it with the system's program for it.
fn outside(path: &std::path::Path, show: bool) -> Result<(), String> {
    if !path.is_absolute() || !path.exists() {
        return Err("找不到文件".to_owned());
    }
    let run = |program: &str, arguments: &[&std::ffi::OsStr]| {
        std::process::Command::new(program).args(arguments).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null()).status().is_ok_and(|status| status.success())
    };
    let done = if cfg!(target_os = "macos") {
        if show { run("open", &["-R".as_ref(), path.as_os_str()]) } else { run("open", &[path.as_os_str()]) }
    } else if show {
        // The file manager marks the file when it can; else its folder is opened.
        let uri = format!("array:string:file://{}", uri_path(path));
        run("dbus-send", &["--session".as_ref(), "--print-reply".as_ref(), "--dest=org.freedesktop.FileManager1".as_ref(), "/org/freedesktop/FileManager1".as_ref(),
                           "org.freedesktop.FileManager1.ShowItems".as_ref(), uri.as_ref(), "string:".as_ref()])
            || path.parent().is_some_and(|folder| run("xdg-open", &[folder.as_os_str()]))
    } else {
        run("xdg-open", &[path.as_os_str()])
    };
    if done { Ok(()) } else { Err("系统没有能打开它的程序".to_owned()) }
}

/// A path as it is written in an address. A comma would part it in the list `dbus-send` reads.
fn uri_path(path: &std::path::Path) -> String {
    path.to_string_lossy().bytes().map(|byte| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
        _ => format!("%{byte:02X}"),
    }).collect()
}

/// Draws a page of the open document: a book lays its pages out here, a PDF is drawn by PDFium.
fn draw_page(key: &PageKey) -> Result<RenderedPage, String> {
    if let Some(book) = books::current() {
        let (pixels, width, height) =
            book.render(key.page, key.width, key.height, key.rotation, key.pixel_ratio, key.colors)?;
        let bytes = pixels.len();
        return Ok(RenderedPage { source: ImageSrc::rgba(width, height, pixels), width, height, bytes });
    }
    // PDFium draws into the pixels that are shown: a page on a large screen is tens of megabytes,
    // and every copy of it takes longer than drawing it.
    let image = pdf::render(key.page as i32, key.width as i32, key.height as i32, key.rotation as i32,
                            key.pixel_ratio, key.colors as i32)
        .map_err(|message| if message.is_empty() { "页面渲染失败".to_owned() } else { message })?;
    if image.width == 0 || image.height == 0 {
        return Err("页面渲染失败".to_owned());
    }
    let (width, height, bytes) = (image.width, image.height, image.pixels.len());
    Ok(RenderedPage { source: ImageSrc::rgba(width, height, image), width, height, bytes })
}

fn page_key(page: u32, width: f64, height: f64, rotation: u32, pixel_ratio: f64, colors: u32) -> PageKey {
    PageKey {
        document: DOCUMENT.load(Ordering::Relaxed),
        page,
        width: width.round().clamp(1.0, 100_000.0) as u32,
        height: height.round().clamp(1.0, 100_000.0) as u32,
        rotation,
        pixel_ratio: if pixel_ratio > 0.0 { pixel_ratio as f32 } else { 1.0 },
        colors,
    }
}

/// The props of [`PageImage`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct PageImageProps {
    /// The page, from 0.
    pub page: Prop<u32>,
    /// The width of the place for the page, in points. The page is drawn as large as fits into it.
    pub width: Prop<f64>,
    /// The height of the place for the page, in points.
    pub height: Prop<f64>,
    /// 0, 90, 180 or 270 degrees clockwise.
    #[prop(default)]
    pub rotation: Prop<u32>,
    /// Device pixels per point (default 1).
    #[prop(default)]
    pub pixel_ratio: Prop<f64>,
    /// 0 original, 1 sepia, 2 dark; and 256 for each step the text of a PDF is made darker.
    #[prop(default)]
    pub colors: Prop<u32>,
    /// Changes when another document is opened, so that its page is drawn.
    #[prop(default)]
    pub version: Prop<u32>,
}

/// The events of a [`PageImage`].
#[derive(Debug, Clone, PartialEq, Event)]
pub enum PageImageEvent {
    /// The page is drawn: its size in pixels.
    #[args(width, height)]
    Load(u32, u32),
    /// The page could not be drawn.
    #[args(message)]
    Error(SharedString),
}

/// A page of the open document, drawn off the UI thread and shown as it was drawn: its pixels
/// are not encoded, copied or sent through JS. It fills its box (`style` sizes it) and keeps
/// showing what it showed while the page is drawn anew, at another size for example.
#[component]
pub fn PageImage(props: PageImageProps, cx: Scope<PageImageEvent>) -> impl IntoElement {
    // Nothing until the page is drawn for the first time: a picture without a source is one that
    // failed to load, and is logged as such.
    let shown = signal(None::<ImageSrc>);
    effect(move || {
        props.version.get();
        let key = page_key(props.page.get(), props.width.get(), props.height.get(), props.rotation.get(),
                           props.pixel_ratio.get(), props.colors.get());
        // The task ends when a prop changes: only the latest page is shown.
        spawn(async move {
            match blocking(move || rendered_page(key)).await {
                Ok(Ok(page)) => {
                    shown.set(Some(page.source));
                    cx.emit(PageImageEvent::Load(page.width, page.height));
                }
                Ok(Err(message)) => cx.emit(PageImageEvent::Error(message.into())),
                Err(failure) => cx.emit(PageImageEvent::Error(failure.to_string().into())),
            }
        });
    });
    view().child(when(
        move || shown.get().is_some(),
        move || image(move || shown.get().unwrap_or_else(|| ImageSrc::from(""))).absolute().inset_0(),
    ))
}

/// Documents and their pages: PDFs through PDFium (the `ultra-pdf` package calls it), books
/// through the typesetter.
#[module]
pub struct Pdf;

#[module]
impl Pdf {
    /// Opens a PDF or a book (EPUB, FB2, MOBI, plain text, a CBZ comic) from an absolute native path
    /// and returns its title, page sizes, outline and `kind` (`pdf`, `book` or `comic`) as JSON; for a
    /// book also `places`, the place in its text that each page starts with.
    /// An open document stays open when this fails. `typeset` is how a book is laid out, as for `typeset`,
    /// or an empty text: then as the one before.
    pub async fn open(file: String, password: String, typeset: String) -> Result<String, String> {
        blocking(move || {
            expect_layout(&typeset);
            open_file(&file, &password)
        }).await.map_err(|error| error.to_string())?
    }

    /// Shows the system's open dialog. Returns the path of the chosen file, or an empty text.
    /// `title` and `kind` name the dialog and its file type in the interface's language.
    pub async fn pick(title: String, kind: String) -> Result<String, String> {
        let dialog = OpenDialog::files()
            .title(title)
            .filter(FileFilter::new(kind, std::iter::once("pdf").chain(books::extensions().iter().copied())));
        let picked = pick_paths(dialog).await?;
        Ok(picked.and_then(|paths| paths.into_iter().next())
            .map(|path| path.to_string_lossy().into_owned()).unwrap_or_default())
    }

    /// Shows the system's save dialog and writes `text` to the chosen file. Returns its path, or an
    /// empty text when the reader chose none. `name` is suggested; `kind` names the file type.
    pub async fn save(title: String, name: String, kind: String, extension: String, text: String) -> Result<String, String> {
        let dialog = SaveDialog::new().title(title).file_name(name).filter(FileFilter::new(kind, [extension]));
        let Some(path) = pick_save_path(dialog).await? else { return Ok(String::new()) };
        blocking(move || {
            write_whole(&path, text.as_bytes())?;
            Ok(path.to_string_lossy().into_owned())
        }).await.map_err(|error| error.to_string())?
    }

    /// Shows the system's save dialog and returns the chosen path, or an empty text. Nothing is
    /// written. `name` is suggested; `kind` names the file type.
    pub async fn pick_target(title: String, name: String, kind: String, extension: String) -> Result<String, String> {
        let dialog = SaveDialog::new().title(title).file_name(name).filter(FileFilter::new(kind, [extension]));
        Ok(pick_save_path(dialog).await?.map(|path| path.to_string_lossy().into_owned()).unwrap_or_default())
    }

    /// Writes a copy of the open PDF to `path` with the reader's marks as annotations, which other
    /// readers show. `marks` is JSON: `[{page, rects, style, color: [red, green, blue], note}]`.
    pub async fn save_with_marks(path: String, marks: String) -> Result<(), String> {
        blocking(move || {
            let document = pdf::document().ok_or("没有打开的 PDF")?;
            document.save_with_marks(&marks_of(&marks)?, std::path::Path::new(&path))
        }).await.map_err(|error| error.to_string())?
    }

    /// Returns the fields of a page of the open PDF that can be filled in, as JSON: `[{index, kind, rect,
    /// label, value, options, chosen, checked, multiline, secret, editable, several, most}]`.
    pub async fn fields(page: u32) -> Result<String, String> {
        blocking(move || pdf::document().map_or_else(Vec::new, |document| document.fields(page as i32)))
            .await.map(|fields| fields_json(&fields).to_string()).map_err(|error| error.to_string())
    }

    /// Fills fields of the open PDF in, whose file stays as it is; `saveWithMarks` writes a copy. `answers` is
    /// JSON: `[{page, field, answer}]` with an answer `{text}`, `{checked}` or `{chosen}`.
    pub async fn fill(answers: String) -> Result<(), String> {
        blocking(move || {
            let document = pdf::document().ok_or("没有打开的 PDF")?;
            let filled = answers_of(&answers)?.iter().try_for_each(|(page, field, answer)| document.fill(*page, *field, answer));
            forget_pages();
            filled
        }).await.map_err(|error| error.to_string())?
    }

    /// Shows the system's open dialog and returns the text of the chosen file, or an empty text.
    pub async fn pick_text(title: String, kind: String, extension: String) -> Result<String, String> {
        const MOST: u64 = 64 << 20;
        let picked = pick_paths(OpenDialog::files().title(title).filter(FileFilter::new(kind, [extension]))).await?;
        let Some(path) = picked.into_iter().flatten().next() else { return Ok(String::new()) };
        blocking(move || {
            if std::fs::metadata(&path).map_err(|error| error.to_string())?.len() > MOST {
                return Err("文件太大".to_owned());
            }
            std::fs::read_to_string(&path).map_err(|error| error.to_string())
        }).await.map_err(|error| error.to_string())?
    }

    /// Shows the system's folder dialog. Returns the chosen path, or an empty text.
    pub async fn pick_folder(title: String) -> Result<String, String> {
        #[cfg(target_os = "ios")]
        {
            // The system's own screen says what is chosen there. The answer is no path but what leads back to the folder.
            drop(title);
            phone::folder::pick().await
        }
        #[cfg(not(target_os = "ios"))]
        {
            let picked = pick_paths(OpenDialog::folders().title(title)).await?;
            Ok(picked.into_iter().flatten().next().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default())
        }
    }

    /// Reads a page of an OPDS catalog. Returns JSON, `{title, next, search, searchDescription,
    /// entries: [{title, author, summary, page, cover, files: [[type, address]]}]}`, or `null` for
    /// what is no catalog. Addresses may be relative.
    pub async fn read_catalog(text: String) -> Result<String, String> {
        blocking(move || {
            let Some(catalog) = ultra_book::read_catalog(&text) else { return "null".to_owned() };
            let entries: Vec<serde_json::Value> = catalog.entries.iter().map(|entry| serde_json::json!({
                "title": entry.title, "author": entry.author, "summary": entry.summary, "page": entry.page, "cover": entry.cover, "files": entry.files,
            })).collect();
            serde_json::json!({
                "title": catalog.title, "next": catalog.next, "search": catalog.search, "searchDescription": catalog.search_description, "entries": entries,
            }).to_string()
        }).await.map_err(|error| error.to_string())
    }

    /// Returns where the description of a search says to search, with `{searchTerms}` in it, or an empty text.
    pub fn search_address(description: String) -> String {
        ultra_book::search_address(&description).unwrap_or_default()
    }

    /// Writes a downloaded book, given as base64, into a folder under a name that is free there.
    /// Returns its path. A file with the same content is not written twice.
    pub async fn keep_book(folder: String, name: String, extension: String, content: String) -> Result<String, String> {
        blocking(move || {
            let bytes = STANDARD.decode(content).map_err(|error| error.to_string())?;
            shelf::keep(std::path::Path::new(&folder), &name, &extension, &bytes).map(|path| path.to_string_lossy().into_owned())
        }).await.map_err(|error| error.to_string())?
    }

    /// Returns the folder a phone keeps its books in, which its app for files shows too. It is made
    /// where there is none.
    pub async fn own_folder() -> Result<String, String> {
        blocking(|| {
            let folder = PathBuf::from(std::env::var("HOME").map_err(|error| error.to_string())?).join("Documents");
            std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
            Ok(folder.to_string_lossy().into_owned())
        }).await.map_err(|error| error.to_string())?
    }

    /// Deletes the file of a book in the folder a phone keeps its books in.
    pub async fn remove_book(folder: String, path: String) -> Result<(), String> {
        blocking(move || shelf::remove(std::path::Path::new(&folder), std::path::Path::new(&path))).await.map_err(|error| error.to_string())?
    }

    /// Opens a PDF as `open` does, but with its text set anew like that of a book. The answer also
    /// has `origins`: the page of the PDF, from 0, that each page begins on. Its `id` ends with `~text`.
    pub async fn open_text(file: String, password: String, typeset: String) -> Result<String, String> {
        blocking(move || {
            expect_layout(&typeset);
            let answer = open_file(&file, &password)?;
            let pdf: serde_json::Value = serde_json::from_str(&answer).map_err(|error| error.to_string())?;
            if pdf["kind"] != "pdf" {
                return Ok(answer);
            }
            let book = books::open_text(&file)?;
            forget_pages();
            let id = format!("{}~text", pdf["id"].as_str().unwrap_or_default());
            Ok(book.describe(&id, pdf["title"].as_str().unwrap_or_default()).to_string())
        }).await.map_err(|error| error.to_string())?
    }

    /// Makes an outline from the headings of the open PDF, as `open` gives one. `[]` where none are told.
    pub async fn headings() -> Result<String, String> {
        blocking(|| pdf::headings_json(std::time::Duration::from_secs(30))).await.map_err(|error| error.to_string())
    }

    /// Returns the printers of this system as JSON: `[{name, default}]`.
    pub async fn printers() -> Result<String, String> {
        blocking(print::printers).await.map_err(|error| error.to_string())?
    }

    /// Prints a PDF. `wanted` is JSON: `{printer, pages, copies, sides: "one" | "long" | "short", gray}`,
    /// `pages` as in `1-3,8` or empty for all. With `marks`, as `save_with_marks` takes them, they are printed too.
    pub async fn print(path: String, title: String, wanted: String, marks: String) -> Result<(), String> {
        blocking(move || {
            let wanted = serde_json::from_str(&wanted).map_err(|error| error.to_string())?;
            if marks.is_empty() {
                return print::print(&path, &title, &wanted);
            }
            let copy = std::env::temp_dir().join(format!("ultrareader-print-{}.pdf", std::process::id()));
            let document = pdf::document().ok_or("没有打开的 PDF")?;
            let printed = document.save_with_marks(&marks_of(&marks)?, &copy)
                .and_then(|()| print::print(&copy.to_string_lossy(), &title, &wanted));
            let _ = std::fs::remove_file(&copy);
            printed
        }).await.map_err(|error| error.to_string())?
    }

    /// Shows a file in the file manager, or opens it with the program the system has for it.
    pub async fn open_outside(path: String, show: bool) -> Result<(), String> {
        blocking(move || outside(std::path::Path::new(&path), show)).await.map_err(|error| error.to_string())?
    }

    /// Opens the LaTeX source of what is at a place of a page, from 0, of the open PDF in an editor, at
    /// its line. `x` and `y` are in 0..1 of the page. `editor` is a command with `{file}` and `{line}`,
    /// or empty for one that is found. Returns the file's name and the line, as `main.tex:12`.
    pub async fn edit_source(path: String, page: u32, x: f64, y: f64, editor: String) -> Result<String, String> {
        blocking(move || {
            let (x, y) = pdf::document().and_then(|document| document.on_sheet(page as i32, ultra_pdf::PagePoint::new(x as f32, y as f32))).ok_or("没有这一页")?;
            let (file, line) = source::find(Path::new(&path), page, x, y)?;
            if !source::edit(&editor, &file, line)? {
                // No editor is known that takes a line: the system's program shows the file at its start.
                outside(&file, false)?;
            }
            Ok(format!("{}:{line}", file.file_name().unwrap_or_default().to_string_lossy()))
        }).await.map_err(|error| error.to_string())?
    }

    /// Begins a search of many files and ends the one before. Returns its number for `searchFile`.
    pub fn begin_search() -> u32 {
        shelf::begin_search()
    }

    /// Searches a file that need not be open, for up to `most` matches. Returns JSON,
    /// `[{page, place, before, text, after}]`: in a book `page` is -1 and `place` names the text for
    /// `locate`. A search with an older `number` ends soon.
    pub async fn search_file(path: String, query: String, most: u32, number: u32) -> Result<String, String> {
        blocking(move || shelf::search(&path, &query, most as usize, number).map(|found| found.to_string()))
            .await.map_err(|error| error.to_string())?
    }

    /// Returns the books and PDFs in a folder and in those inside it as JSON: `[{path, name, changed}]`.
    pub async fn scan(folder: String) -> Result<String, String> {
        blocking(move || shelf::scan(&folder).to_string()).await.map_err(|error| error.to_string())
    }

    /// Returns what a file says of itself and its cover as JSON: `{id, title, author, kind, cover}`,
    /// where `cover` is a data URI or empty. The document that is open stays open.
    pub async fn cover(path: String) -> Result<String, String> {
        blocking(move || {
            let (mut about, picture) = shelf::cover(&path, &data_home().join("ultrareader/covers"))?;
            about["cover"] = picture.map(|bytes| format!("data:image/png;base64,{}", STANDARD.encode(bytes))).unwrap_or_default().into();
            Ok(about.to_string())
        }).await.map_err(|error| error.to_string())?
    }

    /// Returns what the open document says of itself as JSON, `[[name, text]]`: names such as
    /// `Author`, as they are in PDFs.
    pub async fn about() -> Result<String, String> {
        blocking(|| {
            let about = books::current().map_or_else(pdf::about, |book| book.about());
            serde_json::json!(about).to_string()
        }).await.map_err(|error| error.to_string())
    }

    /// Returns when the file at `path` was last written, in milliseconds, and its size as
    /// JSON: `[time, size]`. Both are 0 where there is no file.
    pub async fn stamp(path: String) -> Result<String, String> {
        blocking(move || {
            let data = std::fs::metadata(path).ok();
            let time = data.as_ref().and_then(|data| data.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |time| time.as_millis() as u64);
            serde_json::json!([time, data.map_or(0, |data| data.len())]).to_string()
        }).await.map_err(|error| error.to_string())
    }

    /// Whether there is still a file at `path`.
    pub async fn exists(path: String) -> Result<bool, String> {
        blocking(move || PathBuf::from(path).is_file()).await.map_err(|error| error.to_string())
    }

    /// Whether a folder is there now: one on a disk that was taken away is not.
    pub async fn folder_exists(path: String) -> Result<bool, String> {
        blocking(move || PathBuf::from(path).is_dir()).await.map_err(|error| error.to_string())
    }

    /// Closes the current document.
    pub async fn shutdown() -> Result<(), String> {
        blocking(|| {
            SHOWN.lock().unwrap().clear();
            books::close();
            pdf::close();
            Ok(())
        }).await.map_err(|error| error.to_string())?
    }

    /// Searches from `page` on for a short time. Returns the matches and the page to go on with as JSON.
    pub async fn search(query: String, page: u32) -> Result<String, String> {
        blocking(move || {
            if let Some(book) = books::current() {
                return Ok(book.search(&query, page));
            }
            Ok(pdf::search_json(&query, page as i32))
        }).await.map_err(|error| error.to_string())?
    }

    /// Returns the text between two points of a page, 0..1 from its top left corner, and where it
    /// is, as JSON. With `word`, the word at the first point. In a book the answer also has `from`
    /// and `to`: the places of the text, which stay the same when the book is laid out anew.
    pub async fn select(page: u32, from_x: f32, from_y: f32, to_x: f32, to_y: f32,
                        word: bool) -> Result<String, String> {
        blocking(move || {
            if let Some(book) = books::current() {
                return Ok(book.select(page, (from_x, from_y), (to_x, to_y), word));
            }
            Ok(pdf::select_json(page as i32, from_x, from_y, to_x, to_y, word))
        }).await.map_err(|error| error.to_string())?
    }

    /// Returns the sentences of a page as JSON, as they are said and where they are: `[{text, rects}]`.
    pub async fn sentences(page: u32) -> Result<String, String> {
        blocking(move || {
            let found = match books::current() {
                Some(book) => book.sentences(page),
                None => pdf::parts(page as i32, speech::sentences).into_iter().map(|part| {
                    let rects = part.rects.iter()
                        .map(|rect| serde_json::json!({"x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height})).collect();
                    (part.text, serde_json::Value::Array(rects))
                }).collect(),
            };
            serde_json::Value::from(found.into_iter()
                .map(|(text, rects)| serde_json::json!({"text": speech::spoken(&text), "rects": rects})).collect::<Vec<_>>()).to_string()
        }).await.map_err(|error| error.to_string())
    }

    /// Returns the links of a page and where they are as JSON: `[{rects, page, address}]`.
    pub async fn links(page: u32) -> Result<String, String> {
        blocking(move || match books::current() {
            Some(book) => book.links(page),
            None => pdf::links_json(page as i32),
        }).await.map_err(|error| error.to_string())
    }

    /// Returns the link at a point of a page as JSON, `{page, address, y}`, or `null`.
    pub async fn link(page: u32, x: f32, y: f32) -> Result<String, String> {
        blocking(move || Ok(match books::current() {
            Some(book) => book.link(page, x, y),
            None => pdf::link_json(page as i32, x, y),
        })).await.map_err(|error| error.to_string())?
    }

    /// Returns the picture at a point of a page of a book as JSON, `{uri, width, height}`, or
    /// `null` where there is none. It is as large as it is of use on a screen.
    pub async fn picture(page: u32, x: f32, y: f32) -> Result<String, String> {
        blocking(move || books::current().map_or_else(|| Ok("null".to_owned()), |book| book.picture(page, x, y)))
            .await.map_err(|error| error.to_string())?
    }

    /// Returns a part of a page, given in 0..1 of it, as the `data:` address of a PNG: in its own
    /// colors, with `scale` pixels for each point unless the page would get too large, and turned as
    /// the page is shown.
    pub async fn capture(page: u32, x: f64, y: f64, width: f64, height: f64, scale: f64, rotation: u32) -> Result<String, String> {
        blocking(move || part_of_page(page, [x, y, width, height], scale, rotation)).await.map_err(|error| error.to_string())?
    }

    /// Writes a picture given as the `data:` address of a PNG to a file.
    pub async fn write_picture(path: String, uri: String) -> Result<(), String> {
        blocking(move || {
            let content = uri.strip_prefix("data:image/png;base64,").ok_or("无法保存图片")?;
            let bytes = STANDARD.decode(content).map_err(|error| error.to_string())?;
            write_whole(Path::new(&path), &bytes)
        }).await.map_err(|error| error.to_string())?
    }

    /// Returns what is printed on a page as JSON, `{x, y, width, height}` in 0..1 of the page, or
    /// `null` for an empty page: what is left when the white margins are cut off.
    pub async fn content_box(page: u32) -> Result<String, String> {
        blocking(move || match books::current() {
            Some(book) => book.content_box(page),
            None => pdf::content_box_json(page as i32),
        }).await.map_err(|error| error.to_string())
    }

    /// Returns the parts a page of a PDF is read in as JSON, `[{x, y, width, height}]` in 0..1 of the page:
    /// each column, and what goes over all of them. Books have none.
    pub async fn columns(page: u32) -> Result<String, String> {
        blocking(move || if books::current().is_some() { "[]".to_owned() } else { pdf::reading_parts_json(page as i32) })
            .await.map_err(|error| error.to_string())
    }

    /// Chooses what draws PDFs and reads their text, also for the open one: 0 PDFium, 1 pdfium-rs,
    /// which leaves to PDFium what it cannot do.
    pub async fn engine(index: u32) -> Result<(), String> {
        blocking(move || {
            pdf::set_engine(ultra_pdf::Engine::from_index(index as i32));
            forget_pages();
        }).await.map_err(|error| error.to_string())
    }

    /// Closes the open document, when the reader closed its last tab.
    pub async fn close() -> Result<(), String> {
        blocking(|| {
            SHOWN.lock().unwrap().clear();
            forget_pages();
            books::close();
            pdf::close();
        }).await.map_err(|error| error.to_string())
    }

    /// Returns the font families a book can be set in as JSON: `[{name, native, east}]`.
    pub async fn fonts() -> Result<String, String> {
        blocking(books::fonts).await.map_err(|error| error.to_string())
    }

    /// Sets how books are laid out, from `{"fontSize", "lineHeight", "margin", "family", "font",
    /// "justify", "paragraphGap", "indent", "letterSpacing", "weight", "hyphenate", "characters"}`
    /// as JSON (sizes in points, `family` is `serif` or `sans`), and lays the open book out anew.
    /// Returns its new page sizes, outline and `places` as JSON, or an empty text when no book changed.
    pub async fn typeset(settings: String) -> Result<String, String> {
        blocking(move || {
            let wanted = serde_json::from_str(&settings).map_err(|_| "排版设置无效".to_owned())?;
            if !books::typeset(&wanted) {
                return Ok(String::new());
            }
            forget_pages();
            Ok(books::current().map(|book| book.describe("", "").to_string()).unwrap_or_default())
        }).await.map_err(|error| error.to_string())?
    }

    /// Where places of the open book's text are now. Takes
    /// `{"position": place, "bookmarks": [place], "highlights": [[from, to]]}` as JSON and returns
    /// `{"page", "bookmarks": [page], "highlights": [[{"page", "rects"}]]}`, pages from 0; an
    /// empty text for a PDF.
    pub async fn locate(places: String) -> Result<String, String> {
        blocking(move || {
            let places = serde_json::from_str(&places).unwrap_or(serde_json::Value::Null);
            books::current().map(|book| book.locate(&places).to_string()).unwrap_or_default()
        }).await.map_err(|error| error.to_string())
    }

    /// The colors of paper and text the reader chose, as `0xRRGGBB`. Pages in page colors 7 are
    /// drawn in them from now on.
    pub fn own_colors(paper: u32, ink: u32) {
        let bytes = |color: u32| [(color >> 16) as u8, (color >> 8) as u8, color as u8];
        ultra_pdf::set_own_tone(ultra_pdf::Tone { paper: bytes(paper), ink: bytes(ink) });
    }

    /// Draws a page ahead of time, as a `PageImage` with the same props would, so that it shows
    /// at once when the reader turns to it.
    pub async fn prepare(page: u32, width: f64, height: f64, rotation: u32,
                         pixel_ratio: f64, colors: u32) -> Result<(), String> {
        let key = page_key(page, width, height, rotation, pixel_ratio, colors);
        blocking(move || rendered_page(key).map(|_| ())).await.map_err(|error| error.to_string())?
    }
}

/// Where the hand models may be, the likeliest first: where the reader says, beside the
/// source while developing, beside the program, and where an installation puts shared data.
fn model_places() -> Vec<PathBuf> {
    let mut places = Vec::new();
    let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    places.extend(variable("ULTRAREADER_MODELS"));
    places.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../third_party/models"));
    if let Some(program) = std::env::current_exe().ok().and_then(|path| path.parent().map(PathBuf::from)) {
        places.push(program.join("models"));
        places.push(program.join("../share/ultrareader/models"));
        places.push(program.join("../Resources/models"));
    }
    let home = variable("HOME").unwrap_or_default();
    places.push(variable("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")).join("ultrareader/models"));
    places.push(home.join(".local/share/ultrareader/models"));
    for shared in ["/usr/local/share", "/usr/share"] {
        places.push(PathBuf::from(shared).join("ultrareader/models"));
    }
    places
}

/// The first place that has the models; the last one when none has, so that the message about
/// the missing models names where an installation puts them.
fn model_directory(places: &[PathBuf]) -> PathBuf {
    places.iter().find(|place| place.join("palm_detection.onnx").is_file() && place.join("hand_landmark.onnx").is_file())
        .or(places.iter().rev().nth(2))
        .cloned().unwrap_or_default()
}

/// Dictionaries on this computer, in the format of StarDict.
#[module]
pub struct Words;

#[module]
impl Words {
    /// Returns the dictionaries in a folder and in those inside it as JSON: `[{path, name, words}]`.
    pub async fn dictionaries(folder: String) -> Result<String, String> {
        blocking(move || words::list(&folder).to_string()).await.map_err(|error| error.to_string())
    }

    /// Looks a word or a phrase up in the dictionaries at `paths`, which is a JSON array. Returns
    /// JSON: `[{dictionary, word, text}]`.
    pub async fn look_up(paths: String, text: String) -> Result<String, String> {
        blocking(move || {
            let paths: Vec<String> = serde_json::from_str(&paths).unwrap_or_default();
            words::look_up(&paths, &text).to_string()
        }).await.map_err(|error| error.to_string())
    }
}

/// The folder that keeps the records of several computers together.
#[module]
pub struct Records;

#[module]
impl Records {
    /// Returns the texts of the files of the other computers in a folder, as a JSON array. `own`
    /// is the name of the file of this one.
    pub async fn others(folder: String, own: String) -> Result<String, String> {
        blocking(move || sync::others(&folder, &own).map(|texts| serde_json::json!(texts).to_string()))
            .await.map_err(|error| error.to_string())?
    }

    /// Writes the file of this computer.
    pub async fn write(folder: String, name: String, text: String) -> Result<(), String> {
        blocking(move || sync::write(&folder, &name, &text)).await.map_err(|error| error.to_string())?
    }
}

/// Reads text aloud with the voices of the system.
#[module]
pub struct Speech;

#[module]
impl Speech {
    /// Returns the voices of the system as JSON: `[{name, language}]`.
    pub async fn voices() -> Result<String, String> {
        blocking(system_voice::voices).await.map_err(|error| error.to_string())
    }

    /// Says a text and answers when it is over: `true` when it was said to its end, `false` when
    /// it was stopped. An empty `voice` leaves the choice to the system; `language` is as `zh`.
    pub async fn speak(text: String, voice: String, language: String, rate: f64) -> Result<bool, String> {
        blocking(move || system_voice::speak(&text, &voice, &language, rate)).await.map_err(|error| error.to_string())?
    }

    /// Ends what is being said.
    pub async fn stop() -> Result<(), String> {
        blocking(system_voice::stop).await.map_err(|error| error.to_string())
    }

    /// Tells the lock screen and the headphones of a phone what is read aloud: `{title, author, chapter,
    /// cover, playing}` as JSON, or an empty text once nothing is. A computer has no such place.
    pub async fn show(what: String) -> Result<(), String> {
        #[cfg(target_os = "ios")]
        phone::player::show(what);
        #[cfg(not(target_os = "ios"))]
        drop(what);
        Ok(())
    }

    /// Waits for what is asked for there: `play`, `pause`, `toggle`, `next`, `previous`, `interrupted`
    /// or `resume`. A computer answers with an empty text at once: nothing is ever asked for there.
    pub async fn asked() -> Result<String, String> {
        #[cfg(target_os = "ios")]
        return phone::player::COMMANDS.next().await.map(str::to_owned);
        #[cfg(not(target_os = "ios"))]
        Ok(String::new())
    }

    /// Where a sentence that a service said before is kept, or an empty text.
    pub async fn kept(name: String) -> Result<String, String> {
        let folder = voices::folder()?;
        blocking(move || voices::kept(&folder, &name)).await.map_err(|error| error.to_string())?
    }

    /// Keeps what a service said, given in base64, and answers where.
    pub async fn keep(name: String, sound: String) -> Result<String, String> {
        let folder = voices::folder()?;
        blocking(move || {
            let sound = STANDARD.decode(sound).map_err(|error| error.to_string())?;
            voices::keep(&folder, &name, &sound)
        }).await.map_err(|error| error.to_string())?
    }

    /// How many bytes of it are kept.
    pub async fn kept_size() -> Result<f64, String> {
        let folder = voices::folder()?;
        blocking(move || voices::kept_size(&folder) as f64).await.map_err(|error| error.to_string())
    }

    /// Lets go of it all.
    pub async fn forget_kept() -> Result<(), String> {
        let folder = voices::folder()?;
        blocking(move || voices::forget_kept(&folder)).await.map_err(|error| error.to_string())?
    }

    /// The key to a service, from the key store of the system, or an empty text.
    pub async fn key(service: String) -> Result<String, String> {
        blocking(move || voices::key(&service)).await.map_err(|error| error.to_string())?
    }

    /// Keeps the key to a service there. An empty one is taken out of it.
    pub async fn set_key(service: String, key: String) -> Result<(), String> {
        blocking(move || voices::set_key(&service, &key)).await.map_err(|error| error.to_string())?
    }
}

/// What the open document tells of: who, what and where, found by a model of the reader's choice and
/// held against the text. Every `id` is that of a document, as `Pdf.open` tells it.
#[module]
pub struct Knowledge;

fn as_text(value: serde_json::Value) -> String {
    if value.is_null() { String::new() } else { value.to_string() }
}

/// Off the thread of the interface.
async fn told(ask: impl FnOnce() -> Result<serde_json::Value, String> + Send + 'static) -> Result<String, String> {
    blocking(move || ask().map(as_text)).await.map_err(|error| error.to_string())?
}

#[module]
impl Knowledge {
    /// Opens what is known of the open document. Returns `{parts: [{title, piece, pieces, size, read}],
    /// author, model, across, given, entities, relations}` as JSON, or an empty text when another
    /// document is open by now.
    pub async fn open(id: String, title: String) -> Result<String, String> {
        told(move || knowledge::open(&id, &title)).await
    }

    /// Whether anything was found in a document before.
    pub fn is_known(id: String) -> bool {
        knowledge::is_known(&id)
    }

    /// Returns the number of the part that has a place of a book, or for a PDF the start of a page.
    pub async fn part(id: String, section: u32, block: u32, offset: u32) -> Result<String, String> {
        told(move || knowledge::part(&id, ultra_ontology::Spot(section, block), offset)).await
    }

    /// Returns what to ask a model about a part, or for -1 about what goes across them:
    /// `{system, text, schema}` as JSON.
    pub async fn question(id: String, part: i32) -> Result<String, String> {
        told(move || knowledge::question(&id, part)).await
    }

    /// Takes the answer and keeps what the text bears out. Returns `{kept, dropped, about}` as JSON,
    /// or an empty text when the answer was not in the form that was asked for.
    pub async fn answer(id: String, part: i32, text: String, model: String) -> Result<String, String> {
        told(move || knowledge::answer(&id, part, &text, &model)).await
    }

    /// Returns everyone and everything as JSON, the weightiest first: `[{id, kind, name, sort, aliases, about, time, weight, part}]`.
    pub async fn entities(id: String) -> Result<String, String> {
        told(move || knowledge::entities(&id)).await
    }

    /// Returns one of them as JSON with its `relations`, `evidence`, `mentions` and the other books
    /// that tell of it, `elsewhere`; an empty text when there is none.
    pub async fn details(id: String, of: String) -> Result<String, String> {
        told(move || knowledge::details(&id, &of)).await
    }

    /// Returns `{entities, relations}` for drawing: those up to `steps` away from one, or for an empty
    /// text the weightiest of the `kinds`, which are divided by commas.
    pub async fn graph(id: String, of: String, steps: u32, most: u32, kinds: String) -> Result<String, String> {
        told(move || knowledge::graph(&id, &of, steps as usize, most as usize, &kinds)).await
    }

    /// Returns how two of them are connected, as `graph` does: the entities in the order of the way.
    pub async fn way(id: String, from: String, to: String) -> Result<String, String> {
        told(move || knowledge::way(&id, &from, &to)).await
    }

    /// Returns where a place of the text is on the pages now, `{page, rects}` as JSON, or an empty text.
    pub async fn place(id: String, part: u32, section: u32, block: u32, from: u32, to: u32) -> Result<String, String> {
        told(move || knowledge::place(&id, part, ultra_ontology::Spot(section, block), from, to)).await
    }

    /// Takes one of them out, for good.
    pub async fn hide(id: String, of: String) -> Result<String, String> {
        told(move || knowledge::hide(&id, &of)).await
    }

    /// Makes one of two, and returns its `id` as JSON.
    pub async fn unite(id: String, one: String, other: String) -> Result<String, String> {
        told(move || knowledge::unite(&id, &one, &other)).await
    }

    /// Deletes everything known of a document.
    pub async fn forget(id: String) -> Result<(), String> {
        blocking(move || knowledge::forget(&id)).await.map_err(|error| error.to_string())?
    }

    /// Returns what would be given to other readers, as it would be sent.
    pub async fn gift(id: String) -> Result<String, String> {
        told(move || knowledge::gift(&id)).await
    }

    /// Takes what other readers gave. An empty text takes it away again.
    pub async fn take(id: String, given: String) -> Result<String, String> {
        told(move || knowledge::take(&id, &given)).await
    }

    /// Returns the key a book has on the server of all readers, whatever its edition.
    pub fn key(title: String, author: String) -> String {
        knowledge::key(&title, &author)
    }

    /// Writes everything to a file, as a list where its name ends in `.md` and as JSON otherwise.
    pub async fn export(id: String, path: String) -> Result<(), String> {
        blocking(move || knowledge::export(&id, &path)).await.map_err(|error| error.to_string())?
    }
}

/// Local camera hand tracking and gesture recognition.
#[module]
pub struct Gestures;

/// The marks the interface wants written. What is no mark is an error: nothing is left out unseen.
fn marks_of(text: &str) -> Result<Vec<ultra_pdf::Mark>, String> {
    let marks: Vec<serde_json::Value> = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let read = |mark: &serde_json::Value| {
        let color: Vec<u8> = mark["color"].as_array()?.iter().filter_map(|part| part.as_u64()?.try_into().ok()).collect();
        let rects = mark["rects"].as_array()?.iter().map(|rect| {
            let side = |name: &str| rect[name].as_f64().map(|value| value as f32);
            Some(ultra_pdf::PageRect { x: side("x")?, y: side("y")?, width: side("width")?, height: side("height")? })
        }).collect::<Option<Vec<_>>>()?;
        let lines = mark["lines"].as_array().map_or(&[][..], |lines| lines).iter().map(|line| {
            let places: Vec<f32> = line.as_array()?.iter().map(|value| value.as_f64().map(|value| value as f32)).collect::<Option<_>>()?;
            Some(places.chunks_exact(2).map(|place| ultra_pdf::PagePoint::new(place[0], place[1])).collect())
        }).collect::<Option<Vec<_>>>()?;
        Some(ultra_pdf::Mark {
            page: mark["page"].as_i64()?.try_into().ok()?,
            rects,
            kind: match mark["style"].as_str()? {
                "underline" => ultra_pdf::MarkKind::Underline,
                "strike" => ultra_pdf::MarkKind::Strikeout,
                "note" => ultra_pdf::MarkKind::Note,
                "ink" => ultra_pdf::MarkKind::Ink,
                _ => ultra_pdf::MarkKind::Highlight,
            },
            color: color.try_into().ok()?,
            note: mark["note"].as_str()?.to_owned(),
            lines,
            width: mark["width"].as_f64().unwrap_or(0.0) as f32,
        })
    };
    marks.iter().map(read).collect::<Option<_>>().ok_or_else(|| "批注的内容无法识别".to_owned())
}

/// Where applications keep their data on this system.
fn data_home() -> PathBuf {
    // The tests keep what they write apart from the reader's.
    if let Some(place) = std::env::var_os("ULTRAREADER_DATA").filter(|place| !place.is_empty()) {
        return PathBuf::from(place);
    }
    let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_default();
    if cfg!(target_vendor = "apple") {
        home.join("Library/Application Support")
    } else {
        std::env::var("XDG_DATA_HOME").ok().filter(|path| !path.is_empty())
            .map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"))
    }
}

/// Where the camera images go while the reader records them. They never leave this computer.
fn recordings() -> PathBuf {
    data_home().join("ultrareader/recordings")
}

/// The application was called Ultra PDF Reader. What it kept under that name is taken along once:
/// the reading records are copied, so that the old ones stay as they were, and the folder of the
/// recordings is renamed.
fn adopt_earlier_data(data: &Path) {
    let (before, now) = (data.join("dev.ultrapdf.reader"), data.join("dev.ultrareader.app"));
    if before.join("storage.json").is_file() && !now.join("storage.json").exists() && !now.join("storage.log").exists()
        && std::fs::create_dir_all(&now).is_ok()
    {
        for name in ["storage.log", "storage.json"] {
            if before.join(name).is_file() {
                let _ = std::fs::copy(before.join(name), now.join(name));
            }
        }
    }
    let (before, now) = (data.join("ultra-pdf-reader"), data.join("ultrareader"));
    if before.join("recordings").is_dir() && !now.exists() {
        let _ = std::fs::rename(before, now);
    }
}

/// The videos and tables of the recorder, and nothing else somebody may have put there.
fn recorded_files() -> Vec<PathBuf> {
    std::fs::read_dir(recordings()).into_iter().flatten().flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|kind| kind == "mp4" || kind == "csv"))
        .collect()
}

#[module]
impl Gestures {
    /// Returns the palm and landmark model paths for development or the installed app.
    pub fn models() -> String {
        let directory = model_directory(&model_places());
        serde_json::json!({
            "palm": directory.join("palm_detection.onnx").to_string_lossy(),
            "landmark": directory.join("hand_landmark.onnx").to_string_lossy(),
        }).to_string()
    }

    /// Starts the camera and the two on-device hand models.
    /// `camera` is a name from `poll`, or empty for the automatic choice.
    pub async fn start(palm_model: String, landmark_model: String, sensitivity: f32,
                       show_preview: bool, camera: String) -> Result<bool, String> {
        blocking(move || {
            let palm = path(&palm_model)?;
            let landmark = path(&landmark_model)?;
            let camera = path(&camera)?;
            Ok(unsafe {
                ultra_gesture_start(palm.as_ptr(), landmark.as_ptr(), sensitivity, show_preview,
                                    camera.as_ptr())
            })
        }).await.map_err(|error| error.to_string())?
    }

    /// Stops the camera and releases the latest preview.
    pub async fn stop() -> Result<(), String> {
        blocking(|| {
            unsafe { ultra_gesture_stop() };
            Ok(())
        }).await.map_err(|error| error.to_string())?
    }

    /// Returns the latest gesture, hand landmarks, status and optional camera preview as JSON.
    /// Scroll and zoom deltas cover the time since the previous poll.
    pub async fn poll() -> Result<String, String> {
        blocking(|| {
            // All fields are numbers, arrays of numbers or booleans: zero is a valid value of each.
            let mut update: RawGesture = unsafe { std::mem::zeroed() };
            if !unsafe { ultra_gesture_poll(&mut update) } {
                return Err("手势识别尚未启动".to_owned());
            }
            let status = error(unsafe { ultra_gesture_status() }, "手势识别状态未知");
            let camera = error(unsafe { ultra_gesture_camera() }, "");
            let cameras = error(unsafe { ultra_gesture_cameras() }, "");
            let preview = if update.has_preview {
                let mut image = RawImage::default();
                if unsafe { ultra_gesture_preview(&mut image) } {
                    Some(png_data_uri(image)?)
                } else {
                    None
                }
            } else {
                None
            };
            let recording = error(unsafe { ultra_gesture_recording() }, "");
            let source = ["none", "hold", "pinch", "drag"]
                .get(update.source as usize).unwrap_or(&"none");
            let mode = ["idle", "pinching", "turning", "scrolling", "pointing", "zooming"]
                .get(update.mode as usize).unwrap_or(&"idle");
            Ok(serde_json::json!({
                "event": update.event,
                "source": source,
                "mode": mode,
                "handVisible": update.hand_visible,
                "handX": update.hand_x,
                "handY": update.hand_y,
                "aspect": update.aspect,
                "holdProgress": update.hold_progress,
                "holdDirection": update.hold_direction,
                "awaitingSecondPinch": update.awaiting_second_pinch,
                "turnProgress": update.turn_progress,
                "scrollDelta": update.scroll_delta,
                "zoomDelta": update.zoom_delta,
                "pointerX": update.pointer_x,
                "pointerY": update.pointer_y,
                "landmarks": update.landmarks.to_vec(),
                "status": status,
                "camera": camera,
                "cameras": cameras.lines().collect::<Vec<_>>(),
                "recording": recording,
                "preview": preview,
            }).to_string())
        }).await.map_err(|error| error.to_string())?
    }

    /// Changes the gesture sensitivity from 0.5 to 2.0.
    pub fn sensitivity(value: f32) {
        unsafe { ultra_gesture_sensitivity(value) };
    }

    /// Changes which gestures are recognized: the sum of 1 double pinch, 2 pull, 4 scroll, 8 hold,
    /// 16 point and 32 zoom. The others do not get in their way.
    pub fn allow(kinds: u32) {
        unsafe { ultra_gesture_allow(kinds) };
    }

    /// Changes the camera: a name from `poll`, or empty for the automatic choice.
    pub fn select_camera(name: String) {
        if let Ok(name) = CString::new(name) {
            unsafe { ultra_gesture_select_camera(name.as_ptr()) };
        }
    }

    /// Turns the camera images back by the angle the reader sees the interface turned by, so that
    /// the hand is looked at the way the reader holds it.
    pub fn rotation(degrees: u32) {
        unsafe { ultra_gesture_rotation(degrees as c_int) };
    }

    /// How far the system has turned the picture of the display at a point of the desktop, in
    /// degrees clockwise: 0 where it has not, or does not tell.
    pub fn screen_turn(x: f64, y: f64) -> u32 {
        unsafe { ultra_screen_turn(x, y) }.rem_euclid(360) as u32
    }

    /// Starts or ends keeping the camera images on this computer, while the camera is on.
    pub fn record(on: bool) {
        let directory = if on { recordings().to_string_lossy().into_owned() } else { String::new() };
        if let Ok(directory) = CString::new(directory) {
            unsafe { ultra_gesture_record(directory.as_ptr()) };
        }
    }

    /// Notes in the recording what the reader is asked to do. No commas.
    pub fn label(text: String) {
        if let Ok(text) = CString::new(text) {
            unsafe { ultra_gesture_label(text.as_ptr()) };
        }
    }

    /// Returns the number of recorded videos, the size of the recordings and their directory as JSON.
    pub fn recordings() -> String {
        let files = recorded_files();
        serde_json::json!({
            "videos": files.iter().filter(|path| path.extension().is_some_and(|kind| kind == "mp4")).count(),
            "bytes": files.iter().filter_map(|path| path.metadata().ok()).map(|file| file.len()).sum::<u64>(),
            "directory": recordings().to_string_lossy(),
        }).to_string()
    }

    /// Deletes every recorded video and its table. End the recording first.
    pub fn delete_recordings() -> Result<(), String> {
        for file in recorded_files() {
            std::fs::remove_file(file).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// Clears the current gesture state before calibration or activation.
    pub fn reset() {
        unsafe { ultra_gesture_reset() };
    }
}

#[native_module("ultra-reader-native")]
fn native(registry: &mut Registry) {
    // Before the first read of the storage, which happens when the interface asks for an entry.
    adopt_earlier_data(&data_home());
    // PDFium sets itself up on the first page it draws, the system's fonts above all: that
    // happens here, while the window opens, instead of when the first document does.
    std::thread::spawn(pdf::warm);
    registry.module::<Pdf>().module::<Speech>().module::<Words>().module::<Records>().module::<Knowledge>().module::<Gestures>().register::<PageImage>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn data_kept_under_the_earlier_name_is_taken_along_once() {
        let data = std::env::temp_dir().join(format!("ultrareader-data-{}", std::process::id()));
        let (before, now) = (data.join("dev.ultrapdf.reader"), data.join("dev.ultrareader.app"));
        std::fs::create_dir_all(&before).unwrap();
        std::fs::write(before.join("storage.json"), "{\"library\":\"[]\"}").unwrap();
        std::fs::create_dir_all(data.join("ultra-pdf-reader/recordings")).unwrap();
        std::fs::write(data.join("ultra-pdf-reader/recordings/a.mp4"), "video").unwrap();

        adopt_earlier_data(&data);
        assert_eq!(std::fs::read_to_string(now.join("storage.json")).unwrap(), "{\"library\":\"[]\"}");
        assert!(before.join("storage.json").is_file(), "the earlier records stay where they were");
        assert_eq!(std::fs::read_to_string(data.join("ultrareader/recordings/a.mp4")).unwrap(), "video");
        assert!(!data.join("ultra-pdf-reader").exists());

        // What the reader did since is not overwritten by another start.
        std::fs::write(now.join("storage.json"), "{\"library\":\"[1]\"}").unwrap();
        adopt_earlier_data(&data);
        assert_eq!(std::fs::read_to_string(now.join("storage.json")).unwrap(), "{\"library\":\"[1]\"}");
        std::fs::remove_dir_all(&data).unwrap();
    }

    fn fixture(name: &str) -> String {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/data").join(name)
            .to_string_lossy().into_owned()
    }

    #[test]
    fn pdfium_opens_and_renders_pages() {
        let _alone = books::tests::ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        assert!(pdf::open(fixture("two-pages.pdf"), "").is_ok());
        assert_eq!(pdf::page_sizes().len(), 2);
        DOCUMENT.fetch_add(1, Ordering::Relaxed);
        let key = page_key(0, 400.0, 700.0, 90, 1.0, 0);
        let page = rendered_page(key).unwrap();
        assert!(page.width > page.height);
        assert_eq!(page.bytes, page.width as usize * page.height as usize * 4);
        check_parts_of_pages();
        // A field that is filled in is drawn so.
        assert!(!pdf::document().unwrap().has_form());
        assert!(pdf::open(fixture("fields.pdf"), "").is_ok_and(|()| pdf::document().unwrap().has_form()));
        let fields = |document: &ultra_pdf::Document| fields_json(&document.fields(0));
        let form = pdf::document().unwrap();
        assert_eq!(fields(&form)[5]["options"], serde_json::json!(["Norway", "Japan", "Peru"]));
        for (page, field, answer) in answers_of(r#"[{"page": 0, "field": 0, "answer": {"text": "Ada"}}, {"page": 0, "field": 5, "answer": {"chosen": [1]}}]"#).unwrap() {
            form.fill(page, field, &answer).unwrap();
        }
        assert_eq!((&fields(&form)[0]["value"], &fields(&form)[5]["chosen"]), (&serde_json::json!("Ada"), &serde_json::json!([1])));
        assert!(pdf::open(fixture("two-pages.pdf"), "").is_ok());
        // Set anew, its pages are others, and each knows where it comes from.
        assert!(pdf::open(fixture("book.pdf"), "").is_ok());
        let text = books::open_text(&fixture("book.pdf")).unwrap();
        let told = text.describe("a", "b");
        let origins = told["origins"].as_array().unwrap();
        assert_eq!(origins.len(), told["pages"].as_array().unwrap().len());
        assert!(origins[0] == 0 && origins.windows(2).all(|pair| pair[0].as_i64() <= pair[1].as_i64()), "{origins:?}");
        assert_eq!(told["kind"], "book");
        check_parts_of_pages();
        // The paper of a book has the color a PDF has.
        for colors in [0, 1, 2, 3, 4, 5, 7] {
            let book = text.render(0, 200, 280, 0, 1.0, colors).unwrap().0;
            let page = pdf::render(0, 200, 280, 0, 1.0, colors as i32).unwrap_or_else(|_| panic!("no page"));
            assert_eq!(book[..3], page.pixels.as_slice()[..3], "{colors}");
        }
        books::close();
        assert!(pdf::open(fixture("two-pages.pdf"), "").is_ok());
        // The same page again is the one that was drawn, and another size is another image.
        assert_eq!(PAGES.lock().unwrap().len(), 1);
        rendered_page(key).unwrap();
        assert_eq!(PAGES.lock().unwrap().len(), 1);
        rendered_page(page_key(0, 200.0, 350.0, 90, 1.0, 0)).unwrap();
        assert_eq!(PAGES.lock().unwrap().len(), 2);
        // A page of a large screen is drawn with fewer pixels, not refused.
        let large = rendered_page(page_key(0, 2512.0, 3553.0, 0, 2.0, 0)).unwrap();
        assert!(large.bytes <= 33_000_000 * 4);
        // How long a page of an ordinary window takes from the request to pixels that can be shown.
        let start = std::time::Instant::now();
        let window = rendered_page(page_key(0, 900.0, 1250.0, 0, 2.0, 2)).unwrap();
        println!("page {}x{} ready in {:?}", window.width, window.height, start.elapsed());

        // The library holds one document, so this follows in the same test.
        let book: serde_json::Value = serde_json::from_str(&open_file(&fixture("book.pdf"), "").unwrap()).unwrap();
        assert_eq!(book["outline"][3]["title"], "几何");
        assert_eq!(book["pages"].as_array().unwrap().len(), 6);
        assert!(open_file(&fixture("locked.pdf"), "").unwrap().contains(r#""locked":"missing""#));
        assert!(open_file(&fixture("locked.pdf"), "nope").unwrap().contains(r#""locked":"wrong""#));
        assert!(open_file(&fixture("missing.pdf"), "").is_err());
        let found: serde_json::Value = serde_json::from_str(&pdf::search_json("golden", 0)).unwrap();
        assert!(found["matches"][0]["page"] == 1 && found["next"].as_i64().unwrap() > 1);
    }

    #[test]
    fn the_mirrored_structs_are_as_large_as_the_native_ones() {
        assert_eq!(std::mem::size_of::<RawImage>(), unsafe { ultra_image_size() });
        assert_eq!(std::mem::size_of::<RawGesture>(), unsafe { ultra_gesture_size() });
    }

    #[test]
    fn the_models_are_found_where_they_are() {
        let root = std::env::temp_dir().join(format!("ultrareader-models-{}", std::process::id()));
        let (empty, full, last) = (root.join("empty"), root.join("full"), root.join("last"));
        for directory in [&empty, &full] {
            std::fs::create_dir_all(directory).unwrap();
        }
        std::fs::write(full.join("palm_detection.onnx"), b"").unwrap();
        // Half of the models is none.
        std::fs::write(empty.join("palm_detection.onnx"), b"").unwrap();
        std::fs::write(full.join("hand_landmark.onnx"), b"").unwrap();
        assert_eq!(model_directory(&[empty.clone(), full.clone(), last.clone()]), full);
        let home = root.join("home");
        assert_eq!(model_directory(&[empty, home.clone(), last.clone(), root.join("usr")]), home);
        std::fs::remove_dir_all(root).unwrap();
        // While developing they are in the repository.
        assert!(model_directory(&model_places()).join("hand_landmark.onnx").is_file());
    }

    #[test]
    fn a_document_is_known_by_its_content() {
        let copy = std::env::temp_dir().join(format!("ultrareader-copy-{}.pdf", std::process::id()));
        std::fs::copy(fixture("book.pdf"), &copy).unwrap();
        assert_eq!(fingerprint(&fixture("book.pdf")), fingerprint(&copy.to_string_lossy()));
        assert_ne!(fingerprint(&fixture("book.pdf")), fingerprint(&fixture("locked.pdf")));
        std::fs::remove_file(copy).unwrap();
    }

    #[test]
    fn a_path_is_written_as_an_address() {
        assert_eq!(uri_path(std::path::Path::new("/a b/书,1.pdf")), "/a%20b/%E4%B9%A6%2C1.pdf");
        assert!(outside(std::path::Path::new("book.pdf"), true).is_err() && outside(std::path::Path::new("/no/such.pdf"), false).is_err());
    }

    /// What is taken of the open document, which another test must not change meanwhile.
    fn check_parts_of_pages() {
        let size = |uri: &str| {
            let bytes = STANDARD.decode(uri.strip_prefix("data:image/png;base64,").unwrap()).unwrap();
            let reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
            (reader.info().width, reader.info().height)
        };
        let (wide, high) = size(&part_of_page(0, [0.0, 0.0, 1.0, 1.0], 1.0, 0).unwrap());
        let (half, third) = size(&part_of_page(0, [0.25, 0.5, 0.5, 0.25], 2.0, 0).unwrap());
        assert!(half.abs_diff(wide) <= 2 && third.abs_diff(high / 2) <= 2, "{wide}x{high} {half}x{third}");
        assert!(part_of_page(0, [0.5, 0.5, 0.0, 0.1], 1.0, 0).is_err() && part_of_page(999, [0.0, 0.0, 1.0, 1.0], 1.0, 0).is_err());
        assert_eq!(size(&part_of_page(0, [0.25, 0.5, 0.5, 0.25], 2.0, 90).unwrap()), (third, half));

        // A file is replaced as a whole, and nothing stays beside it.
        let folder = std::env::temp_dir().join(format!("ultrareader-whole-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for content in ["first", "second"] {
            write_whole(&folder.join("a.json"), content.as_bytes()).unwrap();
        }
        assert_eq!(std::fs::read_to_string(folder.join("a.json")).unwrap(), "second");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        assert!(write_whole(&folder.join("none/a.json"), b"x").is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
