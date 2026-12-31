//! The pictures of a book: how large they are, their pixels when a page shows them, and
//! drawing them at another size.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex, OnceLock};

use image::ImageDecoder;
use rayon::prelude::*;

use crate::model;

pub(crate) struct Decoded {
    pub width: u32,
    pub height: u32,
    /// Four bytes a pixel, the color not multiplied by the alpha.
    pub rgba: Vec<u8>,
    pub opaque: bool,
}

/// The decoded pictures that are kept: a comic shows the same few pages again and again.
const KEPT_BYTES: usize = 192 << 20;
const KEPT: usize = 12;

pub(crate) struct Pictures {
    source: Arc<dyn model::Pictures>,
    sizes: Mutex<HashMap<usize, Option<(u32, u32)>>>,
    /// The most recently used first.
    kept: Mutex<Vec<(usize, Arc<Decoded>)>>,
}

fn is_svg(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0x1F, 0x8B]) {
        return true;
    }
    let head = &bytes[..bytes.len().min(4096)];
    let head = String::from_utf8_lossy(head);
    let head = head.trim_start_matches('\u{FEFF}').trim_start();
    head.starts_with("<svg") || ((head.starts_with("<?xml") || head.starts_with("<!")) && head.contains("<svg"))
}

/// The fonts for the text of drawings: read once, and only when a book has a drawing.
fn svg_fonts() -> Arc<resvg::usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = resvg::usvg::fontdb::Database::new();
            #[cfg(not(target_os = "ios"))]
            db.load_system_fonts();
            #[cfg(target_os = "ios")]
            crate::system_font::phone_fonts().0.iter().for_each(|folder| db.load_fonts_dir(folder));
            for (generic, names) in [
                ("serif", ["Georgia", "Times New Roman", "Noto Serif", "DejaVu Serif"]),
                ("sans", ["Helvetica Neue", "Helvetica", "Noto Sans", "DejaVu Sans"]),
                ("mono", ["Menlo", "DejaVu Sans Mono", "Liberation Mono", "Noto Sans Mono"]),
            ] {
                let found = names.iter().find(|name| db.faces().any(|face| face.families.iter().any(|f| f.0 == **name)));
                if let Some(name) = found {
                    match generic {
                        "serif" => db.set_serif_family(*name),
                        "sans" => db.set_sans_serif_family(*name),
                        _ => db.set_monospace_family(*name),
                    }
                }
            }
            Arc::new(db)
        })
        .clone()
}

fn svg_tree(bytes: &[u8]) -> Option<resvg::usvg::Tree> {
    use resvg::usvg;
    let options = usvg::Options {
        // A drawing in a book shows what is in the book, never a file of this computer.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        fontdb: svg_fonts(),
        ..usvg::Options::default()
    };
    usvg::Tree::from_data(bytes, &options).ok()
}

fn svg_size(tree: &resvg::usvg::Tree) -> Option<(u32, u32)> {
    let size = tree.size();
    let (width, height) = (size.width().ceil(), size.height().ceil());
    (width >= 1.0 && height >= 1.0 && width <= 100_000.0 && height <= 100_000.0).then_some((width as u32, height as u32))
}

fn turned(orientation: image::metadata::Orientation) -> bool {
    use image::metadata::Orientation::*;
    matches!(orientation, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
}

fn read_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if let Ok(reader) = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()
        && reader.format().is_some()
        && let Ok(mut decoder) = reader.into_decoder()
    {
        let (width, height) = decoder.dimensions();
        let turned = decoder.orientation().map(turned).unwrap_or(false);
        if width == 0 || height == 0 {
            return None;
        }
        return Some(if turned { (height, width) } else { (width, height) });
    }
    if is_svg(bytes) {
        return svg_size(&svg_tree(bytes)?);
    }
    None
}

fn decode(bytes: &[u8]) -> Option<Decoded> {
    if let Ok(reader) = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()
        && reader.format().is_some()
    {
        let mut decoder = reader.into_decoder().ok()?;
        let orientation = decoder.orientation().ok();
        let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
        if let Some(orientation) = orientation {
            picture.apply_orientation(orientation);
        }
        let opaque = !picture.color().has_alpha();
        let picture = picture.into_rgba8();
        let (width, height) = picture.dimensions();
        if width == 0 || height == 0 {
            return None;
        }
        let rgba = picture.into_raw();
        let opaque = opaque || rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255);
        return Some(Decoded { width, height, rgba, opaque });
    }
    if is_svg(bytes) {
        let tree = svg_tree(bytes)?;
        let (width, height) = svg_size(&tree)?;
        // Drawn larger than it says it is, so that it stays sharp on a dense screen.
        let longer = width.max(height) as f32;
        let scale = (2400.0 / longer).clamp(0.05, 3.0);
        let (w, h) = (((width as f32 * scale).round() as u32).max(1), ((height as f32 * scale).round() as u32).max(1));
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
        let size = tree.size();
        let transform = resvg::tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
        resvg::render(&tree, transform, &mut pixmap.as_mut());
        let mut rgba = pixmap.take();
        let mut opaque = true;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            match pixel[3] as u32 {
                255 => {}
                0 => opaque = false,
                alpha => {
                    opaque = false;
                    for channel in &mut pixel[..3] {
                        *channel = ((*channel as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
                    }
                }
            }
        }
        return Some(Decoded { width: w, height: h, rgba, opaque });
    }
    None
}

/// A picture that cannot be read must never take the reader down with it.
fn guarded<T>(work: impl FnOnce() -> Option<T>) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok().flatten()
}

impl Pictures {
    pub(crate) fn new(source: Arc<dyn model::Pictures>) -> Self {
        Self { source, sizes: Mutex::default(), kept: Mutex::default() }
    }

    /// The width and height of a picture in its own pixels, from the head of its file.
    pub(crate) fn size(&self, index: usize) -> Option<(u32, u32)> {
        if let Some(size) = self.sizes.lock().unwrap_or_else(|e| e.into_inner()).get(&index) {
            return *size;
        }
        let size = guarded(|| {
            if index >= self.source.len() {
                return None;
            }
            read_size(&self.source.bytes(index)?)
        });
        self.sizes.lock().unwrap_or_else(|e| e.into_inner()).insert(index, size);
        size
    }

    pub(crate) fn get(&self, index: usize) -> Option<Arc<Decoded>> {
        {
            let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(at) = kept.iter().position(|(kept, _)| *kept == index) {
                let entry = kept.remove(at);
                let picture = entry.1.clone();
                kept.insert(0, entry);
                return Some(picture);
            }
        }
        let picture = Arc::new(guarded(|| {
            if index >= self.source.len() {
                return None;
            }
            decode(&self.source.bytes(index)?)
        })?);
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.retain(|(kept, _)| *kept != index);
        kept.insert(0, (index, picture.clone()));
        let mut bytes = 0;
        let mut keep = 0;
        for (_, picture) in kept.iter() {
            bytes += picture.rgba.len();
            if keep > 0 && (bytes > KEPT_BYTES || keep >= KEPT) {
                break;
            }
            keep += 1;
        }
        kept.truncate(keep);
        Some(picture)
    }
}

/// The Catmull-Rom curve: sharp, and without the rings of wider ones.
fn curve(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        1.5 * x * x * x - 2.5 * x * x + 1.0
    } else if x < 2.0 {
        -0.5 * x * x * x + 2.5 * x * x - 4.0 * x + 2.0
    } else {
        0.0
    }
}

/// For every pixel of the result, the first pixel of the source it is made of and how much
/// each of `taps` pixels from there counts.
struct Weights {
    taps: usize,
    first: Vec<u32>,
    weights: Vec<f32>,
}

fn weights(source: u32, from: f32, span: f32, result: u32) -> Weights {
    let step = span / result as f32;
    // Making a picture smaller, every pixel of the result is made of all it covers.
    let spread = step.max(1.0);
    let reach = 2.0 * spread;
    let taps = ((reach * 2.0).ceil() as usize + 1).min(source as usize).max(1);
    let mut first = Vec::with_capacity(result as usize);
    let mut all = vec![0.0f32; result as usize * taps];
    let last = source as i64 - 1;
    for (pixel, weights) in all.chunks_exact_mut(taps).enumerate() {
        let center = from + (pixel as f32 + 0.5) * step - 0.5;
        let low = (center - reach).ceil() as i64;
        let high = (center + reach).floor() as i64;
        let start = low.clamp(0, (source as i64 - taps as i64).max(0));
        let mut sum = 0.0;
        for at in low..=high {
            let weight = curve((at as f32 - center) / spread);
            // Past the edge, the pixel of the edge counts again.
            let slot = (at.clamp(0, last) - start).clamp(0, taps as i64 - 1) as usize;
            weights[slot] += weight;
            sum += weight;
        }
        if sum.abs() > 1e-6 {
            for weight in weights.iter_mut() {
                *weight /= sum;
            }
        } else {
            weights[0] = 1.0;
        }
        first.push(start as u32);
    }
    Weights { taps, first, weights: all }
}

/// A part of a picture, in its own pixels.
#[derive(Clone, Copy)]
pub(crate) struct Crop {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Draws a part of a picture over the pixels `x..x + width`, `y..y + height` of a bitmap of
/// opaque pixels, `brightness` being 1 for the picture as it is.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    target: &mut [u8],
    target_width: u32,
    target_height: u32,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
    picture: &Decoded,
    crop: Crop,
    brightness: f32,
) {
    if width == 0 || height == 0 || picture.width == 0 || picture.height == 0 {
        return;
    }
    if picture.rgba.len() < picture.width as usize * picture.height as usize * 4 {
        return;
    }
    // The part of the destination that is on the bitmap.
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + width as i64).min(target_width as i64);
    let y1 = (y + height as i64).min(target_height as i64);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let across = weights(picture.width, crop.x, crop.width, width);
    let down = weights(picture.height, crop.y, crop.height, height);
    let columns = (x1 - x0) as usize;
    let skip = (x0 - x) as usize;
    let stride = target_width as usize * 4;
    let source_stride = picture.width as usize * 4;
    let opaque = picture.opaque;
    let band = 48usize;
    let rows = &mut target[y0 as usize * stride..y1 as usize * stride];
    rows.par_chunks_mut(stride * band).enumerate().for_each(|(band_index, rows)| {
        let top = (y0 - y) as usize + band_index * band;
        let count = rows.len() / stride;
        // The rows of the source this band is made of, made as wide as the result first.
        let source_top = down.first[top] as usize;
        let source_bottom = (down.first[top + count - 1] as usize + down.taps).min(picture.height as usize);
        let mut narrow = vec![0.0f32; (source_bottom - source_top) * columns * 4];
        for (row, out) in narrow.chunks_exact_mut(columns * 4).enumerate() {
            let source = &picture.rgba[(source_top + row) * source_stride..][..source_stride];
            for (column, out) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let pixel = skip + column;
                let first = across.first[pixel] as usize;
                let weights = &across.weights[pixel * across.taps..][..across.taps];
                let mut sum = [0.0f32; 4];
                for (tap, weight) in weights.iter().enumerate() {
                    let source = &source[(first + tap) * 4..][..4];
                    if opaque {
                        sum[0] += source[0] as f32 * weight;
                        sum[1] += source[1] as f32 * weight;
                        sum[2] += source[2] as f32 * weight;
                    } else {
                        let alpha = source[3] as f32 * weight;
                        sum[0] += source[0] as f32 * alpha;
                        sum[1] += source[1] as f32 * alpha;
                        sum[2] += source[2] as f32 * alpha;
                        sum[3] += alpha;
                    }
                }
                out.copy_from_slice(&sum);
            }
        }
        let mut sums = vec![0.0f32; columns * 4];
        for (row, out) in rows.chunks_exact_mut(stride).enumerate() {
            let pixel = top + row;
            let first = down.first[pixel] as usize - source_top;
            let weights = &down.weights[pixel * down.taps..][..down.taps];
            sums.fill(0.0);
            for (tap, weight) in weights.iter().enumerate() {
                if *weight == 0.0 {
                    continue;
                }
                let Some(source) = narrow.get((first + tap) * columns * 4..(first + tap + 1) * columns * 4) else { continue };
                for (sum, value) in sums.iter_mut().zip(source) {
                    *sum += value * weight;
                }
            }
            let out = &mut out[x0 as usize * 4..x1 as usize * 4];
            for (out, sum) in out.as_chunks_mut::<4>().0.iter_mut().zip(sums.as_chunks::<4>().0) {
                if opaque {
                    out[0] = (sum[0] * brightness + 0.5).clamp(0.0, 255.0) as u8;
                    out[1] = (sum[1] * brightness + 0.5).clamp(0.0, 255.0) as u8;
                    out[2] = (sum[2] * brightness + 0.5).clamp(0.0, 255.0) as u8;
                } else {
                    // The color is multiplied by its alpha here: it goes over what is there.
                    let alpha = (sum[3] / 255.0).clamp(0.0, 1.0);
                    let under = 1.0 - alpha;
                    for channel in 0..3 {
                        let over = (sum[channel] / 255.0).clamp(0.0, 255.0 * alpha) * brightness;
                        out[channel] = (over + out[channel] as f32 * under + 0.5).clamp(0.0, 255.0) as u8;
                    }
                }
                out[3] = 255;
            }
        }
    });
}
