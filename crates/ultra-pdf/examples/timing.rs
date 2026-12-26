//! How long a page takes from the request to pixels that can be shown.
//!
//!   cargo run --offline --release --example timing -- <a PDF> [page] [width] [height] [rounds]
//!
//! It also draws the page into a bitmap that PDFium owns, with and without a copy of it, to tell
//! what the way a page is handed over costs.

use std::ffi::{CString, c_char, c_int, c_ulong, c_void};
use std::hint::black_box;
use std::time::{Duration, Instant};

use ultra_pdf::{Document, Image, PageColors, PixelOrder, apply_page_colors, recolor, warm_up_renderer};

// For the comparison only: the package itself never asks PDFium for memory to draw into.
unsafe extern "C" {
    fn FPDF_LoadDocument(path: *const c_char, password: *const c_char) -> *mut c_void;
    fn FPDF_LoadPage(document: *mut c_void, index: c_int) -> *mut c_void;
    fn FPDF_ClosePage(page: *mut c_void);
    fn FPDF_CloseDocument(document: *mut c_void);
    fn FPDFBitmap_CreateEx(width: c_int, height: c_int, format: c_int, first: *mut c_void, stride: c_int) -> *mut c_void;
    fn FPDFBitmap_FillRect(bitmap: *mut c_void, left: c_int, top: c_int, width: c_int, height: c_int, color: c_ulong) -> c_int;
    fn FPDFBitmap_GetBuffer(bitmap: *mut c_void) -> *mut c_void;
    fn FPDFBitmap_Destroy(bitmap: *mut c_void);
    fn FPDF_RenderPageBitmap(bitmap: *mut c_void, page: *mut c_void, x: c_int, y: c_int, width: c_int, height: c_int,
                             rotate: c_int, flags: c_int);
}

/// The middle and the least of the times, in milliseconds.
fn timed(rounds: usize, mut work: impl FnMut() -> Duration) -> String {
    let mut times: Vec<f64> = (0..rounds).map(|_| work().as_secs_f64() * 1000.0).collect();
    times.sort_by(f64::total_cmp);
    format!("{:7.2} ms (least {:7.2})", times[times.len() / 2], times[0])
}

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let number = |index: usize, default: i32| arguments.get(index).and_then(|text| text.parse().ok()).unwrap_or(default);
    let file = arguments.get(1).expect("a PDF");
    let (page, width, height, rounds) = (number(2, 1), number(3, 1700), number(4, 2400), number(5, 40) as usize);

    warm_up_renderer();
    let document = Document::open(file, "").unwrap();
    let first = document.render(page, width, height, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap();
    println!("rust: page {page} of {file} at {}x{} pixels, {rounds} rounds", first.width, first.height);

    println!("render                  {}", timed(rounds, || {
        let start = Instant::now();
        black_box(document.render(page, width, height, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap());
        start.elapsed()
    }));
    for (name, colors) in [("sepia", PageColors::Sepia), ("dark", PageColors::Dark)] {
        println!("colors {name:<6}           {}", timed(rounds, || {
            let mut image = first.clone();
            let start = Instant::now();
            apply_page_colors(&mut image, colors);
            let time = start.elapsed();
            black_box(image);
            time
        }));
    }
    for (name, colors) in [("original", 0), ("sepia", 1), ("dark", 2)] {
        println!("render + {name:<8}       {}", timed(rounds, || {
            let start = Instant::now();
            black_box(document.render_page(page, width, height, 0, 1.0, colors).unwrap());
            start.elapsed()
        }));
    }

    // Pixels without runs: paper, ink, grays and noise by rows, as the tests have them.
    let (wide, high) = (first.width as usize, first.height as usize);
    let mut noise = vec![0u8; wide * high * 4];
    let mut seed = 12345u32;
    for (index, bytes) in noise.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let pixel: u32 = match index / wide % 7 {
            0..3 => 0xffff_ffff,
            3 => 0xff00_0000,
            4 => (seed >> 20).wrapping_mul(0x01_0101),
            _ => seed,
        };
        *bytes = pixel.to_ne_bytes();
    }
    for (name, colors) in [("sepia", PageColors::Sepia), ("dark", PageColors::Dark)] {
        println!("colors {name:<6} of noise  {}", timed(rounds, || {
            let mut pixels = noise.clone();
            let start = Instant::now();
            recolor(&mut pixels, PixelOrder::Rgba, colors);
            let time = start.elapsed();
            black_box(pixels);
            time
        }));
    }

    // The same page drawn into memory of PDFium's own.
    let path = CString::new(file.as_str()).unwrap();
    let (w, h) = (first.width as c_int, first.height as c_int);
    let size = first.len();
    unsafe {
        let raw = FPDF_LoadDocument(path.as_ptr(), std::ptr::null());
        let draw = |keep: &mut dyn FnMut(&[u8])| {
            let loaded = FPDF_LoadPage(raw, page);
            let bitmap = FPDFBitmap_CreateEx(w, h, 3, std::ptr::null_mut(), 0);
            FPDFBitmap_FillRect(bitmap, 0, 0, w, h, 0xffff_ffff);
            FPDF_RenderPageBitmap(bitmap, loaded, 0, 0, w, h, 0, 0x01 | 0x10);
            keep(std::slice::from_raw_parts(FPDFBitmap_GetBuffer(bitmap).cast::<u8>(), size));
            FPDFBitmap_Destroy(bitmap);
            FPDF_ClosePage(loaded);
        };
        let mut same = false;
        draw(&mut |pixels| same = pixels == &first.pixels[..]);
        assert!(same, "both ways draw the same page");
        println!("render, PDFium's memory {}", timed(rounds, || {
            let start = Instant::now();
            draw(&mut |pixels| {
                black_box(pixels);
            });
            start.elapsed()
        }));
        println!("the same and a copy     {}", timed(rounds, || {
            let start = Instant::now();
            draw(&mut |pixels| {
                black_box(Image { width: w as u32, height: h as u32, pixels: pixels.to_vec(), order: PixelOrder::Rgba });
            });
            start.elapsed()
        }));
        FPDF_CloseDocument(raw);
    }
    println!("a copy alone            {}", timed(rounds, || {
        let start = Instant::now();
        black_box(first.pixels.clone());
        start.elapsed()
    }));
}
