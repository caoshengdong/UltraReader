//! What the shelf shows of a file that is not open: its cover, and what it says of itself.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use ultra_typeset::model::{Block, BlockKind, Book, Kind, Section};
use ultra_typeset::{Colors, Settings, Typeset};

/// The largest cover, in pixels.
const WIDTH: u32 = 264;
const HEIGHT: u32 = 396;
const MOST_FILES: usize = 5000;
const DEEPEST: usize = 8;

struct Picture {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
}

fn encoded(picture: &Picture, compression: png::Compression) -> Result<Vec<u8>, String> {
    let mut encoded = Vec::new();
    let mut encoder = png::Encoder::new(&mut encoded, picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(compression);
    let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
    writer.write_image_data(&picture.pixels).map_err(|error| error.to_string())?;
    writer.finish().map_err(|error| error.to_string())?;
    Ok(encoded)
}

/// Opaque pixels as a PNG.
pub fn png_of(pixels: Vec<u8>, width: u32, height: u32) -> Result<Vec<u8>, String> {
    encoded(&Picture { pixels, width, height }, png::Compression::Balanced)
}

fn white() -> Colors {
    Colors { paper: [255, 255, 255], ink: [24, 24, 26], link: [20, 86, 180], dim_pictures: false }
}

/// The first page of a part of a book, as large as fits.
fn part_drawn(book: &Book, kind: Kind, section: Section, most: (u32, u32)) -> Option<Picture> {
    let part = Book {
        title: String::new(), author: String::new(), language: book.language.clone(), kind, sections: vec![section],
        outline: Vec::new(), pictures: book.pictures.clone(), cover: None, right_to_left: false,
    };
    let typeset = Typeset::new(Arc::new(part), Settings::default());
    if typeset.page_count() == 0 {
        return None;
    }
    let (width, height) = typeset.page_size(0);
    let scale = (most.0 as f32 / width).min(most.1 as f32 / height);
    let (width, height) = ((width * scale).round().max(1.0) as u32, (height * scale).round().max(1.0) as u32);
    Some(Picture { pixels: typeset.render(0, width, height, &white()), width, height })
}

/// A picture of a book by itself, on white.
fn picture_drawn(book: &Book, picture: usize, most: (u32, u32)) -> Option<Picture> {
    let block = Block { kind: BlockKind::Picture(picture), ..Block::default() };
    part_drawn(book, Kind::Pictures, Section { name: String::new(), blocks: vec![block] }, most)
}

/// The file of a picture of a book by itself, no side longer than 2000 pixels, and its size.
pub fn picture(book: &Book, picture: usize) -> Result<(Vec<u8>, u32, u32), String> {
    let drawn = picture_drawn(book, picture, (2000, 2000)).ok_or("无法显示这张图片")?;
    Ok((encoded(&drawn, png::Compression::Fast)?, drawn.width, drawn.height))
}

/// The cover the book names, or else its first page.
fn book_cover(book: &Book) -> Option<Picture> {
    let picture = book.cover.and_then(|cover| picture_drawn(book, cover, (WIDTH, HEIGHT)));
    if picture.is_some() {
        return picture;
    }
    let first = book.sections.iter().find(|section| !section.blocks.is_empty())?;
    // A page of it is enough: a chapter may be a whole book.
    let blocks = first.blocks.iter().take(60).cloned().collect();
    part_drawn(book, book.kind, Section { name: first.name.clone(), blocks }, (WIDTH, HEIGHT))
}

/// What a file says of itself, and its cover.
fn read(path: &str) -> Result<(Value, Option<Picture>), String> {
    if !crate::is_pdf(path) && crate::books::reads(path) {
        let book = ultra_book::open(Path::new(path)).map_err(|error| format!("{error:?}"))?;
        let kind = if book.kind == Kind::Pictures { "comic" } else { "book" };
        return Ok((json!({"title": book.title.trim(), "author": book.author.trim(), "kind": kind}), book_cover(&book)));
    }
    let document = ultra_pdf::Document::open(path, "").map_err(|error| error.message)?;
    let picture = document.render_page(0, WIDTH as i32, HEIGHT as i32, 0, 1.0, 0).ok()
        .filter(|image| image.width > 0 && image.height > 0)
        .map(|image| Picture { pixels: image.pixels.as_slice().to_vec(), width: image.width, height: image.height });
    Ok((json!({"title": document.title(), "author": "", "kind": "pdf"}), picture))
}

/// Writes a book into `folder` under `name`, or the next free name after it. What `name` holds of
/// signs that mean something in a path is left out.
pub fn keep(folder: &Path, name: &str, extension: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    if extension != "pdf" && !crate::books::extensions().contains(&extension) {
        return Err("不支持的文件格式".to_owned());
    }
    let clean: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let clean: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").trim_start_matches('.').chars().take(80).collect();
    let clean = if clean.trim().is_empty() { "book" } else { clean.trim() };
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    for number in 1..1000 {
        let path = folder.join(if number == 1 { format!("{clean}.{extension}") } else { format!("{clean} ({number}).{extension}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                use std::io::Write;
                return file.write_all(bytes).map(|()| path.clone()).map_err(|error| {
                    // Half a book is none.
                    let _ = std::fs::remove_file(&path);
                    error.to_string()
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                if std::fs::read(&path).is_ok_and(|there| there == bytes) {
                    return Ok(path);
                }
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("文件夹里同名的文件太多".to_owned())
}

/// Deletes the file of a book. Only one that lies in `folder` itself is taken away.
pub fn remove(folder: &Path, path: &Path) -> Result<(), String> {
    let inside = |path: &Path| path.canonicalize().map_err(|_| "找不到文件".to_owned());
    let file = inside(path)?;
    if !file.is_file() || file.parent() != Some(inside(folder)?.as_path()) {
        return Err("文件名不正确".to_owned());
    }
    std::fs::remove_file(file).map_err(|error| error.to_string())
}

/// The number of the search that is wanted. An older one ends at the next page.
static SEARCH: AtomicU32 = AtomicU32::new(0);
/// A file takes no longer than this, so that one odd PDF does not hold up the others.
const LONGEST_SEARCH: Duration = Duration::from_secs(20);

/// Begins a search of many files, and ends the one before. Returns its number.
pub fn begin_search() -> u32 {
    SEARCH.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}

/// `[{"page", "place", "before", "text", "after"}]`: where `query` is in a file that need not be open.
/// `page` counts from 0 in a PDF and is -1 in a book, whose `place` names the text whatever the layout.
pub fn search(path: &str, query: &str, most: usize, number: u32) -> Result<Value, String> {
    let end = Instant::now() + LONGEST_SEARCH;
    let go_on = || SEARCH.load(Ordering::Relaxed) == number && Instant::now() < end;
    if !go_on() || query.trim().is_empty() {
        return Ok(json!([]));
    }
    let entry = |page: i32, place: String, before: &str, text: &str, after: &str| json!({"page": page, "place": place, "before": before, "text": text, "after": after});
    if !crate::is_pdf(path) && crate::books::reads(path) {
        let book = ultra_book::open(Path::new(path)).map_err(|error| format!("{error:?}"))?;
        let alike: fn(&str) -> String = if ultra_book::chinese::is_chinese(&book) { crate::books::alike } else { str::to_owned };
        return Ok(ultra_typeset::search_book_as(&book, query, most, go_on, alike).iter()
            .map(|found| entry(-1, crate::books::place_text(found.place), &found.before, &found.text, &found.after)).collect());
    }
    let document = ultra_pdf::Document::open(path, "").map_err(|error| error.message)?;
    let mut matches = Vec::new();
    let mut page = 0;
    while page < document.page_count() && matches.len() < most && go_on() {
        // A short while at a time: the page on the screen is drawn in between.
        let found = document.search_from(query.trim(), page, ultra_pdf::SEARCH_TIME);
        matches.extend(found.matches.iter().map(|(page, it)| entry(*page, String::new(), &it.before, &it.text, &it.after)));
        page = found.next.max(page + 1);
    }
    matches.truncate(most);
    Ok(Value::Array(matches))
}

/// `{"id", "title", "author", "kind", "cover": the file of the picture, or an empty text}`. It is made
/// once and kept in `directory` under the name the document has by its content.
pub fn cover(path: &str, directory: &Path) -> Result<(Value, Option<Vec<u8>>), String> {
    let id = crate::fingerprint(path);
    let (told, picture) = (directory.join(format!("{id}.json")), directory.join(format!("{id}.png")));
    if let Some(known) = std::fs::read(&told).ok().and_then(|text| serde_json::from_slice::<Value>(&text).ok()) {
        return Ok((known, std::fs::read(&picture).ok()));
    }
    let (mut about, drawn) = read(path)?;
    about["id"] = json!(id);
    let bytes = drawn.as_ref().map(|drawn| encoded(drawn, png::Compression::Balanced)).transpose()?;
    // Without a place to keep it, it is made again the next time.
    if std::fs::create_dir_all(directory).is_ok() {
        if let Some(bytes) = &bytes {
            let _ = std::fs::write(&picture, bytes);
        }
        let _ = std::fs::write(&told, about.to_string());
    }
    Ok((about, bytes))
}

/// The books and PDFs in a folder and in those inside it: `[{"path", "name", "changed"}]`.
/// Plain texts, pages and archives are left out: most of them are no books.
pub fn scan(folder: &str) -> Value {
    let mut found: Vec<(PathBuf, u64)> = Vec::new();
    let mut folders = vec![(PathBuf::from(folder), 0)];
    while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            // Links are not followed: they may lead around in a circle.
            let Ok(kind) = entry.file_type() else { continue };
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            if kind.is_dir() {
                if depth < DEEPEST {
                    folders.push((path, depth + 1));
                }
                continue;
            }
            let extension = path.extension().map(|text| text.to_string_lossy().to_lowercase()).unwrap_or_default();
            let wanted = extension == "pdf" || (crate::books::extensions().contains(&extension.as_str()) && !matches!(extension.as_str(), "txt" | "zip" | "html" | "htm" | "xhtml" | "md" | "markdown" | "docx" | "docm" | "odt"));
            if !kind.is_file() || !wanted || found.len() >= MOST_FILES {
                continue;
            }
            let changed = entry.metadata().and_then(|data| data.modified()).ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |time| time.as_millis() as u64);
            found.push((path, changed));
        }
    }
    found.sort();
    found.into_iter().filter_map(|(path, changed)| {
        let name = path.file_stem()?.to_string_lossy().into_owned();
        Some(json!({"path": path.to_str()?, "name": name, "changed": changed}))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(name: &str) -> String {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/data").join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn every_kind_of_file_has_a_cover_that_is_kept() {
        let directory = std::env::temp_dir().join(format!("ultrareader-covers-{}", std::process::id()));
        for name in ["book.pdf", "books/sample.epub", "books/sample.fb2", "books/sample.mobi", "books/sample.cbz", "books/sample-gbk.txt"] {
            let (about, picture) = cover(&data(name), &directory).unwrap();
            let picture = picture.unwrap_or_else(|| panic!("{name} has no cover"));
            assert!(picture.starts_with(b"\x89PNG"), "{name}");
            let decoder = png::Decoder::new(std::io::Cursor::new(&picture)).read_info().unwrap();
            let (width, height) = (decoder.info().width, decoder.info().height);
            assert!(width <= WIDTH && height <= HEIGHT && width.max(height) > 150, "{name}: {width}x{height}");
            assert_eq!(cover(&data(name), &directory).unwrap(), (about, Some(picture)), "{name}");
        }
        assert!(cover(&data("locked.pdf"), &directory).is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_folder_is_looked_through() {
        let found = scan(&data(""));
        let names: Vec<&str> = found.as_array().unwrap().iter().filter_map(|file| file["path"].as_str()?.rsplit('/').next()).collect();
        assert!(names.contains(&"book.pdf") && names.contains(&"sample.epub"));
        assert!(!names.contains(&"sample-gbk.txt") && !names.contains(&"hand.rgb"));
        assert_eq!(scan("/no/such/folder"), json!([]));
    }

    #[test]
    fn every_kind_of_file_is_searched_without_being_open() {
        let search = |name: &str, query: &str, number: u32| search(&data(name), query, 5, number).unwrap().as_array().unwrap().clone();
        let number = begin_search();
        let found = search("books/sample.epub", "WOVEN cotton", number);
        assert_eq!((found.len(), &found[0]["page"], &found[0]["text"]), (1, &json!(-1), &json!("woven cotton")));
        assert_eq!(found[0]["place"].as_str().unwrap().split(':').count(), 3);
        let found = search("book.pdf", "the", number);
        assert!(!found.is_empty() && found.len() <= 5 && found.iter().all(|it| it["page"].as_i64().unwrap() >= 0), "{found:?}");
        assert!(search("book.pdf", "  ", number).is_empty());
        // A later search ends this one.
        begin_search();
        assert!(search("book.pdf", "the", number).is_empty());
    }

    #[test]
    fn a_book_is_kept_under_a_free_name() {
        let folder = std::env::temp_dir().join(format!("ultrareader-kept-{}", std::process::id()));
        let name = |path: PathBuf| path.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name(keep(&folder, "../a/b: \"c\"?", "epub", b"1").unwrap()), "a b c.epub");
        assert_eq!(name(keep(&folder, "../a/b: \"c\"?", "epub", b"1").unwrap()), "a b c.epub");
        assert_eq!(name(keep(&folder, "a b c", "epub", b"2").unwrap()), "a b c (2).epub");
        assert_eq!(name(keep(&folder, "..", "pdf", b"3").unwrap()), "book.pdf");
        assert!(keep(&folder, "a", "sh", b"4").is_err() && keep(&folder, "a", "../x", b"4").is_err());
        assert_eq!(name(keep(&folder, "notes", "docx", b"5").unwrap()), "notes.docx");
        // Only what lies in the folder itself is deleted.
        let below = folder.join("below");
        std::fs::create_dir_all(&below).unwrap();
        let other = keep(&below, "a", "pdf", b"6").unwrap();
        assert!(remove(&folder, &other).is_err() && remove(&below, &folder.join("book.pdf")).is_err() && other.exists());
        assert!(remove(&folder, &below.join("../below/a.pdf")).is_err() && remove(&folder, &below).is_err());
        remove(&folder, &folder.join("notes.docx")).unwrap();
        assert!(!folder.join("notes.docx").exists() && remove(&folder, &folder.join("notes.docx")).is_err());
        std::fs::remove_dir_all(&below).unwrap();
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 3);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
