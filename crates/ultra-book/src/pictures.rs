//! The pictures of a book, each read from its file when it is asked for.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::model::Pictures;
use crate::source::{MAX_ENTRY, Source};
use crate::zip::Archive;

pub(crate) enum Item {
    /// An entry of the archive.
    Entry(usize),
    /// Bytes of the file as they are.
    Range { offset: u64, len: u64 },
    /// Bytes of the file that are base64 text.
    Base64 { offset: u64, len: u64 },
    Memory(Vec<u8>),
    /// A file beside the book.
    File(PathBuf),
}

#[derive(Default)]
pub(crate) struct Store {
    archive: Option<Arc<Archive>>,
    source: Option<Arc<Source>>,
    items: Vec<(String, Item)>,
    by_entry: HashMap<usize, usize>,
}

impl Store {
    pub fn of_archive(archive: Arc<Archive>) -> Self {
        Self { archive: Some(archive), ..Self::default() }
    }

    pub fn of_source(source: Arc<Source>) -> Self {
        Self { source: Some(source), ..Self::default() }
    }

    pub fn add(&mut self, name: impl Into<String>, item: Item) -> usize {
        self.items.push((name.into(), item));
        self.items.len() - 1
    }

    /// The picture that is this entry of the archive: the same one each time it is asked for.
    pub fn entry(&mut self, entry: usize) -> usize {
        if let Some(index) = self.by_entry.get(&entry) {
            return *index;
        }
        let name = self.archive.as_ref().and_then(|archive| archive.entries().get(entry)).map(|entry| entry.name.clone()).unwrap_or_default();
        let index = self.add(name, Item::Entry(entry));
        self.by_entry.insert(entry, index);
        index
    }

}

impl Pictures for Store {
    fn len(&self) -> usize {
        self.items.len()
    }

    fn bytes(&self, index: usize) -> Option<Vec<u8>> {
        let (_, item) = self.items.get(index)?;
        let read = |offset: u64, len: u64| {
            let source = self.source.as_ref()?;
            if len > MAX_ENTRY {
                return None;
            }
            source.read_at(offset, len as usize).ok()
        };
        match item {
            Item::Entry(entry) => self.archive.as_ref()?.read(*entry, false).ok(),
            Item::Range { offset, len } => read(*offset, *len),
            Item::Base64 { offset, len } => read(*offset, *len).map(|text| base64(&text)),
            Item::Memory(data) => Some(data.clone()),
            Item::File(path) => Source::open(path).ok()?.read_all().ok(),
        }
    }

    fn name(&self, index: usize) -> String {
        self.items.get(index).map(|(name, _)| name.clone()).unwrap_or_default()
    }
}

/// What base64 text stands for. White space and anything else that is not of the alphabet is
/// passed over; the text ends at its padding.
pub(crate) fn base64(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let mut bits = 0u32;
    let mut count = 0;
    for byte in text {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        bits = bits << 6 | value as u32;
        count += 1;
        if count == 4 {
            out.extend_from_slice(&[(bits >> 16) as u8, (bits >> 8) as u8, bits as u8]);
            bits = 0;
            count = 0;
        }
    }
    match count {
        2 => out.push((bits >> 4) as u8),
        3 => out.extend_from_slice(&[(bits >> 10) as u8, (bits >> 2) as u8]),
        _ => {}
    }
    out
}

/// What kind of picture these bytes start, by its first bytes.
pub(crate) fn picture_kind(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\xFF\xD8\xFF") {
        Some("jpg")
    } else if head.starts_with(b"\x89PNG\r\n\x1A\n") {
        Some("png")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("gif")
    } else if head.len() >= 12 && head.starts_with(b"RIFF") && head[8..12] == *b"WEBP" {
        Some("webp")
    } else if head.starts_with(b"BM") && head.len() >= 14 {
        Some("bmp")
    } else {
        None
    }
}
