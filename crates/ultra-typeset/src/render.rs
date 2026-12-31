//! Draws a page: the paper, what lies under the text, the pictures, and the glyphs from
//! masks that are made once for a face, a size and a quarter of a pixel.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use rayon::prelude::*;

use crate::fonts::{Face, fonts};
use crate::page::{Page, Tone};
use crate::para::EMBOLDEN;
use crate::pictures::{self, Crop};
use crate::{Colors, Content, Typeset};

/// How far the outlines lean where an italic face is made up.
const SLANT: f32 = 0.2;
/// Places between two pixels a glyph can stand at.
const PHASES: f32 = 4.0;
const KEPT_BYTES: usize = 96 << 20;
const SHARDS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    face: u32,
    glyph: u16,
    /// How much is added around the outline, in thousandths of an em.
    thicker: u16,
    slant: bool,
    phase: u8,
    /// The size of an em in pixels across and down, as the bits of the numbers.
    across: u32,
    down: u32,
}

/// How much of every pixel a glyph covers.
struct Mask {
    /// From the pen to the left edge, and from the base line to the top edge.
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    cover: Box<[u8]>,
}

struct Masks {
    shards: Vec<Mutex<HashMap<Key, Option<Arc<Mask>>>>>,
    bytes: AtomicUsize,
}

fn masks() -> &'static Masks {
    static MASKS: OnceLock<Masks> = OnceLock::new();
    MASKS.get_or_init(|| Masks { shards: (0..SHARDS).map(|_| Mutex::default()).collect(), bytes: AtomicUsize::new(0) })
}

impl Masks {
    fn shard(&self, key: &Key) -> &Mutex<HashMap<Key, Option<Arc<Mask>>>> {
        let mix = (key.glyph as usize).wrapping_mul(31) ^ (key.face as usize).wrapping_mul(131) ^ key.phase as usize ^ (key.down as usize >> 7);
        &self.shards[mix % SHARDS]
    }

    fn get(&self, key: Key, face: &Face) -> Option<Arc<Mask>> {
        if let Some(found) = self.shard(&key).lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return found.clone();
        }
        let mask = draw_mask(&key, face).map(Arc::new);
        let bytes = mask.as_ref().map_or(0, |mask| mask.cover.len()) + 64;
        if self.bytes.fetch_add(bytes, Ordering::Relaxed) + bytes > KEPT_BYTES {
            // Too much is kept: start over. What a page needs is made again at once.
            for shard in &self.shards {
                shard.lock().unwrap_or_else(|e| e.into_inner()).clear();
            }
            self.bytes.store(bytes, Ordering::Relaxed);
        }
        self.shard(&key).lock().unwrap_or_else(|e| e.into_inner()).insert(key, mask.clone());
        mask
    }
}

fn draw_mask(key: &Key, face: &Face) -> Option<Mask> {
    let outline = face.outline(key.glyph)?;
    let across = f32::from_bits(key.across) / face.upem;
    let down = f32::from_bits(key.down) / face.upem;
    let slant = if key.slant { SLANT } else { 0.0 };
    let bounds = outline.path.bounds();
    let thicker = key.thicker as f32 / 1000.0 * face.upem;
    let grow = thicker / 2.0;
    let (x0, x1) = (bounds.left() - grow, bounds.right() + grow);
    let (y0, y1) = (bounds.top() - grow, bounds.bottom() + grow);
    let phase = key.phase as f32 / PHASES;
    let lean = |y: f32| slant * y;
    let left = ((x0 + lean(y0).min(lean(y1))) * across + phase).floor() - 1.0;
    let right = ((x1 + lean(y0).max(lean(y1))) * across + phase).ceil() + 1.0;
    let top = (-y1 * down).floor() - 1.0;
    let bottom = (-y0 * down).ceil() + 1.0;
    let (width, height) = (right - left, bottom - top);
    if !(width >= 1.0 && height >= 1.0 && width <= 8192.0 && height <= 8192.0) {
        return None;
    }
    let mut mask = tiny_skia::Mask::new(width as u32, height as u32)?;
    let transform = tiny_skia::Transform::from_row(across, 0.0, across * slant, -down, phase - left, -top);
    mask.fill_path(&outline.path, tiny_skia::FillRule::Winding, true, transform);
    if key.thicker > 0 {
        let stroke = tiny_skia::Stroke { width: thicker, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
        if let Some(thick) = outline.path.stroke(&stroke, across.max(down).max(0.01)) {
            mask.fill_path(&thick, tiny_skia::FillRule::Winding, true, transform);
        }
    }
    Some(Mask { left: left as i32, top: top as i32, width: width as u32, height: height as u32, cover: mask.take().into_boxed_slice() })
}

struct Job {
    mask: Arc<Mask>,
    x: i32,
    y: i32,
    link: bool,
}

/// How much darker the edges of dark letters get. Coverage alone draws a thin stroke that falls
/// between two rows of pixels as two rows of light grey, and small type looks faint and out of
/// focus. Skia, which draws the text of Chrome, does the same by 0.5; the text of macOS is heavier.
const CONTRAST: f32 = 0.75;

/// What a pixel takes of a color, by how much of it a letter covers. Light letters on a dark page
/// look heavy as they are, and get little of it.
fn contrast_table(color: [u8; 3]) -> [u8; 256] {
    let linear = |channel: u8| (channel as f32 / 255.0).powf(2.2);
    let luminance = 0.2126 * linear(color[0]) + 0.7152 * linear(color[1]) + 0.0722 * linear(color[2]);
    let contrast = CONTRAST * (1.0 - luminance);
    std::array::from_fn(|cover| {
        let cover = cover as f32 / 255.0;
        ((cover + (1.0 - cover) * contrast * cover) * 255.0).round() as u8
    })
}

/// A rectangle of whole pixels in one color.
struct Bar {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    color: [u8; 3],
}

fn mix(a: [u8; 3], b: [u8; 3], part: f32) -> [u8; 3] {
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * part).round().clamp(0.0, 255.0) as u8;
    [channel(a[0], b[0]), channel(a[1], b[1]), channel(a[2], b[2])]
}

fn fill_bars(out: &mut [u8], width: u32, height: u32, bars: &[Bar]) {
    let stride = width as usize * 4;
    for bar in bars {
        let x0 = bar.x0.clamp(0, width as i64) as usize;
        let x1 = bar.x1.clamp(0, width as i64) as usize;
        let y0 = bar.y0.clamp(0, height as i64) as usize;
        let y1 = bar.y1.clamp(0, height as i64) as usize;
        if x1 <= x0 {
            continue;
        }
        for row in y0..y1 {
            for pixel in out[row * stride + x0 * 4..row * stride + x1 * 4].as_chunks_mut::<4>().0 {
                pixel[..3].copy_from_slice(&bar.color);
            }
        }
    }
}

/// A bar from lengths in points: its edges on whole pixels, and never thinner than one.
fn bar(x: f32, y: f32, width: f32, height: f32, across: f32, down: f32, color: [u8; 3]) -> Bar {
    let x0 = (x * across).round() as i64;
    let y0 = (y * down).round() as i64;
    let x1 = (((x + width) * across).round() as i64).max(x0 + 1);
    let y1 = (((y + height) * down).round() as i64).max(y0 + 1);
    Bar { x0, y0, x1, y1, color }
}

pub(crate) fn render(typeset: &Typeset, page: usize, width: u32, height: u32, colors: &Colors) -> Vec<u8> {
    let count = width as usize * height as usize;
    let mut out = vec![0u8; count * 4];
    if count == 0 {
        return out;
    }
    let stride = width as usize * 4;
    let paper = [colors.paper[0], colors.paper[1], colors.paper[2], 255];
    out.par_chunks_mut(stride * 64).for_each(|rows| {
        for pixel in rows.as_chunks_mut::<4>().0 {
            *pixel = paper;
        }
    });
    let brightness = if colors.dim_pictures { 0.8 } else { 1.0 };

    let laid = match &typeset.content {
        Content::Pictures(pages) => {
            // A page of a comic: its picture, as large as the bitmap lets it be.
            if let Some((picture, _, _)) = pages.get(page)
                && let Some(picture) = typeset.pictures.get(*picture)
            {
                let (w, h) = (picture.width as f32, picture.height as f32);
                let scale = (width as f32 / w).min(height as f32 / h);
                let mut dw = ((w * scale).round() as u32).clamp(1, width);
                let mut dh = ((h * scale).round() as u32).clamp(1, height);
                // A pixel short of an edge is rounding: the picture fills the bitmap.
                if width - dw <= 2 {
                    dw = width;
                }
                if height - dh <= 2 {
                    dh = height;
                }
                let crop = Crop { x: 0.0, y: 0.0, width: w, height: h };
                pictures::draw(&mut out, width, height, ((width - dw) / 2) as i64, ((height - dh) / 2) as i64, dw, dh, &picture, crop, brightness);
            }
            return out;
        }
        Content::Text(laid) => laid,
    };
    let Some(page) = laid.pages.get(page) else { return out };
    let g = &typeset.geometry;
    let across = width as f32 / g.page_width;
    let down = height as f32 / g.page_height;

    // What lies under the text.
    let under: Vec<Bar> = page
        .fills
        .iter()
        .map(|fill| {
            let color = match fill.tone {
                Tone::Rule => mix(colors.paper, colors.ink, 0.5),
                Tone::Bar => mix(colors.paper, colors.ink, 0.3),
                Tone::Shade => mix(colors.paper, colors.ink, 0.06),
            };
            bar(fill.x, fill.y, fill.width, fill.height, across, down, color)
        })
        .collect();
    fill_bars(&mut out, width, height, &under);

    draw_pictures(typeset, page, &mut out, width, height, across, down, brightness);
    draw_text(page, &mut out, width, height, across, down, colors, typeset.settings.weight.clamp(0.0, 0.2));
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_pictures(typeset: &Typeset, page: &Page, out: &mut [u8], width: u32, height: u32, across: f32, down: f32, brightness: f32) {
    let mut place = |picture: usize, x: f32, y: f32, w: f32, h: f32| {
        let Some(picture) = typeset.pictures.get(picture) else { return };
        let x0 = (x * across).round() as i64;
        let y0 = (y * down).round() as i64;
        let x1 = ((x + w) * across).round() as i64;
        let y1 = ((y + h) * down).round() as i64;
        if x1 <= x0 || y1 <= y0 || x1 - x0 > 1 << 16 || y1 - y0 > 1 << 16 {
            return;
        }
        let crop = Crop { x: 0.0, y: 0.0, width: picture.width as f32, height: picture.height as f32 };
        pictures::draw(out, width, height, x0, y0, (x1 - x0) as u32, (y1 - y0) as u32, &picture, crop, brightness);
    };
    for picture in &page.pictures {
        place(picture.picture, picture.x, picture.y, picture.width, picture.height);
    }
    for line in &page.lines {
        for picture in &line.pictures {
            place(picture.picture, picture.x, line.baseline - picture.above, picture.width, picture.height);
        }
    }
}

fn draw_text(page: &Page, out: &mut [u8], width: u32, height: u32, across: f32, down: f32, colors: &Colors, weight: f32) {
    let faces = fonts().faces();
    let cache = masks();
    // Every glyph of the page: which mask, and where.
    struct Wanted {
        key: Key,
        x: i32,
        y: i32,
        link: bool,
    }
    let mut wanted = Vec::new();
    let mut over = Vec::new();
    let mut emoji = Vec::new();
    for line in &page.lines {
        let base = line.baseline * down;
        for run in &line.runs {
            let color = if run.link { colors.link } else { colors.ink };
            if run.font.is_missing() {
                // No font has the character: a small box.
                for glyph in &run.glyphs {
                    let (w, h) = (run.size * 0.5, run.size * 0.68);
                    let x = glyph.x + run.size * 0.06;
                    let y = line.baseline - glyph.rise - h;
                    let thin = (run.size * 0.05).max(0.5);
                    let color = mix(colors.paper, color, 0.7);
                    over.push(bar(x, y, w, thin, across, down, color));
                    over.push(bar(x, y + h - thin, w, thin, across, down, color));
                    over.push(bar(x, y, thin, h, across, down, color));
                    over.push(bar(x + w - thin, y, thin, h, across, down, color));
                }
                continue;
            }
            if faces.get(run.font.face as usize).is_none() {
                continue;
            }
            let (em_across, em_down) = (run.size * across, run.size * down);
            let face = faces[run.font.face as usize];
            for glyph in &run.glyphs {
                let x = glyph.x * across;
                if let Some(bitmap) = face.bitmap(glyph.id, em_down) {
                    // The picture of an emoji, scaled to the type.
                    let scale = em_down / bitmap.em;
                    let left = x + bitmap.x * scale * across / down;
                    let bottom = base - glyph.rise * down - bitmap.y * scale;
                    let (w, h) = (bitmap.picture.width as f32 * scale * across / down, bitmap.picture.height as f32 * scale);
                    emoji.push((bitmap, left.round() as i64, (bottom - h).round() as i64, w.round().max(1.0) as u32, h.round().max(1.0) as u32));
                    continue;
                }
                let mut whole = x.floor();
                let mut phase = ((x - whole) * PHASES).round();
                if phase >= PHASES {
                    phase = 0.0;
                    whole += 1.0;
                }
                wanted.push(Wanted {
                    key: Key {
                        face: run.font.face,
                        glyph: glyph.id,
                        thicker: ((if run.font.embolden { EMBOLDEN } else { 0.0 } + weight) * 1000.0).round() as u16,
                        slant: run.font.slant,
                        phase: phase as u8,
                        across: em_across.to_bits(),
                        down: em_down.to_bits(),
                    },
                    x: whole as i32,
                    // Base lines stand on whole pixels: the feet of the letters stay sharp.
                    y: (base - glyph.rise * down).round() as i32,
                    link: run.link,
                });
            }
        }
        for stroke in &line.strokes {
            let color = if stroke.link { colors.link } else { colors.ink };
            over.push(bar(stroke.x0, line.baseline + stroke.below, stroke.x1 - stroke.x0, stroke.thickness, across, down, color));
        }
    }

    let jobs: Vec<Job> = wanted
        .par_iter()
        .with_min_len(64)
        .filter_map(|wanted| {
            let face = faces.get(wanted.key.face as usize)?;
            let mask = cache.get(wanted.key, face)?;
            Some(Job { x: wanted.x + mask.left, y: wanted.y + mask.top, mask, link: wanted.link })
        })
        .collect();

    let (ink_table, link_table) = (contrast_table(colors.ink), contrast_table(colors.link));

    // The page in bands of rows, each drawn by one thread.
    let band = 96usize;
    let bands = (height as usize).div_ceil(band);
    let mut in_band: Vec<Vec<u32>> = vec![Vec::new(); bands];
    for (index, job) in jobs.iter().enumerate() {
        let top = job.y.max(0) as usize;
        let bottom = (job.y + job.mask.height as i32).min(height as i32);
        if bottom <= 0 || top >= height as usize {
            continue;
        }
        for slot in &mut in_band[top / band..=(bottom as usize - 1) / band] {
            slot.push(index as u32);
        }
    }
    let stride = width as usize * 4;
    out.par_chunks_mut(stride * band).zip(in_band.par_iter()).enumerate().for_each(|(index, (rows, jobs_here))| {
        let first_row = (index * band) as i32;
        let row_count = (rows.len() / stride) as i32;
        for job in jobs_here {
            let job = &jobs[*job as usize];
            let mask = &job.mask;
            let x0 = job.x.max(0);
            let x1 = (job.x + mask.width as i32).min(width as i32);
            if x1 <= x0 {
                continue;
            }
            let y0 = job.y.max(first_row);
            let y1 = (job.y + mask.height as i32).min(first_row + row_count);
            let (color, table) = if job.link { (colors.link, &link_table) } else { (colors.ink, &ink_table) };
            let [r, g, b] = color.map(|channel| channel as u32);
            for y in y0..y1 {
                let cover = &mask.cover[(y - job.y) as usize * mask.width as usize..][(x0 - job.x) as usize..(x1 - job.x) as usize];
                let row = &mut rows[(y - first_row) as usize * stride..][x0 as usize * 4..x1 as usize * 4];
                for (pixel, cover) in row.as_chunks_mut::<4>().0.iter_mut().zip(cover) {
                    let a = table[*cover as usize] as u32;
                    if a == 0 {
                        continue;
                    }
                    if a == 255 {
                        pixel[0] = r as u8;
                        pixel[1] = g as u8;
                        pixel[2] = b as u8;
                        continue;
                    }
                    let blend = |under: u8, over: u32| {
                        let value = under as u32 * (255 - a) + over * a;
                        ((value + 128 + (value >> 8)) >> 8) as u8
                    };
                    pixel[0] = blend(pixel[0], r);
                    pixel[1] = blend(pixel[1], g);
                    pixel[2] = blend(pixel[2], b);
                }
            }
        }
    });
    for (bitmap, x, y, w, h) in emoji {
        let crop = Crop { x: 0.0, y: 0.0, width: bitmap.picture.width as f32, height: bitmap.picture.height as f32 };
        pictures::draw(out, width, height, x, y, w, h, &bitmap.picture, crop, 1.0);
    }
    fill_bars(out, width, height, &over);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edges_of_dark_letters_are_darkened() {
        let dark = contrast_table([24, 24, 26]);
        let light = contrast_table([255, 255, 255]);
        for table in [&dark, &light] {
            assert_eq!((table[0], table[255]), (0, 255));
            assert!(table.is_sorted());
        }
        assert!(dark[128] > 165 && dark[128] < 180, "{}", dark[128]);
        assert!(light.iter().enumerate().all(|(cover, drawn)| cover == *drawn as usize));
    }
}
