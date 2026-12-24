use std::ffi::{CStr, CString, c_char, c_int};
use std::path::PathBuf;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nsh_core::file_dialog::{FileFilter, OpenDialog};
use nsh_core::prelude::*;

#[repr(C)]
#[derive(Default)]
struct RawImage {
    data: *mut u8,
    width: c_int,
    height: c_int,
    size: usize,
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

unsafe extern "C" {
    fn ultra_pdf_error() -> *const c_char;
    fn ultra_pdf_close();
    fn ultra_pdf_open(path: *const c_char, password: *const c_char) -> bool;
    fn ultra_pdf_outline() -> *const c_char;
    fn ultra_pdf_search(query: *const c_char, page: c_int) -> *const c_char;
    fn ultra_pdf_select(page: c_int, from_x: f32, from_y: f32, to_x: f32, to_y: f32,
                        word: bool) -> *const c_char;
    fn ultra_pdf_link(page: c_int, x: f32, y: f32) -> *const c_char;
    fn ultra_pdf_page_count() -> c_int;
    fn ultra_pdf_title() -> *const c_char;
    fn ultra_pdf_page_size(page: c_int, width: *mut f32, height: *mut f32) -> bool;
    fn ultra_pdf_render(page: c_int, width: c_int, height: c_int, rotation: c_int,
                        pixel_ratio: f32, colors: c_int, output: *mut RawImage) -> bool;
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
    fn ultra_gesture_reset();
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

fn open_file(source: &str, password: &str) -> Result<String, String> {
    let file = path(source)?;
    let password = path(password)?;
    if !unsafe { ultra_pdf_open(file.as_ptr(), password.as_ptr()) } {
        return Err(error(unsafe { ultra_pdf_error() }, "无法打开 PDF"));
    }
    let count = unsafe { ultra_pdf_page_count() };
    let title = error(unsafe { ultra_pdf_title() }, "PDF");
    let mut pages = Vec::new();
    for page in 0..count {
        let (mut width, mut height) = (0.0, 0.0);
        if unsafe { ultra_pdf_page_size(page, &mut width, &mut height) } {
            pages.push(serde_json::json!({"width": width, "height": height}));
        }
    }
    let outline: serde_json::Value = serde_json::from_str(&error(unsafe { ultra_pdf_outline() }, "[]"))
        .unwrap_or_else(|_| serde_json::json!([]));
    let id = fingerprint(source);
    Ok(serde_json::json!({"id": id, "title": title, "pages": pages, "outline": outline}).to_string())
}

fn png_data_uri(mut image: RawImage, bgra: bool) -> Result<String, String> {
    if image.data.is_null() || image.width <= 0 || image.height <= 0 {
        return Err("原生渲染器返回了空图像".to_owned());
    }
    let mut pixels = unsafe { std::slice::from_raw_parts(image.data, image.size) }.to_vec();
    unsafe { ultra_image_free(&mut image) };
    if bgra {
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
    } else {
        let mut rgba = Vec::with_capacity(image.width as usize * image.height as usize * 4);
        for pixel in pixels.chunks_exact(3) {
            rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
        }
        pixels = rgba;
    }

    let mut encoded = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut encoded, image.width as u32, image.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&pixels).map_err(|e| e.to_string())?;
    }
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(encoded)))
}

/// PDFium document loading and page rendering.
#[module]
pub struct Pdf;

#[module]
impl Pdf {
    /// Opens a PDF from an absolute native path and returns its title, page sizes and outline as JSON.
    /// An open document stays open when this fails.
    pub async fn open(file: String, password: String) -> Result<String, String> {
        blocking(move || open_file(&file, &password)).await.map_err(|error| error.to_string())?
    }

    /// Shows the system's open dialog. Returns the path of the chosen PDF, or an empty text.
    pub async fn pick() -> Result<String, String> {
        let dialog = OpenDialog::files()
            .title("打开 PDF")
            .filter(FileFilter::new("PDF 文档", ["pdf"]));
        let picked = pick_paths(dialog).await?;
        Ok(picked.and_then(|paths| paths.into_iter().next())
            .map(|path| path.to_string_lossy().into_owned()).unwrap_or_default())
    }

    /// Whether there is still a file at `path`.
    pub async fn exists(path: String) -> Result<bool, String> {
        blocking(move || PathBuf::from(path).is_file()).await.map_err(|error| error.to_string())
    }

    /// Closes the current document.
    pub async fn shutdown() -> Result<(), String> {
        blocking(|| {
            unsafe { ultra_pdf_close() };
            Ok(())
        }).await.map_err(|error| error.to_string())?
    }

    /// Searches from `page` on for a short time. Returns the matches and the page to go on with as JSON.
    pub async fn search(query: String, page: u32) -> Result<String, String> {
        blocking(move || {
            let query = path(&query)?;
            Ok(error(unsafe { ultra_pdf_search(query.as_ptr(), page as c_int) }, ""))
        }).await.map_err(|error| error.to_string())?
    }

    /// Returns the text between two points of a page, 0..1 from its top left corner, and where it
    /// is, as JSON. With `word`, the word at the first point.
    pub async fn select(page: u32, from_x: f32, from_y: f32, to_x: f32, to_y: f32,
                        word: bool) -> Result<String, String> {
        blocking(move || {
            Ok(error(unsafe {
                ultra_pdf_select(page as c_int, from_x, from_y, to_x, to_y, word)
            }, ""))
        }).await.map_err(|error| error.to_string())?
    }

    /// Returns the link at a point of a page as JSON, or `null`.
    pub async fn link(page: u32, x: f32, y: f32) -> Result<String, String> {
        blocking(move || Ok(error(unsafe { ultra_pdf_link(page as c_int, x, y) }, "null")))
            .await.map_err(|error| error.to_string())?
    }

    /// Renders one page to a PNG data URI, off the UI thread. Colors: 0 original, 1 sepia, 2 dark.
    pub async fn render(page: u32, width: u32, height: u32, rotation: u32,
                        pixel_ratio: f32, colors: u32) -> Result<String, String> {
        blocking(move || {
            let mut image = RawImage::default();
            if !unsafe {
                ultra_pdf_render(page as c_int, width as c_int, height as c_int,
                                 rotation as c_int, pixel_ratio, colors as c_int, &mut image)
            } {
                return Err(error(unsafe { ultra_pdf_error() }, "页面渲染失败"));
            }
            png_data_uri(image, true)
        }).await.map_err(|error| error.to_string())?
    }
}

/// Local camera hand tracking and gesture recognition.
#[module]
pub struct Gestures;

#[module]
impl Gestures {
    /// Returns the palm and landmark model paths for development or the installed app.
    pub fn models() -> String {
        let development = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../third_party/models");
        let directory = if development.exists() {
            development
        } else {
            std::env::var("HOME").map(PathBuf::from).unwrap_or_default()
                .join(".local/share/ultrapdf/models")
        };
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
                    Some(png_data_uri(image, false)?)
                } else {
                    None
                }
            } else {
                None
            };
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

    /// Rotates inference frames to match the application window orientation.
    pub fn rotation(degrees: u32) {
        unsafe { ultra_gesture_rotation(degrees as c_int) };
    }

    /// Clears the current gesture state before calibration or activation.
    pub fn reset() {
        unsafe { ultra_gesture_reset() };
    }
}

#[native_module("ultra-pdf-reader-native")]
fn native(registry: &mut Registry) {
    registry.module::<Pdf>().module::<Gestures>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> String {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/data").join(name)
            .to_string_lossy().into_owned()
    }

    #[test]
    fn pdfium_opens_and_renders_pages() {
        let file = CString::new(fixture("two-pages.pdf")).unwrap();
        assert!(unsafe { ultra_pdf_open(file.as_ptr(), std::ptr::null()) });
        assert_eq!(unsafe { ultra_pdf_page_count() }, 2);
        let mut image = RawImage::default();
        assert!(unsafe { ultra_pdf_render(0, 400, 700, 90, 1.0, 0, &mut image) });
        assert!(image.width > image.height);
        assert!(!image.data.is_null());
        let uri = png_data_uri(image, true).unwrap();
        assert!(uri.starts_with("data:image/png;base64,"));

        // The library holds one document, so this follows in the same test.
        let book: serde_json::Value = serde_json::from_str(&open_file(&fixture("book.pdf"), "").unwrap()).unwrap();
        assert_eq!(book["outline"][3]["title"], "几何");
        assert_eq!(book["pages"].as_array().unwrap().len(), 6);
        assert!(open_file(&fixture("locked.pdf"), "").unwrap_err().contains("密码"));
        let query = CString::new("golden").unwrap();
        let found: serde_json::Value =
            serde_json::from_str(&error(unsafe { ultra_pdf_search(query.as_ptr(), 0) }, "")).unwrap();
        assert!(found["matches"][0]["page"] == 1 && found["next"].as_i64().unwrap() > 1);
    }

    #[test]
    fn a_document_is_known_by_its_content() {
        let copy = std::env::temp_dir().join(format!("ultrapdf-copy-{}.pdf", std::process::id()));
        std::fs::copy(fixture("book.pdf"), &copy).unwrap();
        assert_eq!(fingerprint(&fixture("book.pdf")), fingerprint(&copy.to_string_lossy()));
        assert_ne!(fingerprint(&fixture("book.pdf")), fingerprint(&fixture("locked.pdf")));
        std::fs::remove_file(copy).unwrap();
    }
}
