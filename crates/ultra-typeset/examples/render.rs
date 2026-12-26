//! Typesets a sample book and writes every page as a PNG, light and dark, with timings.
//!
//! `cargo run --release --example render -- <out-dir>`

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ultra_typeset::{Colors, Family, Settings, Typeset, font_families};

mod books;
use books::{novel, sample};

fn save(path: &Path, bitmap: &[u8], width: u32, height: u32) {
    image::save_buffer(path, bitmap, width, height, image::ColorType::Rgba8).expect("a PNG is written");
}

fn milliseconds(from: Instant) -> f64 {
    from.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "pages".to_string());
    let out = Path::new(&out);
    std::fs::create_dir_all(out).expect("the directory for the pages");

    let started = Instant::now();
    for family in [Family::Serif, Family::Sans] {
        let picked = font_families(family);
        println!("{family:?}: {}", picked.iter().map(|(what, name)| format!("{what} = {name}")).collect::<Vec<_>>().join(", "));
    }
    println!("fonts of the system read in {:.0} ms", milliseconds(started));

    let book = Arc::new(sample());
    let started = Instant::now();
    let pages = Typeset::new(book.clone(), Settings::default());
    println!("sample: {} pages laid out in {:.1} ms", pages.page_count(), milliseconds(started));
    for entry in pages.outline() {
        println!("  {}{} … page {}", "  ".repeat(entry.depth as usize), entry.title, entry.page + 1);
    }
    let (width, height) = (840, 1190);
    for (name, colors) in [("light", Colors::LIGHT), ("dark", Colors::DARK)] {
        for page in 0..pages.page_count() {
            let started = Instant::now();
            let bitmap = pages.render(page, width, height, &colors);
            let first = milliseconds(started);
            let started = Instant::now();
            let again = pages.render(page, width, height, &colors);
            assert_eq!(bitmap.len(), again.len());
            println!("  {name} page {:>2}: {first:6.1} ms, again {:5.1} ms", page + 1, milliseconds(started));
            save(&out.join(format!("{name}-{:02}.png", page + 1)), &bitmap, width, height);
        }
    }
    // The same book in the other family and in larger type, to see that both hold up.
    let sans = Typeset::new(book.clone(), Settings { family: Family::Sans, ..Settings::default() });
    for page in 0..sans.page_count() {
        save(&out.join(format!("sans-{:02}.png", page + 1)), &sans.render(page, width, height, &Colors::LIGHT), width, height);
    }

    for (name, chinese) in [("english", false), ("chinese", true)] {
        let book = Arc::new(novel(300_000, chinese));
        let characters: usize = book.sections.iter().flat_map(|s| &s.blocks).map(|b| b.plain_text().chars().count()).sum();
        let started = Instant::now();
        let pages = Typeset::new(book.clone(), Settings::default());
        let layout = milliseconds(started);
        let started = Instant::now();
        let again = Typeset::new(book, Settings { font_size: 13.0, ..Settings::default() });
        println!(
            "{name} novel of {characters} characters: {} pages in {layout:.0} ms; at 13 pt {} pages in {:.0} ms",
            pages.page_count(),
            again.page_count(),
            milliseconds(started)
        );
        // A full page of text at the size of a dense screen: the first time (masks of the
        // glyphs are made), and pages after it.
        let full = (2..pages.page_count()).find(|page| pages.page_text(*page).chars().count() > if chinese { 700 } else { 1500 }).unwrap_or(1);
        let started = Instant::now();
        let bitmap = pages.render(full, 1700, 2400, &Colors::LIGHT);
        let first = milliseconds(started);
        let mut times = Vec::new();
        for page in full + 1..(full + 21).min(pages.page_count()) {
            let started = Instant::now();
            let bitmap = pages.render(page, 1700, 2400, &Colors::LIGHT);
            times.push(milliseconds(started));
            assert_eq!(bitmap.len(), 1700 * 2400 * 4);
        }
        let started = Instant::now();
        let _ = pages.render(full, 1700, 2400, &Colors::LIGHT);
        let again = milliseconds(started);
        times.sort_by(f64::total_cmp);
        println!(
            "  a page of {} characters at 1700×2400: first {first:.1} ms, the same again {again:.1} ms, the next {} pages median {:.1} ms, slowest {:.1} ms",
            pages.page_text(full).chars().count(),
            times.len(),
            times.get(times.len() / 2).copied().unwrap_or(0.0),
            times.last().copied().unwrap_or(0.0),
        );
        save(&out.join(format!("novel-{name}.png")), &bitmap, 1700, 2400);
        let started = Instant::now();
        let (found, next) = pages.search(if chinese { "的一" } else { "the morning" }, 0, Instant::now() + std::time::Duration::from_secs(10));
        println!("  search of the whole book: {} matches in {:.0} ms (went on to page {next})", found.len(), milliseconds(started));
    }
}
