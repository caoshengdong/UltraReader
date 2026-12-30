//! The colors of a page for reading: as printed, on warm paper, or light on dark.

use crate::{Image, PixelOrder};

/// How a rendered page is recolored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PageColors {
    #[default]
    Original,
    Sepia,
    Dark,
}

impl PageColors {
    /// 0 original, 1 sepia, 2 dark. A number below is original, one above is dark.
    pub fn from_index(index: i32) -> Self {
        match index.clamp(0, 2) {
            0 => Self::Original,
            1 => Self::Sepia,
            _ => Self::Dark,
        }
    }
}

/// What becomes black, what becomes white, and how much darker what lies between gets, for each
/// step of [`darken`].
const STEPS: [(f32, f32, f32); 3] = [(15.0, 240.0, 1.2), (35.0, 220.0, 1.5), (60.0, 200.0, 1.9)];

/// Makes pale text of a scan darker and its grayish paper white, in three steps. 0 changes nothing.
/// The fourth byte of a pixel stays as it is.
pub fn darken(pixels: &mut [u8], step: u32) {
    let Some(&(black, white, power)) = step.checked_sub(1).map(|step| &STEPS[(step as usize).min(STEPS.len() - 1)]) else {
        return;
    };
    let after: [u8; 256] = std::array::from_fn(|value| {
        (((value as f32 - black) / (white - black)).clamp(0.0, 1.0).powf(power) * 255.0).round() as u8
    });
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let parts = (pixels.len() / 2_000_000).clamp(1, cores.max(1));
    let part = pixels.len().div_ceil(4 * parts).max(1) * 4;
    std::thread::scope(|scope| {
        for part in pixels.chunks_mut(part) {
            let after = &after;
            scope.spawn(move || {
                for pixel in part.as_chunks_mut::<4>().0 {
                    for byte in &mut pixel[..3] {
                        *byte = after[*byte as usize];
                    }
                }
            });
        }
    });
}

/// Every value a byte can take, between black and white as the page shows them, for each byte of
/// a pixel as it is stored.
type Between = [[u8; 256]; 3];

/// Recolors a rendered page for reading. Dark keeps the hue of colored content.
pub fn apply_page_colors(image: &mut Image, colors: PageColors) {
    recolor(&mut image.pixels, image.order, colors);
}

/// Recolors pixels of four bytes, the fourth of which stays as it is.
pub fn recolor(pixels: &mut [u8], order: PixelOrder, colors: PageColors) {
    if colors == PageColors::Original || pixels.len() < 4 {
        return;
    }
    let dark = colors == PageColors::Dark;
    // What black and white become once the lightness is turned over for a dark page: blue,
    // green, red.
    let black: [i32; 3] = if dark { [30, 25, 24] } else { [42, 54, 67] };
    let white: [i32; 3] = if dark { [220, 216, 214] } else { [217, 236, 246] };
    let mut between: Between = [[0; 256]; 3];
    for (stored, values) in between.iter_mut().enumerate() {
        let channel = if order == PixelOrder::Rgba { 2 - stored } else { stored };
        for (value, result) in values.iter_mut().enumerate() {
            *result = (black[channel] + (white[channel] - black[channel]) * value as i32 / 255) as u8;
        }
    }

    // A page on a large screen has tens of millions of pixels: every core takes a part of them.
    let count = pixels.len() / 4;
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let parts = (count / 500_000).clamp(1, cores.max(1));
    let between = &between;
    std::thread::scope(|scope| {
        let mut rest = &mut pixels[..count * 4];
        let mut start = 0;
        let mut first: &mut [u8] = &mut [];
        for index in 0..parts {
            let end = count * (index + 1) / parts;
            let (part, others) = rest.split_at_mut((end - start) * 4);
            rest = others;
            start = end;
            if index == 0 {
                first = part;
            } else {
                scope.spawn(move || recolor_part(part, between, dark));
            }
        }
        recolor_part(first, between, dark);
    });
}

fn recolor_part(part: &mut [u8], between: &Between, dark: bool) {
    let mut pixels = part.as_chunks_mut::<4>().0.iter_mut();
    let Some(mut pixel) = pixels.next() else {
        return;
    };
    loop {
        // A pixel as one number, its first byte the lowest: so it is read, compared and
        // written at once.
        let now = u32::from_le_bytes(*pixel);
        let stored = [now & 0xff, now >> 8 & 0xff, now >> 16 & 0xff];
        let darkest = stored[0].min(stored[1]).min(stored[2]) as i32;
        let lightest = stored[0].max(stored[1]).max(stored[2]) as i32;
        let turn = if dark { 255 - darkest - lightest } else { 0 };
        let turned = |byte: usize| u32::from(between[byte][(stored[byte] as i32 + turn).clamp(0, 255) as u8 as usize]);
        let after = turned(0) | turned(1) << 8 | turned(2) << 16 | now & 0xff00_0000;
        *pixel = after.to_le_bytes();
        // A page is paper and ink for the most part: a pixel like the one before it, which
        // most are, takes the color that one took. This is a loop of its own with nothing but
        // a comparison in it: as one case of the loop around it, it was compiled without a
        // branch, and every pixel of a run was worked out anew.
        loop {
            let Some(next) = pixels.next() else {
                return;
            };
            if u32::from_le_bytes(*next) != now {
                pixel = next;
                break;
            }
            *next = after.to_le_bytes();
        }
    }
}
