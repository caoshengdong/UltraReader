//! Writes the sample books the application's tests and screenshots use:
//!
//! ```text
//! cargo run --offline --example fixtures -- <folder>
//! cargo run --offline --release --example fixtures -- --time
//! ```
//!
//! The second form opens each sample and two made-up novels of 20 MB from memory, and one of
//! them from a file it writes under `target/` and removes again, and prints how long that took.

#[path = "support/mod.rs"]
mod support;

use std::path::Path;
use std::time::Instant;

fn samples() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("sample.epub", support::sample_epub()),
        ("sample.fb2", support::sample_fb2()),
        ("sample-gbk.txt", support::sample_gbk_txt()),
        ("sample.mobi", support::mobi::sample_mobi()),
        ("sample.azw3", support::mobi::sample_azw3()),
        ("sample.cbz", support::sample_cbz()),
    ]
}

fn describe(name: &str, data: Vec<u8>) {
    let size = data.len();
    let started = Instant::now();
    match ultra_book::open_bytes(name, data) {
        Ok(book) => {
            let blocks: usize = book.sections.iter().map(|section| section.blocks.len()).sum();
            println!(
                "{name}: {size} bytes, opened in {:.2?}: \"{}\" by \"{}\" [{}], {} sections, {blocks} blocks, {} outline entries, {} pictures",
                started.elapsed(),
                book.title,
                book.author,
                book.language,
                book.sections.len(),
                book.outline.len(),
                book.pictures.len()
            );
        }
        Err(error) => println!("{name}: {error}"),
    }
}

/// A novel of about `size` bytes of UTF-8: chapters of paragraphs, one a line.
fn long_novel(size: usize) -> String {
    let mut text = String::with_capacity(size + 4096);
    let mut chapter = 0;
    while text.len() < size {
        chapter += 1;
        text.push_str(&format!("第{chapter}章 第{chapter}个夜晚\n\n"));
        for paragraph in 0..120 {
            text.push_str("　　海风从西边吹来，带着盐和铁锈的味道。她把灯芯剪齐，又添了半壶油，然后在日志上写下今天的日期和风向。");
            text.push_str(&format!("这是第{chapter}章的第{paragraph}段，石阶一共九十级，她数过很多遍，从来没有数错。\n"));
        }
        text.push('\n');
    }
    text
}

fn main() {
    let argument = std::env::args().nth(1);
    match argument.as_deref() {
        Some("--time") => {
            for (name, data) in samples() {
                describe(name, data);
            }
            let novel = long_novel(20 << 20);
            describe("novel-utf8.txt", novel.clone().into_bytes());
            let coded = encoding_rs::GBK.encode(&novel).0.into_owned();
            // Once more from a file, as the application opens it; the file is removed again.
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("novel-gbk.txt");
            if std::fs::write(&path, &coded).is_ok() {
                let started = Instant::now();
                let opened = ultra_book::open(&path);
                println!("novel-gbk.txt from its file: {:.2?}, {}", started.elapsed(), if opened.is_ok() { "opened" } else { "failed" });
                let _ = std::fs::remove_file(&path);
            }
            describe("novel-gbk.txt", coded);
        }
        Some(folder) => {
            let folder = Path::new(folder);
            if let Err(error) = std::fs::create_dir_all(folder) {
                eprintln!("{}: {error}", folder.display());
                std::process::exit(1);
            }
            for (name, data) in samples() {
                let path = folder.join(name);
                if let Err(error) = std::fs::write(&path, &data) {
                    eprintln!("{}: {error}", path.display());
                    std::process::exit(1);
                }
                match ultra_book::open(&path) {
                    Ok(book) => println!("{}: {} bytes, {} sections, {} pictures", path.display(), data.len(), book.sections.len(), book.pictures.len()),
                    Err(error) => {
                        eprintln!("{}: {error}", path.display());
                        std::process::exit(1);
                    }
                }
            }
        }
        None => {
            eprintln!("usage: fixtures <folder> | fixtures --time");
            std::process::exit(2);
        }
    }
}
