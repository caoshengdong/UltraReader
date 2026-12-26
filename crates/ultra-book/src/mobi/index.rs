//! The indexes of a Mobipocket book (INDX records): each entry a label and numbered values,
//! laid out as the index's table of tags (TAGX) tells. The table of contents, and in KF8 the
//! tables of skeletons and fragments, are such indexes.

use crate::Error;
use crate::source::{u16be, u32be};

use super::Palm;

pub(crate) struct Entry {
    pub label: Vec<u8>,
    tags: Vec<(u8, Vec<u32>)>,
}

impl Entry {
    pub fn tag(&self, tag: u8) -> Option<&[u32]> {
        self.tags.iter().find(|(key, _)| *key == tag).map(|(_, values)| values.as_slice())
    }

    pub fn first(&self, tag: u8) -> Option<u32> {
        self.tag(tag).and_then(|values| values.first()).copied()
    }
}

pub(crate) struct Index {
    pub entries: Vec<Entry>,
    /// The records of the strings the entries name by their offset.
    strings: Vec<Vec<u8>>,
}

fn damaged(what: &str) -> Error {
    Error::Damaged(format!("an index of the book is broken: {what}"))
}

/// A number written forwards: seven bits a byte, the last byte marked by its high bit.
fn varint(data: &[u8], at: usize) -> Option<(u32, usize)> {
    let mut value = 0u32;
    for (used, byte) in data.get(at..)?.iter().take(5).enumerate() {
        value = value << 7 | (byte & 0x7F) as u32;
        if byte & 0x80 != 0 {
            return Some((value, used + 1));
        }
    }
    None
}

const MAX_ENTRIES: usize = 1 << 20;

impl Index {
    /// The index whose first record is `record`.
    pub fn read(palm: &Palm, record: usize) -> Result<Self, Error> {
        let header = palm.record(record)?;
        if header.len() < 56 || header[..4] != *b"INDX" {
            return Err(damaged("its header is missing"));
        }
        let header_len = u32be(&header, 4) as usize;
        let records = u32be(&header, 24) as usize;
        let string_records = u32be(&header, 52) as usize;
        if records > 20_000 || string_records > 20_000 {
            return Err(damaged("its header is wrong"));
        }
        if header_len + 12 > header.len() || header[header_len..header_len + 4] != *b"TAGX" {
            return Err(damaged("its table of tags is missing"));
        }
        let table_len = u32be(&header, header_len + 4) as usize;
        let control_bytes = u32be(&header, header_len + 8) as usize;
        if table_len < 12 || header_len + table_len > header.len() || control_bytes > 64 {
            return Err(damaged("its table of tags is wrong"));
        }
        let table: Vec<[u8; 4]> = header[header_len + 12..header_len + table_len].as_chunks::<4>().0.to_vec();

        let mut entries = Vec::new();
        for number in 0..records {
            let data = palm.record(record + 1 + number)?;
            if data.len() < 28 || data[..4] != *b"INDX" {
                return Err(damaged("one of its records is missing"));
            }
            let offsets_at = u32be(&data, 20) as usize;
            let count = u32be(&data, 24) as usize;
            if offsets_at + 4 + count * 2 > data.len() || data[offsets_at..offsets_at + 4] != *b"IDXT" || entries.len() + count > MAX_ENTRIES {
                return Err(damaged("one of its records is wrong"));
            }
            for index in 0..count {
                let start = u16be(&data, offsets_at + 4 + index * 2) as usize;
                let end = if index + 1 < count { u16be(&data, offsets_at + 6 + index * 2) as usize } else { offsets_at };
                if start >= end || end > data.len() {
                    return Err(damaged("one of its entries lies outside its record"));
                }
                entries.push(entry(&data[start..end], &table, control_bytes).ok_or_else(|| damaged("one of its entries is cut short"))?);
            }
        }
        let mut strings = Vec::new();
        for number in 0..string_records {
            // The strings are not needed to find one's way: a book without them still opens.
            strings.push(palm.record(record + 1 + records + number).unwrap_or_default());
        }
        Ok(Self { entries, strings })
    }

    /// The string at `offset` among the index's strings.
    pub fn string(&self, offset: u32) -> Option<&[u8]> {
        let record = self.strings.get((offset >> 16) as usize)?;
        let at = (offset & 0xFFFF) as usize;
        let (len, used) = varint(record, at)?;
        record.get(at + used..at + used + len as usize)
    }
}

fn entry(data: &[u8], table: &[[u8; 4]], control_bytes: usize) -> Option<Entry> {
    let label_len = *data.first()? as usize;
    let label = data.get(1..1 + label_len)?.to_vec();
    let control = data.get(1 + label_len..1 + label_len + control_bytes)?;
    let mut at = 1 + label_len + control_bytes;
    // What each tag of the table holds in this entry: so many values, or so many bytes of them.
    let mut plan: Vec<(u8, usize, Option<usize>, Option<usize>)> = Vec::new();
    let mut control_at = 0;
    for [tag, per, mask, end] in table {
        if *end == 1 {
            control_at += 1;
            continue;
        }
        let value = control.get(control_at)? & mask;
        if value == 0 {
            continue;
        }
        if value == *mask && mask.count_ones() > 1 {
            let (bytes, used) = varint(data, at)?;
            at += used;
            plan.push((*tag, *per as usize, None, Some(bytes as usize)));
        } else {
            plan.push((*tag, *per as usize, Some((value >> mask.trailing_zeros()) as usize), None));
        }
    }
    let mut tags = Vec::with_capacity(plan.len());
    for (tag, per, count, bytes) in plan {
        let mut values = Vec::new();
        match (count, bytes) {
            (Some(count), _) => {
                for _ in 0..count * per {
                    let (value, used) = varint(data, at)?;
                    at += used;
                    values.push(value);
                }
            }
            (None, Some(bytes)) => {
                let end = at + bytes;
                while at < end {
                    let (value, used) = varint(data, at)?;
                    at += used;
                    values.push(value);
                }
            }
            (None, None) => {}
        }
        tags.push((tag, values));
    }
    Some(Entry { label, tags })
}
