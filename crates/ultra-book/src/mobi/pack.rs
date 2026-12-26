//! How the text of a Mobipocket book is packed: PalmDOC's LZ77, and the Huffman code with a
//! dictionary of phrases (HUFF and CDIC records).

use crate::Error;
use crate::source::{u16be, u32be};

/// The most one record of text may unpack to.
const RECORD_LIMIT: usize = 1 << 20;

fn damaged(what: &str) -> Error {
    Error::Damaged(format!("the text of the book cannot be unpacked: {what}"))
}

/// PalmDOC: literals, runs of up to eight bytes taken as they are, a space joined with a
/// letter, and copies of what came up to 2047 bytes before.
pub(crate) fn palmdoc(data: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
    let start = out.len();
    let mut at = 0;
    while at < data.len() {
        let byte = data[at];
        at += 1;
        match byte {
            1..=8 => {
                let end = (at + byte as usize).min(data.len());
                out.extend_from_slice(&data[at..end]);
                at = end;
            }
            0 | 9..=0x7F => out.push(byte),
            0x80..=0xBF => {
                let Some(next) = data.get(at) else {
                    break;
                };
                at += 1;
                let pair = (byte as usize) << 8 | *next as usize;
                let distance = (pair >> 3) & 0x7FF;
                let length = (pair & 7) + 3;
                if distance == 0 || distance > out.len() - start {
                    // What follows a wrong copy is not text: the record ends here.
                    break;
                }
                for _ in 0..length {
                    out.push(out[out.len() - distance]);
                }
            }
            _ => {
                out.push(b' ');
                out.push(byte ^ 0x80);
            }
        }
        if out.len() - start > RECORD_LIMIT {
            return Err(damaged("a record is larger than a record may be"));
        }
    }
    Ok(())
}

pub(crate) struct Huff {
    /// By the first eight bits of a code: its length, whether that is known for certain, and
    /// the highest code of this length.
    first: Vec<(u32, bool, u64)>,
    lowest: [u64; 33],
    highest: [u64; 33],
    /// The phrases, and whether each is text as it stands (else it is packed itself).
    phrases: Vec<(Vec<u8>, bool)>,
}

impl Huff {
    /// `huff` is the HUFF record, `dictionaries` the CDIC records that follow it.
    pub fn new(huff: &[u8], dictionaries: &[Vec<u8>]) -> Result<Self, Error> {
        if huff.len() < 24 || huff[..4] != *b"HUFF" {
            return Err(damaged("its code table is missing"));
        }
        let first_at = u32be(huff, 8) as usize;
        let ranges_at = u32be(huff, 12) as usize;
        if first_at.checked_add(1024).is_none_or(|end| end > huff.len()) || ranges_at.checked_add(256).is_none_or(|end| end > huff.len()) {
            return Err(damaged("its code table is cut short"));
        }
        let mut first = Vec::with_capacity(256);
        for index in 0..256 {
            let value = u32be(huff, first_at + index * 4);
            let length = value & 0x1F;
            let certain = value & 0x80 != 0;
            if length == 0 || (length <= 8 && !certain) {
                return Err(damaged("its code table is wrong"));
            }
            let highest = (((value >> 8) as u64 + 1) << (32 - length)) - 1;
            first.push((length, certain, highest));
        }
        let mut lowest = [0u64; 33];
        let mut highest = [0u64; 33];
        for length in 1..=32usize {
            lowest[length] = (u32be(huff, ranges_at + (length - 1) * 8) as u64) << (32 - length);
            highest[length] = ((u32be(huff, ranges_at + (length - 1) * 8 + 4) as u64 + 1) << (32 - length)) - 1;
        }
        let mut phrases = Vec::new();
        for record in dictionaries {
            if record.len() < 16 || record[..4] != *b"CDIC" {
                return Err(damaged("a dictionary record is missing"));
            }
            let total = u32be(record, 8) as usize;
            let bits = u32be(record, 12);
            if bits > 16 || total > 1 << 24 {
                return Err(damaged("a dictionary record is wrong"));
            }
            let count = (1usize << bits).min(total.saturating_sub(phrases.len()));
            for index in 0..count {
                if 16 + index * 2 + 2 > record.len() {
                    return Err(damaged("a dictionary record is cut short"));
                }
                let at = 16 + u16be(record, 16 + index * 2) as usize;
                if at + 2 > record.len() {
                    return Err(damaged("a dictionary record is cut short"));
                }
                let header = u16be(record, at);
                let end = at + 2 + (header & 0x7FFF) as usize;
                if end > record.len() {
                    return Err(damaged("a dictionary record is cut short"));
                }
                phrases.push((record[at + 2..end].to_vec(), header & 0x8000 != 0));
            }
        }
        Ok(Self { first, lowest, highest, phrases })
    }

    pub fn unpack(&self, data: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
        let limit = out.len() + RECORD_LIMIT;
        let mut steps = 1usize << 22;
        self.unpack_into(data, out, 0, limit, &mut steps)
    }

    fn unpack_into(&self, data: &[u8], out: &mut Vec<u8>, depth: u8, limit: usize, steps: &mut usize) -> Result<(), Error> {
        if depth > 32 {
            return Err(damaged("its phrases are made of themselves"));
        }
        let mut left = data.len() as i64 * 8;
        let word = |at: usize| -> u64 {
            let mut bytes = [0u8; 8];
            for (index, byte) in bytes.iter_mut().enumerate() {
                *byte = data.get(at + index).copied().unwrap_or(0);
            }
            u64::from_be_bytes(bytes)
        };
        let mut at = 0usize;
        let mut window = word(0);
        let mut shift = 32i64;
        loop {
            if shift <= 0 {
                at += 4;
                window = word(at);
                shift += 32;
            }
            let code = (window >> shift) & 0xFFFF_FFFF;
            let (mut length, certain, mut highest) = self.first[(code >> 24) as usize];
            if !certain {
                while length <= 32 && code < self.lowest[length as usize] {
                    length += 1;
                }
                if length > 32 {
                    return Err(damaged("a code is not in its table"));
                }
                highest = self.highest[length as usize];
            }
            shift -= length as i64;
            left -= length as i64;
            if left < 0 {
                return Ok(());
            }
            if *steps == 0 {
                return Err(damaged("it takes too long"));
            }
            *steps -= 1;
            let index = highest.checked_sub(code).map(|above| (above >> (32 - length)) as usize);
            let Some((phrase, plain)) = index.and_then(|index| self.phrases.get(index)) else {
                return Err(damaged("a code names no phrase"));
            };
            if *plain {
                out.extend_from_slice(phrase);
            } else {
                self.unpack_into(phrase, out, depth + 1, limit, steps)?;
            }
            if out.len() > limit {
                return Err(damaged("a record is larger than a record may be"));
            }
        }
    }
}

/// How many bytes at the end of a record of text are not text: the entries the header's flags
/// tell of, each with its size written backwards at its end, and the bytes of a character that
/// reaches over into the next record.
pub(crate) fn trailing(record: &[u8], flags: u16) -> usize {
    let mut cut = 0usize;
    for bit in (1..16).rev() {
        if flags & (1 << bit) == 0 {
            continue;
        }
        let end = record.len().saturating_sub(cut);
        let mut size = 0usize;
        for byte in &record[end.saturating_sub(4)..end] {
            if byte & 0x80 != 0 {
                size = 0;
            }
            size = size << 7 | (byte & 0x7F) as usize;
        }
        cut = cut.saturating_add(size);
    }
    if flags & 1 != 0 && cut < record.len() {
        cut += (record[record.len() - cut - 1] & 3) as usize + 1;
    }
    cut.min(record.len())
}
