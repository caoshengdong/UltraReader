//! Dictionaries in the format of StarDict: an `.ifo` file that describes one, its words in an
//! `.idx`, other spellings in a `.syn`, and the articles in a `.dict`, which may be packed so
//! that a part of it can be read alone (`.dict.dz`).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZFlush};

use crate::markup;

/// No index and no article is larger.
const LARGEST_INDEX: usize = 256 << 20;
const LARGEST_ARTICLE: usize = 4 << 20;
/// How many articles one look-up gives.
const MOST: usize = 8;
/// The longest word that a text without spaces is searched for.
const LONGEST_WORD: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Article {
    /// As the dictionary writes it.
    pub word: String,
    pub text: String,
}

struct Word {
    /// Where the word starts among all of them, and how long it is.
    start: u32,
    length: u32,
    offset: u64,
    size: u32,
}

/// The articles: plain, or in parts that are packed each for itself.
enum Articles {
    Plain(File),
    Packed { file: File, part: usize, starts: Vec<u64>, last: Option<(usize, Vec<u8>)> },
    Memory(Vec<u8>),
}

pub struct Dictionary {
    name: String,
    /// The kinds of all articles, or an empty text where each names its own.
    kinds: String,
    names: String,
    words: Vec<Word>,
    /// The words by their folded spelling, and the other spellings with them.
    order: Vec<(Box<str>, u32)>,
    articles: Mutex<Articles>,
}

fn folded(word: &str) -> String {
    word.trim().chars().flat_map(char::to_lowercase).map(|c| if c == '\u{2019}' { '\'' } else { c }).collect()
}

fn u16le(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?)))
}

fn u32be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The header of a gzip file: its length, and the parts that a packed dictionary names in it.
fn gzip_header(bytes: &[u8]) -> Option<(usize, Option<(usize, Vec<u64>)>)> {
    if bytes.get(..3)? != [0x1F, 0x8B, 8] {
        return None;
    }
    let flags = *bytes.get(3)?;
    let mut at = 10;
    let mut parts = None;
    if flags & 4 != 0 {
        let end = at + 2 + u16le(bytes, at)? as usize;
        let mut field = at + 2;
        while field + 4 <= end {
            let length = u16le(bytes, field + 2)? as usize;
            if bytes.get(field..field + 2)? == b"RA" {
                let (size, count) = (u16le(bytes, field + 6)?, u16le(bytes, field + 8)? as usize);
                let sizes = (0..count).map(|part| u16le(bytes, field + 10 + part * 2)).collect::<Option<Vec<_>>>()?;
                parts = (size > 0).then_some((size as usize, sizes));
            }
            field += 4 + length;
        }
        at = end;
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            at += bytes.get(at..)?.iter().position(|byte| *byte == 0)? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    (at <= bytes.len()).then_some((at, parts))
}

/// Unpacks as much as `most` bytes. The end of the data may be missing, as it is of a part.
fn unpacked(packed: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut state = InflateState::new_boxed(DataFormat::Raw);
    let mut out = Vec::new();
    let mut from = 0;
    loop {
        let filled = out.len();
        if filled >= most {
            return Some(out);
        }
        out.resize((filled + (packed.len() * 3).clamp(1 << 16, 1 << 22)).min(most), 0);
        let step = inflate(&mut state, &packed[from..], &mut out[filled..], MZFlush::None);
        from += step.bytes_consumed;
        out.truncate(filled + step.bytes_written);
        match step.status {
            Ok(miniz_oxide::MZStatus::StreamEnd) => return Some(out),
            Ok(_) if step.bytes_written > 0 || step.bytes_consumed > 0 => {}
            Ok(_) | Err(miniz_oxide::MZError::Buf) => return Some(out),
            Err(_) => return None,
        }
    }
}

/// A file of a dictionary, as it is or packed whole.
fn whole(path: &Path) -> Option<Vec<u8>> {
    let read = |path: PathBuf| -> Option<Vec<u8>> {
        let file = File::open(path).ok()?;
        let mut bytes = Vec::new();
        file.take(LARGEST_INDEX as u64).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    };
    if let Some(bytes) = read(path.to_owned()) {
        return Some(bytes);
    }
    let mut packed = path.as_os_str().to_owned();
    packed.push(".gz");
    let bytes = read(packed.into())?;
    unpacked(&bytes[gzip_header(&bytes)?.0..], LARGEST_INDEX)
}

impl Articles {
    fn open(ifo: &Path) -> Option<Self> {
        if let Ok(file) = File::open(ifo.with_extension("dict")) {
            return Some(Articles::Plain(file));
        }
        let mut file = File::open(ifo.with_extension("dict.dz")).ok()?;
        // The table of a dictionary's parts is no longer than this.
        let mut head = Vec::new();
        file.by_ref().take(200_000).read_to_end(&mut head).ok()?;
        let (start, parts) = gzip_header(&head)?;
        let Some((part, sizes)) = parts else {
            file.seek(SeekFrom::Start(start as u64)).ok()?;
            let mut packed = Vec::new();
            file.take(LARGEST_INDEX as u64).read_to_end(&mut packed).ok()?;
            return Some(Articles::Memory(unpacked(&packed, LARGEST_INDEX * 2)?));
        };
        let mut starts = vec![start as u64];
        for size in sizes {
            starts.push(starts[starts.len() - 1] + size);
        }
        Some(Articles::Packed { file, part, starts, last: None })
    }

    fn read(&mut self, offset: u64, size: usize) -> Option<Vec<u8>> {
        if size > LARGEST_ARTICLE {
            return None;
        }
        match self {
            Articles::Memory(bytes) => bytes.get(offset as usize..(offset as usize).checked_add(size)?).map(<[u8]>::to_vec),
            Articles::Plain(file) => {
                let mut bytes = vec![0; size];
                file.seek(SeekFrom::Start(offset)).ok()?;
                file.read_exact(&mut bytes).ok()?;
                Some(bytes)
            }
            Articles::Packed { file, part, starts, last } => {
                let mut bytes = Vec::with_capacity(size);
                let mut at = offset;
                while bytes.len() < size {
                    let index = (at / *part as u64) as usize;
                    if last.as_ref().is_none_or(|(known, _)| *known != index) {
                        let (from, to) = (*starts.get(index)?, *starts.get(index + 1)?);
                        let mut packed = vec![0; (to - from) as usize];
                        file.seek(SeekFrom::Start(from)).ok()?;
                        file.read_exact(&mut packed).ok()?;
                        *last = Some((index, unpacked(&packed, *part)?));
                    }
                    let (_, open) = last.as_ref()?;
                    let inside = (at % *part as u64) as usize;
                    let more = open.get(inside..(inside + size - bytes.len()).min(open.len())).filter(|more| !more.is_empty())?;
                    bytes.extend_from_slice(more);
                    at += more.len() as u64;
                }
                Some(bytes)
            }
        }
    }
}

/// Markup as text: its blocks on lines of their own.
fn plain(markup: &str) -> String {
    let mut out = String::new();
    let mut rest = markup;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(text) = rest.strip_prefix("<![CDATA[") {
            let end = text.find("]]>").unwrap_or(text.len());
            out.push_str(&text[..end]);
            rest = text.get(end + 3..).unwrap_or("");
            continue;
        }
        let Some(end) = rest.find('>') else {
            // No tag: a sign in the text.
            break;
        };
        let tag = rest[1..end].trim_start_matches('/');
        let name = tag.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("").to_ascii_lowercase();
        if !rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) {
            out.push('<');
            rest = &rest[1..];
            continue;
        }
        if matches!(name.as_str(), "style" | "script") && !rest.starts_with("</") {
            let close = format!("</{name}");
            let after = rest.as_bytes().windows(close.len()).position(|part| part.eq_ignore_ascii_case(close.as_bytes())).unwrap_or(rest.len());
            rest = &rest[after..];
            if rest.is_empty() {
                break;
            }
            let end = rest.find('>').map_or(rest.len(), |end| end + 1);
            rest = &rest[end..];
            continue;
        }
        if matches!(name.as_str(), "br" | "p" | "div" | "li" | "tr" | "dt" | "dd" | "h1" | "h2" | "h3" | "h4" | "blockquote" | "ol" | "ul" | "ar" | "def" | "k") {
            out.push('\n');
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    markup::unescape(&out).into_owned()
}

/// Lines without white space around them, and no more than one empty line between them.
fn tidy(text: &str) -> String {
    let mut out = String::new();
    let mut empty = 0;
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            empty += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if empty > 1 { "\n\n" } else { "\n" });
        }
        empty = 0;
        out.push_str(line);
    }
    out
}

/// The text of an article, whose parts are each of a kind.
fn article_text(data: &[u8], kinds: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    let mut known = kinds.bytes().peekable();
    while at < data.len() {
        let (kind, is_last) = if kinds.is_empty() {
            at += 1;
            (data[at - 1], false)
        } else {
            let Some(kind) = known.next() else { break };
            (kind, known.peek().is_none())
        };
        let part = if is_last {
            &data[at..]
        } else if kind.is_ascii_uppercase() {
            let Some(size) = u32be(data, at) else { break };
            at += 4;
            &data[at..(at + size as usize).min(data.len())]
        } else {
            let length = data[at..].iter().position(|byte| *byte == 0).unwrap_or(data.len() - at);
            &data[at..at + length]
        };
        at += part.len() + usize::from(!is_last && !kind.is_ascii_uppercase());
        let text = String::from_utf8_lossy(part);
        let text = match kind {
            b'm' | b'l' | b'w' | b'n' => text.into_owned(),
            b't' | b'y' => format!("[{}]", text.trim()),
            b'g' | b'x' | b'h' | b'k' => plain(&text),
            // Sounds and pictures.
            _ => continue,
        };
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&text);
    }
    tidy(&out)
}

/// The words an English form may come from, the likeliest first.
fn stems(word: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut add = |stem: &str, end: &str| {
        if stem.len() >= 2 {
            found.push(format!("{stem}{end}"));
        }
    };
    if !word.is_ascii() {
        return found;
    }
    for ending in ["'s", "s'", "'"] {
        if let Some(stem) = word.strip_suffix(ending) {
            add(stem, "");
        }
    }
    for (ending, instead) in [("ies", "y"), ("ied", "y"), ("ier", "y"), ("iest", "y"), ("ily", "y"), ("ves", "f"), ("ves", "fe")] {
        if let Some(stem) = word.strip_suffix(ending) {
            add(stem, instead);
        }
    }
    for ending in ["s", "es", "ed", "ing", "er", "est", "ly"] {
        let Some(stem) = word.strip_suffix(ending) else { continue };
        add(stem, "");
        if matches!(ending, "ed" | "ing" | "er" | "est") {
            add(stem, "e");
            let mut letters = stem.bytes().rev();
            // "stopped" comes from "stop".
            if letters.next().zip(letters.next()).is_some_and(|(a, b)| a == b) {
                add(&stem[..stem.len() - 1], "");
            }
        }
    }
    found
}

fn is_dense(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

impl Dictionary {
    /// Opens a dictionary by its `.ifo` file. None when a part of it is missing or broken.
    pub fn open(ifo: &Path) -> Option<Self> {
        let about = std::fs::read(ifo).ok()?;
        let about = String::from_utf8_lossy(&about);
        if !about.trim_start_matches('\u{FEFF}').starts_with("StarDict's dict ifo file") {
            return None;
        }
        let value = |key: &str| about.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('=')).map(str::trim).unwrap_or("");
        let wide = value("idxoffsetbits") == "64";
        let index = whole(&ifo.with_extension("idx"))?;
        let mut names = String::new();
        let mut words = Vec::new();
        let mut at = 0;
        while at < index.len() {
            let end = at + index[at..].iter().position(|byte| *byte == 0)?;
            let word = String::from_utf8_lossy(&index[at..end]);
            let (offset, size) = if wide {
                (u64::from(u32be(&index, end + 1)?) << 32 | u64::from(u32be(&index, end + 5)?), u32be(&index, end + 9)?)
            } else {
                (u64::from(u32be(&index, end + 1)?), u32be(&index, end + 5)?)
            };
            words.push(Word { start: names.len() as u32, length: word.len() as u32, offset, size });
            names.push_str(&word);
            at = end + if wide { 13 } else { 9 };
        }
        let mut order: Vec<(Box<str>, u32)> = words.iter().enumerate()
            .map(|(number, word)| (folded(&names[word.start as usize..(word.start + word.length) as usize]).into(), number as u32)).collect();
        if let Some(others) = whole(&ifo.with_extension("syn")) {
            let mut at = 0;
            while let Some(length) = others[at..].iter().position(|byte| *byte == 0) {
                let Some(number) = u32be(&others, at + length + 1).filter(|number| (*number as usize) < words.len()) else { break };
                order.push((folded(&String::from_utf8_lossy(&others[at..at + length])).into(), number));
                at += length + 5;
            }
        }
        // The files are not always sorted as they should be.
        order.sort();
        order.dedup();
        let name = value("bookname");
        let name = if name.is_empty() { ifo.file_stem()?.to_string_lossy().into_owned() } else { name.to_owned() };
        Some(Self { name, kinds: value("sametypesequence").to_owned(), names, words, order, articles: Mutex::new(Articles::open(ifo)?) })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn word_count(&self) -> usize {
        self.words.len()
    }

    /// The words that are spelled so, whatever their case.
    fn exact(&self, word: &str) -> &[(Box<str>, u32)] {
        let from = self.order.partition_point(|(known, _)| **known < *word);
        let count = self.order[from..].partition_point(|(known, _)| **known == *word);
        &self.order[from..from + count]
    }

    fn articles(&self, found: &[(Box<str>, u32)], out: &mut Vec<Article>) {
        for (_, number) in found {
            let Some(word) = self.words.get(*number as usize).filter(|_| out.len() < MOST) else { continue };
            let data = self.articles.lock().ok().and_then(|mut articles| articles.read(word.offset, word.size as usize));
            let text = data.map(|data| article_text(&data, &self.kinds)).unwrap_or_default();
            let article = Article { word: self.names[word.start as usize..(word.start + word.length) as usize].to_owned(), text };
            if !article.text.is_empty() && !out.contains(&article) {
                out.push(article);
            }
        }
    }

    /// The articles on a word or a phrase. A form of a word leads to the word, and a text
    /// without spaces between its words to the words in it.
    pub fn look_up(&self, text: &str) -> Vec<Article> {
        let text = folded(text.trim_matches(|c: char| !c.is_alphanumeric()));
        let mut found = Vec::new();
        if text.is_empty() {
            return found;
        }
        self.articles(self.exact(&text), &mut found);
        if !found.is_empty() {
            return found;
        }
        for stem in stems(&text) {
            self.articles(self.exact(&stem), &mut found);
            if !found.is_empty() {
                return found;
            }
        }
        let letters: Vec<char> = text.chars().take(40).collect();
        if !letters.iter().any(|c| is_dense(*c)) {
            return found;
        }
        let mut at = 0;
        while at < letters.len() && found.len() < MOST {
            let word = (1..=LONGEST_WORD.min(letters.len() - at)).rev()
                .map(|length| (length, self.exact(&letters[at..at + length].iter().collect::<String>())))
                .find(|(_, words)| !words.is_empty());
            at += word.map_or(1, |(length, words)| {
                self.articles(words, &mut found);
                length
            });
        }
        found
    }
}

/// The dictionaries in a folder and in those inside it: their `.ifo` files.
pub fn dictionaries_in(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![(folder.to_owned(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten().take(5000) {
            let (path, Ok(kind)) = (entry.path(), entry.file_type()) else { continue };
            if kind.is_dir() && depth < 4 {
                folders.push((path, depth + 1));
            } else if path.extension().is_some_and(|text| text == "ifo") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a dictionary of these words into a folder of its own.
    fn written(name: &str, words: &[(&str, &[u8])], kinds: &str, others: &[(&str, u32)], packed: bool) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ultra-book-dictionary-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let ifo = folder.join("test.ifo");
        let kind = if kinds.is_empty() { String::new() } else { format!("sametypesequence={kinds}\n") };
        std::fs::write(&ifo, format!("StarDict's dict ifo file\nversion=2.4.2\nbookname=Test\nwordcount={}\n{kind}", words.len())).unwrap();
        let (mut index, mut data) = (Vec::new(), Vec::new());
        for (word, article) in words {
            index.extend_from_slice(word.as_bytes());
            index.push(0);
            index.extend_from_slice(&(data.len() as u32).to_be_bytes());
            index.extend_from_slice(&(article.len() as u32).to_be_bytes());
            data.extend_from_slice(article);
        }
        let mut other = Vec::new();
        for (word, number) in others {
            other.extend_from_slice(word.as_bytes());
            other.push(0);
            other.extend_from_slice(&number.to_be_bytes());
        }
        std::fs::write(folder.join("test.syn"), other).unwrap();
        if !packed {
            std::fs::write(folder.join("test.idx"), index).unwrap();
            std::fs::write(folder.join("test.dict"), data).unwrap();
            return ifo;
        }
        let gzip = |extra: &[u8], body: &[u8]| [&[0x1F, 0x8B, 8, if extra.is_empty() { 0 } else { 4 }, 0, 0, 0, 0, 0, 3], extra, body].concat();
        std::fs::write(folder.join("test.idx.gz"), gzip(&[], &miniz_oxide::deflate::compress_to_vec(&index, 6))).unwrap();
        // Parts of 7 bytes, so that every article lies in several.
        let parts: Vec<Vec<u8>> = data.chunks(7).map(|part| miniz_oxide::deflate::compress_to_vec(part, 6)).collect();
        let mut table = Vec::new();
        for value in [1, 7, parts.len() as u16].into_iter().chain(parts.iter().map(|part| part.len() as u16)) {
            table.extend_from_slice(&value.to_le_bytes());
        }
        let mut extra = ((table.len() + 4) as u16).to_le_bytes().to_vec();
        extra.extend_from_slice(b"RA");
        extra.extend_from_slice(&(table.len() as u16).to_le_bytes());
        extra.extend_from_slice(&table);
        std::fs::write(folder.join("test.dict.dz"), gzip(&extra, &parts.concat())).unwrap();
        ifo
    }

    fn texts(dictionary: &Dictionary, text: &str) -> Vec<String> {
        dictionary.look_up(text).into_iter().map(|article| format!("{}: {}", article.word, article.text)).collect()
    }

    const WORDS: &[(&str, &[u8])] = &[
        ("stop", b"to end"), ("Paris", b"a city"), ("city", b"a large town"), ("make", b"to build"), ("守", "to guard".as_bytes()), ("灯人", "lamp man".as_bytes()),
    ];

    #[test]
    fn words_and_their_forms_are_found() {
        for packed in [false, true] {
            let ifo = written(if packed { "packed" } else { "plain" }, WORDS, "m", &[("halt", 0)], packed);
            let dictionary = Dictionary::open(&ifo).unwrap();
            assert_eq!((dictionary.name(), dictionary.word_count()), ("Test", 6));
            for form in ["stop", "Stopped", "stopping,", "“STOPS”", "halt"] {
                assert_eq!(texts(&dictionary, form), ["stop: to end"], "{form}");
            }
            assert_eq!(texts(&dictionary, "PARIS"), ["Paris: a city"]);
            assert_eq!(texts(&dictionary, "cities"), ["city: a large town"]);
            assert_eq!(texts(&dictionary, "making"), ["make: to build"]);
            assert_eq!(texts(&dictionary, "守灯人"), ["守: to guard", "灯人: lamp man"]);
            assert!(texts(&dictionary, "zebra").is_empty() && texts(&dictionary, " … ").is_empty());
            assert_eq!(dictionaries_in(ifo.parent().unwrap()), [ifo.clone()]);
            std::fs::remove_dir_all(ifo.parent().unwrap()).unwrap();
        }
    }

    #[test]
    fn articles_of_every_kind_become_text() {
        assert_eq!(article_text(b"h\0", "m"), "h\0");
        assert_eq!(article_text("ˈstɒp\0<b>to</b> end<br>&amp; more<style>x{}</style>".as_bytes(), "th"), "[ˈstɒp]\nto end\n& more");
        assert_eq!(article_text(b"mfirst\0W\0\0\0\x02xxgsecond <i>one</i>\0", ""), "first\nsecond one");
        // Many of them, as quickly as few.
        assert_eq!(plain(&"<style></STYLE>".repeat(200_000)), "");
        assert_eq!(plain("a < b <k>word</k><![CDATA[x <y>]]>"), "a < b \nword\nx <y>");
    }

    #[test]
    fn a_broken_dictionary_is_none() {
        let ifo = written("broken", WORDS, "m", &[], false);
        std::fs::write(ifo.with_extension("idx"), b"stop\0\0\0").unwrap();
        assert!(Dictionary::open(&ifo).is_none());
        std::fs::write(ifo.with_extension("idx"), b"stop\0\0\0\xFF\xFF\0\0\0\x09").unwrap();
        assert!(Dictionary::open(&ifo).unwrap().look_up("stop").is_empty());
        std::fs::write(&ifo, "something else").unwrap();
        assert!(Dictionary::open(&ifo).is_none());
        std::fs::remove_dir_all(ifo.parent().unwrap()).unwrap();
    }
}
