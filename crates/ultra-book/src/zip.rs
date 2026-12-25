//! A ZIP archive, read entry by entry: the central directory, stored and deflated entries,
//! and the zip64 fields. Written from the format's published description (APPNOTE).

use std::collections::HashMap;
use std::sync::Arc;

use crate::Error;
use crate::source::{MAX_ENTRY, Source, u16le, u32le, u64le};

pub(crate) struct Entry {
    /// With `/` between folders, as text.
    pub name: String,
    pub method: u16,
    pub encrypted: bool,
    pub crc: u32,
    pub packed: u64,
    pub size: u64,
    header: u64,
}

pub(crate) struct Archive {
    source: Arc<Source>,
    entries: Vec<Entry>,
    by_name: HashMap<String, usize>,
    by_lower: HashMap<String, usize>,
}

const MAX_ENTRIES: u64 = 1 << 20;

fn damaged(what: &str) -> Error {
    Error::Damaged(format!("the ZIP archive is broken: {what}"))
}

impl Archive {
    pub fn open(source: Arc<Source>) -> Result<Self, Error> {
        let len = source.len();
        if len < 22 {
            return Err(damaged("it is too short"));
        }
        let tail = source.tail(22 + 65535 + 20);
        let tail_start = len - tail.len() as u64;
        // The end record is the last one that fits with its comment.
        let mut found = None;
        let mut at = tail.len() - 22;
        loop {
            if tail[at..at + 4] == *b"PK\x05\x06" && at + 22 + u16le(&tail, at + 20) as usize <= tail.len() {
                found = Some(at);
                break;
            }
            if at == 0 {
                break;
            }
            at -= 1;
        }
        let Some(end) = found else {
            return Err(damaged("its directory is missing (the file may be cut short)"));
        };
        let mut count = u16le(&tail, end + 10) as u64;
        let mut size = u32le(&tail, end + 12) as u64;
        let mut offset = u32le(&tail, end + 16) as u64;
        let mut directory_end = tail_start + end as u64;
        if (count == 0xFFFF || size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF) && end >= 20 && tail[end - 20..end - 16] == *b"PK\x06\x07" {
            let record_at = u64le(&tail, end - 12);
            let record = source.read_at(record_at, 56)?;
            if record[..4] != *b"PK\x06\x06" {
                return Err(damaged("its zip64 record is missing"));
            }
            count = u64le(&record, 32);
            size = u64le(&record, 40);
            offset = u64le(&record, 48);
            directory_end = record_at;
        }
        if count > MAX_ENTRIES || size > len || offset > len {
            return Err(damaged("its directory does not fit the file"));
        }
        // Bytes put before the archive move everything by the same amount.
        let mut shift = 0u64;
        if count > 0 && directory_end >= size && directory_end - size > offset {
            let probe = source.read_at(offset, 4.min((len - offset) as usize)).unwrap_or_default();
            if probe != b"PK\x01\x02" {
                shift = directory_end - size - offset;
            }
        }
        let directory = source.read_at(offset + shift, size as usize).map_err(|_| damaged("its directory is cut short"))?;
        let mut entries = Vec::new();
        let mut at = 0usize;
        for _ in 0..count {
            if at + 46 > directory.len() || directory[at..at + 4] != *b"PK\x01\x02" {
                return Err(damaged("its directory is cut short"));
            }
            let flags = u16le(&directory, at + 8);
            let method = u16le(&directory, at + 10);
            let crc = u32le(&directory, at + 16);
            let mut packed = u32le(&directory, at + 20) as u64;
            let mut size = u32le(&directory, at + 24) as u64;
            let name_len = u16le(&directory, at + 28) as usize;
            let extra_len = u16le(&directory, at + 30) as usize;
            let comment_len = u16le(&directory, at + 32) as usize;
            let mut header = u32le(&directory, at + 42) as u64;
            let name_at = at + 46;
            let next = name_at + name_len + extra_len + comment_len;
            if next > directory.len() {
                return Err(damaged("its directory is cut short"));
            }
            let raw_name = &directory[name_at..name_at + name_len];
            let extra = &directory[name_at + name_len..name_at + name_len + extra_len];
            let mut field = 0usize;
            while field + 4 <= extra.len() {
                let id = u16le(extra, field);
                let field_len = u16le(extra, field + 2) as usize;
                let body = field + 4;
                if body + field_len > extra.len() {
                    break;
                }
                if id == 1 {
                    let mut value = body;
                    for slot in [&mut size, &mut packed, &mut header] {
                        if *slot == 0xFFFF_FFFF && value + 8 <= body + field_len {
                            *slot = u64le(extra, value);
                            value += 8;
                        }
                    }
                }
                field = body + field_len;
            }
            at = next;
            let name = entry_name(raw_name, flags & 0x800 != 0);
            if name.is_empty() || name.ends_with('/') {
                continue;
            }
            entries.push(Entry { name, method, encrypted: flags & 1 != 0, crc, packed, size, header: header.saturating_add(shift) });
        }
        let mut by_name = HashMap::new();
        let mut by_lower = HashMap::new();
        for (index, entry) in entries.iter().enumerate() {
            by_name.entry(entry.name.clone()).or_insert(index);
            by_lower.entry(entry.name.to_lowercase()).or_insert(index);
        }
        Ok(Self { source, entries, by_name, by_lower })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The entry of this name, or of this name in another case.
    pub fn find(&self, name: &str) -> Option<usize> {
        let name = name.trim_start_matches('/');
        self.by_name.get(name).or_else(|| self.by_lower.get(&name.to_lowercase())).copied()
    }

    /// The contents of an entry. `verify` also compares its checksum.
    pub fn read(&self, index: usize, verify: bool) -> Result<Vec<u8>, Error> {
        let entry = self.entries.get(index).ok_or_else(|| damaged("an entry is missing"))?;
        if entry.encrypted {
            return Err(Error::Protected);
        }
        if entry.size > MAX_ENTRY || entry.packed > self.source.len() {
            return Err(damaged(&format!("{} is larger than a book's file may be", entry.name)));
        }
        let local = self.source.read_at(entry.header, 30).map_err(|_| damaged(&format!("{} lies outside the file", entry.name)))?;
        if local[..4] != *b"PK\x03\x04" {
            return Err(damaged(&format!("{} has no header", entry.name)));
        }
        let data_at = entry.header.saturating_add(30 + u16le(&local, 26) as u64 + u16le(&local, 28) as u64);
        let packed = self.source.read_at(data_at, entry.packed as usize).map_err(|_| damaged(&format!("{} is cut short", entry.name)))?;
        let data = match entry.method {
            0 => packed,
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, entry.size as usize)
                .map_err(|_| damaged(&format!("{} cannot be decompressed", entry.name)))?,
            other => {
                return Err(Error::Unsupported(format!("{} is packed with ZIP method {other}, which is not supported", entry.name)));
            }
        };
        if verify && (data.len() as u64 != entry.size || crc32(&data) != entry.crc) {
            return Err(damaged(&format!("{} fails its checksum", entry.name)));
        }
        Ok(data)
    }

    pub fn read_named(&self, name: &str) -> Result<Vec<u8>, Error> {
        match self.find(name) {
            Some(index) => self.read(index, true),
            None => Err(Error::Damaged(format!("the book lacks its file {name}"))),
        }
    }
}

/// Names are UTF-8 where the archive says so or where they read as UTF-8; else they are taken as
/// GBK (what Chinese Windows writes), else byte for byte.
fn entry_name(raw: &[u8], utf8: bool) -> String {
    let text = match std::str::from_utf8(raw) {
        Ok(text) => text.to_string(),
        Err(_) if utf8 => String::from_utf8_lossy(raw).into_owned(),
        Err(_) => {
            let (text, _, bad) = encoding_rs::GB18030.decode(raw);
            if bad { raw.iter().map(|byte| *byte as char).collect() } else { text.into_owned() }
        }
    };
    text.replace('\\', "/")
}

pub(crate) fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            let mut value = index as u32;
            for _ in 0..8 {
                value = if value & 1 != 0 { 0xEDB8_8320 ^ (value >> 1) } else { value >> 1 };
            }
            *slot = value;
        }
        table
    });
    let mut crc = !0u32;
    for byte in data {
        crc = table[((crc ^ *byte as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// The folder of a path in an archive, with its closing `/`, or empty.
pub(crate) fn folder_of(path: &str) -> &str {
    path.rfind('/').map_or("", |slash| &path[..=slash])
}

/// `relative` as seen from `folder`, with `.` and `..` resolved and `%xx` decoded.
pub(crate) fn join_path(folder: &str, relative: &str) -> String {
    let decoded = percent_decode(relative);
    let full = if decoded.starts_with('/') { decoded } else { format!("{folder}{decoded}") };
    let mut parts: Vec<&str> = Vec::new();
    for part in full.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

pub(crate) fn percent_decode(text: &str) -> String {
    if !text.contains('%') {
        return text.to_string();
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16);
        if bytes[at] == b'%' && at + 2 < bytes.len() && let (Some(high), Some(low)) = (hex(bytes[at + 1]), hex(bytes[at + 2])) {
            out.push((high * 16 + low) as u8);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
