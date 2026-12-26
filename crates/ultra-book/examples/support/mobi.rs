//! Writers of Mobipocket and KF8 books, as the published descriptions of the formats lay them
//! out: enough of each to read back, not enough to sell.

use std::collections::HashMap;

use super::plate;

const NONE: u32 = 0xFFFF_FFFF;

/// A number written forwards: seven bits a byte, the last byte marked by its high bit.
pub fn varint(value: u32) -> Vec<u8> {
    let mut out = vec![(value & 0x7F) as u8 | 0x80];
    let mut rest = value >> 7;
    while rest > 0 {
        out.insert(0, (rest & 0x7F) as u8);
        rest >>= 7;
    }
    out
}

/// A number in the digits 0-9 and A-V, `width` digits wide.
pub fn base32(mut value: usize, width: usize) -> String {
    let mut digits = Vec::new();
    while digits.len() < width || value > 0 {
        digits.push(b"0123456789ABCDEFGHIJKLMNOPQRSTUV"[value % 32]);
        value /= 32;
    }
    digits.reverse();
    String::from_utf8(digits).unwrap_or_default()
}

/// A Palm database of these records.
pub fn palm_db(name: &str, kind: &[u8; 8], records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0u8; 78];
    out[..name.len().min(31)].copy_from_slice(&name.as_bytes()[..name.len().min(31)]);
    out[60..68].copy_from_slice(kind);
    out[76..78].copy_from_slice(&(records.len() as u16).to_be_bytes());
    let mut offset = 78 + records.len() * 8 + 2;
    for (index, record) in records.iter().enumerate() {
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&((index as u32) * 2).to_be_bytes());
        offset += record.len();
    }
    out.extend_from_slice(&[0, 0]);
    for record in records {
        out.extend_from_slice(record);
    }
    out
}

/// One record of text packed as PalmDOC does.
pub fn palmdoc_pack(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut seen: HashMap<[u8; 3], usize> = HashMap::new();
    let mut at = 0;
    while at < data.len() {
        if at + 3 <= data.len() {
            let key = [data[at], data[at + 1], data[at + 2]];
            if let Some(&before) = seen.get(&key)
                && at - before <= 2047
            {
                let mut len = 3;
                while len < 10 && at + len < data.len() && data[before + len] == data[at + len] {
                    len += 1;
                }
                let pair = 0x8000 | ((at - before) << 3) | (len - 3);
                out.extend_from_slice(&(pair as u16).to_be_bytes());
                for step in 0..len {
                    if at + step + 3 <= data.len() {
                        seen.insert([data[at + step], data[at + step + 1], data[at + step + 2]], at + step);
                    }
                }
                at += len;
                continue;
            }
            seen.insert(key, at);
        }
        let byte = data[at];
        if byte == b' ' && at + 1 < data.len() && (0x40..0x80).contains(&data[at + 1]) {
            out.push(data[at + 1] ^ 0x80);
            at += 2;
        } else if byte == 0 || (9..0x80).contains(&byte) {
            out.push(byte);
            at += 1;
        } else {
            out.push(1);
            out.push(byte);
            at += 1;
        }
    }
    out
}

/// The phrases of the test dictionary: 128 with codes of eight bits, then every byte with a
/// code of nine.
const PHRASES: [&[u8]; 3] = [b"the ", b" and ", b"the lamp"];

struct Bits {
    out: Vec<u8>,
    filled: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        for bit in (0..count).rev() {
            if self.filled.is_multiple_of(8) {
                self.out.push(0);
            }
            if value >> bit & 1 != 0 {
                let last = self.out.len() - 1;
                self.out[last] |= 0x80 >> (self.filled % 8);
            }
            self.filled += 1;
        }
    }

    /// The code of a phrase by its number in the dictionary.
    fn phrase(&mut self, number: u32) {
        if number < 128 { self.put(255 - number, 8) } else { self.put(383 - number, 9) }
    }
}

/// One record of text packed with the test dictionary.
pub fn huff_pack(data: &[u8]) -> Vec<u8> {
    let mut bits = Bits { out: Vec::new(), filled: 0 };
    let mut at = 0;
    while at < data.len() {
        let rest = &data[at..];
        if rest.starts_with(PHRASES[2]) {
            bits.phrase(2);
            at += PHRASES[2].len();
        } else if rest.starts_with(PHRASES[0]) {
            bits.phrase(0);
            at += PHRASES[0].len();
        } else if rest.starts_with(PHRASES[1]) {
            bits.phrase(1);
            at += PHRASES[1].len();
        } else {
            bits.phrase(128 + data[at] as u32);
            at += 1;
        }
    }
    bits.out
}

/// The HUFF record and the two CDIC records of the test dictionary.
pub fn huff_records() -> Vec<Vec<u8>> {
    let mut huff = b"HUFF".to_vec();
    huff.extend_from_slice(&24u32.to_be_bytes());
    huff.extend_from_slice(&24u32.to_be_bytes());
    huff.extend_from_slice(&(24u32 + 1024).to_be_bytes());
    huff.extend_from_slice(&[0; 8]);
    for first in 0..256u32 {
        let entry = if first >= 128 { 255 << 8 | 0x80 | 8 } else { 9 };
        huff.extend_from_slice(&(entry as u32).to_be_bytes());
    }
    for length in 1..=32u32 {
        huff.extend_from_slice(&0u32.to_be_bytes());
        huff.extend_from_slice(&(if length == 9 { 383u32 } else { 0 }).to_be_bytes());
    }
    // The third phrase is itself packed: the first phrase, then four letters.
    let mut packed = Bits { out: Vec::new(), filled: 0 };
    packed.phrase(0);
    for letter in b"lamp" {
        packed.phrase(128 + *letter as u32);
    }
    let mut phrases: Vec<(Vec<u8>, bool)> = vec![(PHRASES[0].to_vec(), true), (PHRASES[1].to_vec(), true), (packed.out, false)];
    while phrases.len() < 128 {
        phrases.push((b"?".to_vec(), true));
    }
    for byte in 0..=255u8 {
        phrases.push((vec![byte], true));
    }
    let mut records = vec![huff];
    for chunk in phrases.chunks(256) {
        let mut record = b"CDIC".to_vec();
        record.extend_from_slice(&16u32.to_be_bytes());
        record.extend_from_slice(&(phrases.len() as u32).to_be_bytes());
        record.extend_from_slice(&8u32.to_be_bytes());
        let mut body = Vec::new();
        for (phrase, plain) in chunk {
            record.extend_from_slice(&((chunk.len() * 2 + body.len()) as u16).to_be_bytes());
            body.extend_from_slice(&((phrase.len() as u16) | if *plain { 0x8000 } else { 0 }).to_be_bytes());
            body.extend_from_slice(phrase);
        }
        record.extend_from_slice(&body);
        records.push(record);
    }
    records
}

/// Text with its places worked out: `{@name}` marks a place and is taken out, `{>name}` is
/// replaced by the offset of that place, ten digits wide. The offsets too are given.
pub fn lay_out(template: &[u8]) -> (Vec<u8>, HashMap<String, usize>) {
    let mut marks = HashMap::new();
    let mut pieces: Vec<(Vec<u8>, Option<String>)> = Vec::new();
    let mut literal = Vec::new();
    let mut len = 0usize;
    let mut at = 0;
    while at < template.len() {
        let special = template[at] == b'{' && matches!(template.get(at + 1), Some(b'@' | b'>'));
        let close = if special { template[at..].iter().position(|byte| *byte == b'}') } else { None };
        match close {
            Some(close) => {
                let name = String::from_utf8_lossy(&template[at + 2..at + close]).into_owned();
                if template[at + 1] == b'@' {
                    marks.insert(name, len);
                } else {
                    pieces.push((std::mem::take(&mut literal), Some(name)));
                    len += 10;
                }
                at += close + 1;
            }
            None => {
                literal.push(template[at]);
                len += 1;
                at += 1;
            }
        }
    }
    pieces.push((literal, None));
    let mut out = Vec::with_capacity(len);
    for (literal, name) in pieces {
        out.extend_from_slice(&literal);
        if let Some(name) = name {
            out.extend_from_slice(format!("{:010}", marks.get(&name).copied().unwrap_or(0)).as_bytes());
        }
    }
    (out, marks)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Packing {
    Plain,
    PalmDoc,
    Huff,
}

/// The records of the text: each 4096 bytes of it packed, with what the header's flags (3)
/// say follows the text of a record: the bytes of a character cut in two, then an entry of
/// three bytes.
pub fn text_records(text: &[u8], packing: Packing) -> Vec<Vec<u8>> {
    let mut records = Vec::new();
    let chunks: Vec<&[u8]> = text.chunks(4096).collect();
    for (index, chunk) in chunks.iter().enumerate() {
        let mut record = match packing {
            Packing::Plain => chunk.to_vec(),
            Packing::PalmDoc => palmdoc_pack(chunk),
            Packing::Huff => huff_pack(chunk),
        };
        let overlap: Vec<u8> = chunks.get(index + 1).map(|next| next.iter().copied().take_while(|byte| byte & 0xC0 == 0x80).take(3).collect()).unwrap_or_default();
        record.extend_from_slice(&overlap);
        record.push(overlap.len() as u8);
        record.extend_from_slice(&[0xAA, 0xBB, 0x83]);
        records.push(record);
    }
    records
}

/// What the first record of a book says.
pub struct Record0 {
    pub packing: Packing,
    pub text_length: usize,
    pub text_records: usize,
    pub encryption: u16,
    pub utf8: bool,
    pub version: u32,
    pub locale: u32,
    pub first_image: u32,
    pub huff_first: u32,
    pub huff_count: u32,
    pub ncx: u32,
    pub flows: u32,
    pub fragments: u32,
    pub skeletons: u32,
    pub title: Vec<u8>,
    pub exth: Vec<(u32, Vec<u8>)>,
}

impl Record0 {
    pub fn bytes(&self) -> Vec<u8> {
        const MOBI_LEN: usize = 248;
        let mut out = vec![0u8; 16 + MOBI_LEN];
        let mut put = |at: usize, value: u32| out[at..at + 4].copy_from_slice(&value.to_be_bytes());
        let compression: u32 = match self.packing {
            Packing::Plain => 1,
            Packing::PalmDoc => 2,
            Packing::Huff => 0x4448,
        };
        put(0, compression << 16);
        put(4, self.text_length as u32);
        put(8, (self.text_records as u32) << 16 | 4096);
        put(12, (self.encryption as u32) << 16);
        put(16, u32::from_be_bytes(*b"MOBI"));
        put(20, MOBI_LEN as u32);
        put(24, 2);
        put(28, if self.utf8 { 65001 } else { 1252 });
        put(32, 0x1234_5678);
        put(36, self.version);
        for at in (40..80).step_by(4) {
            put(at, NONE);
        }
        put(80, self.text_records as u32 + 1);
        put(92, self.locale);
        put(104, self.version);
        put(108, self.first_image);
        put(112, self.huff_first);
        put(116, self.huff_count);
        put(128, 0x40);
        put(164, NONE);
        put(168, NONE);
        put(192, self.flows);
        put(196, if self.flows == NONE { 1 } else { 2 });
        put(200, NONE);
        put(208, NONE);
        put(240, 3);
        put(244, self.ncx);
        put(248, self.fragments);
        put(252, self.skeletons);
        put(256, NONE);
        put(260, NONE);
        let mut exth = Vec::new();
        for (tag, value) in &self.exth {
            exth.extend_from_slice(&tag.to_be_bytes());
            exth.extend_from_slice(&(value.len() as u32 + 8).to_be_bytes());
            exth.extend_from_slice(value);
        }
        let padding = (4 - exth.len() % 4) % 4;
        let mut block = b"EXTH".to_vec();
        block.extend_from_slice(&((12 + exth.len() + padding) as u32).to_be_bytes());
        block.extend_from_slice(&(self.exth.len() as u32).to_be_bytes());
        block.extend_from_slice(&exth);
        block.extend_from_slice(&vec![0; padding]);
        let name_at = out.len() + block.len();
        out[84..88].copy_from_slice(&(name_at as u32).to_be_bytes());
        out[88..92].copy_from_slice(&(self.title.len() as u32).to_be_bytes());
        out.extend_from_slice(&block);
        out.extend_from_slice(&self.title);
        out.extend_from_slice(&[0; 8]);
        out
    }
}

/// An entry of an index: its label and the values of its tags.
pub type IndexEntry = (Vec<u8>, Vec<(u8, Vec<u32>)>);

/// The records of an index: its header with the table of tags, one record of entries, and
/// the record of its strings where it has any.
pub fn index_records(table: &[[u8; 4]], entries: &[IndexEntry], strings: Option<&[u8]>) -> Vec<Vec<u8>> {
    let mut header = b"INDX".to_vec();
    for value in [192u32, 0, 0, 2, 0, 1, 65001, NONE, entries.len() as u32, 0, 0, 0, u32::from(strings.is_some())] {
        header.extend_from_slice(&value.to_be_bytes());
    }
    header.resize(192, 0);
    header.extend_from_slice(b"TAGX");
    header.extend_from_slice(&((12 + table.len() * 4) as u32).to_be_bytes());
    header.extend_from_slice(&1u32.to_be_bytes());
    for row in table {
        header.extend_from_slice(row);
    }

    let mut data = b"INDX".to_vec();
    data.resize(192, 0);
    data[4..8].copy_from_slice(&192u32.to_be_bytes());
    let mut offsets = Vec::new();
    for (label, tags) in entries {
        offsets.push(data.len() as u16);
        data.push(label.len() as u8);
        data.extend_from_slice(label);
        let mut control = 0u8;
        let mut sizes = Vec::new();
        let mut values = Vec::new();
        for [tag, per, mask, end] in table {
            let Some((_, list)) = tags.iter().find(|(key, _)| key == tag).filter(|_| *end == 0) else {
                continue;
            };
            let count = (list.len() / *per as usize) as u8;
            let most = mask >> mask.trailing_zeros();
            let packed: Vec<u8> = list.iter().flat_map(|value| varint(*value)).collect();
            if mask.count_ones() > 1 && count >= most {
                control |= mask;
                sizes.extend_from_slice(&varint(packed.len() as u32));
            } else {
                control |= count << mask.trailing_zeros() & mask;
            }
            values.extend_from_slice(&packed);
        }
        data.push(control);
        data.extend_from_slice(&sizes);
        data.extend_from_slice(&values);
    }
    while !data.len().is_multiple_of(4) {
        data.push(0);
    }
    let offsets_at = data.len() as u32;
    data[20..24].copy_from_slice(&offsets_at.to_be_bytes());
    data[24..28].copy_from_slice(&(entries.len() as u32).to_be_bytes());
    data.extend_from_slice(b"IDXT");
    for offset in offsets {
        data.extend_from_slice(&offset.to_be_bytes());
    }
    let mut records = vec![header, data];
    if let Some(strings) = strings {
        records.push(strings.to_vec());
    }
    records
}

/// The strings of an index in one record, and where each starts.
pub fn index_strings(strings: &[&str]) -> (Vec<u8>, Vec<u32>) {
    let mut record = Vec::new();
    let mut offsets = Vec::new();
    for string in strings {
        offsets.push(record.len() as u32);
        record.extend_from_slice(&varint(string.len() as u32));
        record.extend_from_slice(string.as_bytes());
    }
    (record, offsets)
}

/// The table of tags of a table of contents: place, length, title, depth, place by fragment,
/// the entry above, the first and the last entry below.
pub const CONTENTS_TAGS: [[u8; 4]; 9] = [[1, 1, 1, 0], [2, 1, 2, 0], [3, 1, 4, 0], [4, 1, 8, 0], [6, 2, 16, 0], [21, 1, 32, 0], [22, 1, 64, 0], [23, 1, 128, 0], [0, 0, 0, 1]];

/// The page of HTML an older Mobipocket book is, with its places to be worked out.
pub fn older_template(paragraphs: usize) -> String {
    let mut text = String::from(
        r#"<html><head><guide><reference type="toc" title="Table of Contents" filepos={>toc} /></guide></head><body>
<h1>The Tin Box</h1>
<p align="center">A story in two chapters, with a café and a naïve passenger.</p>
<p><img recindex="00001" alt="the box"></p>
<mbp:pagebreak/>
{@toc}<h2>Contents</h2>
<p><a filepos={>one}>One: The Boat</a></p>
<blockquote><a filepos={>two}>Two: The Passenger</a></blockquote>
<mbp:pagebreak/>
{@one}<h2>One: The Boat</h2>
<p>The boat came in at dusk and the keeper watched the lamp <i>and</i> the water. <a filepos={>deep}>Skip to the letter</a>, or read <a href="https://example.org/tides">the tide tables</a>.</p>
"#,
    );
    for number in 1..=paragraphs {
        text.push_str(&format!("<p>Paragraph {number}: the tide rose and the tide fell, and the lamp burned on over the harbour and the hills.<p>An unclosed paragraph follows it, {number}.\n"));
    }
    text.push_str(
        r#"<mbp:pagebreak />
{@two}<h2>Two: The Passenger</h2>
<p>He carried a tin box <img recindex="2" alt="[seal]"/> under one arm.</p>
<p>{@deep}<b>The letter</b> said only: keep the light. <a filepos={>one}>Back to chapter one</a>.</p>
</body></html>"#,
    );
    text
}

pub struct Older {
    pub packing: Packing,
    pub utf8: bool,
    pub encryption: u16,
    /// With the table of contents as an index, besides the one printed in the text.
    pub index: bool,
    pub paragraphs: usize,
}

pub fn pictures() -> Vec<Vec<u8>> {
    vec![plate(64, 96, [38, 70, 110]), plate(16, 16, [150, 40, 40])]
}

/// The records of an older Mobipocket book, without the mark that ends the file.
pub fn older_records(options: &Older) -> Vec<Vec<u8>> {
    let template = older_template(options.paragraphs);
    let encoded = if options.utf8 { template.replace("café", "café 咖啡馆").into_bytes() } else { encoding_rs::WINDOWS_1252.encode(&template).0.into_owned() };
    let (text, marks) = lay_out(&encoded);
    let texts = text_records(&text, options.packing);
    let mut records: Vec<Vec<u8>> = vec![Vec::new()];
    records.extend(texts.iter().cloned());
    let mut ncx = NONE;
    if options.index {
        ncx = records.len() as u32;
        let (strings, at) = index_strings(&["One: The Boat", "Two: The Passenger", "The letter"]);
        let place = |name: &str| marks[name] as u32;
        let entries: Vec<IndexEntry> = vec![
            (b"000".to_vec(), vec![(1, vec![place("one")]), (2, vec![10]), (3, vec![at[0]]), (4, vec![0])]),
            (b"001".to_vec(), vec![(1, vec![place("two")]), (2, vec![10]), (3, vec![at[1]]), (4, vec![0]), (22, vec![2]), (23, vec![2])]),
            (b"002".to_vec(), vec![(1, vec![place("deep")]), (2, vec![10]), (3, vec![at[2]]), (4, vec![1]), (21, vec![1])]),
        ];
        records.extend(index_records(&CONTENTS_TAGS, &entries, Some(&strings)));
    }
    let (mut huff_first, mut huff_count) = (0, 0);
    if options.packing == Packing::Huff {
        huff_first = records.len() as u32;
        let huff = huff_records();
        huff_count = huff.len() as u32;
        records.extend(huff);
    }
    let first_image = records.len() as u32;
    records.extend(pictures());
    let title = if options.utf8 { "The Tin Box · 铁皮盒子".as_bytes().to_vec() } else { b"The Tin Box".to_vec() };
    records[0] = Record0 {
        packing: options.packing,
        text_length: text.len(),
        text_records: texts.len(),
        encryption: options.encryption,
        utf8: options.utf8,
        version: 6,
        locale: 9,
        first_image,
        huff_first,
        huff_count,
        ncx,
        flows: NONE,
        fragments: NONE,
        skeletons: NONE,
        title,
        exth: vec![(100, b"Ultra Reader Samples".to_vec()), (524, b"en".to_vec()), (201, 0u32.to_be_bytes().to_vec()), (202, 1u32.to_be_bytes().to_vec())],
    }
    .bytes();
    records
}

const END: &[u8] = b"\xE9\x8E\x0D\x0A";

pub fn older(options: &Older) -> Vec<u8> {
    let mut records = older_records(options);
    records.push(END.to_vec());
    palm_db("The_Tin_Box", b"BOOKMOBI", &records)
}

pub fn sample_mobi() -> Vec<u8> {
    older(&Older { packing: Packing::PalmDoc, utf8: true, encryption: 0, index: true, paragraphs: 30 })
}

/// The parts of the KF8 sample: two skeletons, three fragments, a style sheet.
pub struct Newer {
    pub skeletons: [String; 2],
    pub fragments: [String; 3],
    pub css: &'static str,
    /// Where in the third fragment the place that links name lies.
    pub deep: usize,
}

pub fn newer_parts() -> Newer {
    let skeleton = |title: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>{title}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"kindle:flow:0001?mime=text/css\"/></head><body></body></html>"
        )
    };
    let third = "<h1 class=\"c\">Chapter Two · 第二章</h1><p>海面平得像一块没有写字的石板。</p><p id=\"deep\">The deep place. <a href=\"https://example.org/\">Out</a> and <a href=\"kindle:pos:fid:0000:off:0000000000\">back</a>.</p>".to_string();
    let deep = third.find("<p id=\"deep\"").unwrap_or(0);
    let first = format!(
        "<h1 id=\"one\" class=\"c\">Chapter One · 第一章</h1><p>Maren lit the lamp. <a href=\"kindle:pos:fid:0002:off:0000000000\">Go to chapter two</a>, or to <a href=\"kindle:pos:fid:0002:off:{}\">a place deep inside it</a>.</p>",
        base32(deep, 10)
    );
    let second = "<p class=\"b\">A second fragment of the first page.</p><p><img src=\"kindle:embed:0001?mime=image/png\" alt=\"lamp\"/></p>".to_string();
    Newer { skeletons: [skeleton("One"), skeleton("Two")], fragments: [first, second, third], css: ".c { text-align: center } .b { font-weight: bold }", deep }
}

/// The records of a KF8 book, without the mark that ends the file. The numbers its header
/// gives count from its first record.
pub fn newer_records(packing: Packing) -> Vec<Vec<u8>> {
    let parts = newer_parts();
    let [skeleton_one, skeleton_two] = &parts.skeletons;
    let [first, second, third] = &parts.fragments;
    let body = |skeleton: &str| skeleton.find("</body>").unwrap_or(0);
    let pages = format!("{skeleton_one}{first}{second}{skeleton_two}{third}");
    let text = format!("{pages}{}", parts.css).into_bytes();
    let second_start = skeleton_one.len() + first.len() + second.len();

    let texts = text_records(&text, packing);
    let mut records: Vec<Vec<u8>> = vec![Vec::new()];
    records.extend(texts.iter().cloned());

    let flows = records.len() as u32;
    let mut flow_record = b"FDST".to_vec();
    for value in [12u32, 2, 0, pages.len() as u32, pages.len() as u32, text.len() as u32] {
        flow_record.extend_from_slice(&value.to_be_bytes());
    }
    records.push(flow_record);

    let skeletons = records.len() as u32;
    let skeleton_entries: Vec<IndexEntry> = vec![
        (b"SKEL0000000000".to_vec(), vec![(1, vec![2]), (6, vec![0, skeleton_one.len() as u32])]),
        (b"SKEL0000000001".to_vec(), vec![(1, vec![1]), (6, vec![second_start as u32, skeleton_two.len() as u32])]),
    ];
    records.extend(index_records(&[[1, 1, 3, 0], [6, 2, 12, 0], [0, 0, 0, 1]], &skeleton_entries, None));

    let fragments = records.len() as u32;
    let (strings, at) = index_strings(&["P-//*[@aid='0']", "P-//*[@aid='1']", "P-//*[@aid='2']"]);
    let label = |place: usize| format!("{place:010}").into_bytes();
    let first_at = body(skeleton_one);
    let fragment_entries: Vec<IndexEntry> = vec![
        (label(first_at), vec![(2, vec![at[0]]), (3, vec![0]), (4, vec![0]), (6, vec![0, first.len() as u32])]),
        (label(first_at + first.len()), vec![(2, vec![at[1]]), (3, vec![0]), (4, vec![1]), (6, vec![first.len() as u32, second.len() as u32])]),
        (label(second_start + body(skeleton_two)), vec![(2, vec![at[2]]), (3, vec![1]), (4, vec![2]), (6, vec![0, third.len() as u32])]),
    ];
    records.extend(index_records(&[[2, 1, 1, 0], [3, 1, 2, 0], [4, 1, 4, 0], [6, 2, 8, 0], [0, 0, 0, 1]], &fragment_entries, Some(&strings)));

    let ncx = records.len() as u32;
    let (strings, at) = index_strings(&["Chapter One · 第一章", "Chapter Two · 第二章", "The deep place"]);
    let contents: Vec<IndexEntry> = vec![
        (b"000".to_vec(), vec![(1, vec![0]), (3, vec![at[0]]), (4, vec![0]), (6, vec![0, 0])]),
        (b"001".to_vec(), vec![(1, vec![second_start as u32]), (3, vec![at[1]]), (4, vec![0]), (6, vec![2, 0]), (22, vec![2]), (23, vec![2])]),
        (b"002".to_vec(), vec![(1, vec![second_start as u32]), (3, vec![at[2]]), (4, vec![1]), (6, vec![2, parts.deep as u32]), (21, vec![1])]),
    ];
    records.extend(index_records(&CONTENTS_TAGS, &contents, Some(&strings)));

    let first_image = records.len() as u32;
    records.extend(pictures());
    records[0] = Record0 {
        packing,
        text_length: text.len(),
        text_records: texts.len(),
        encryption: 0,
        utf8: true,
        version: 8,
        locale: 9,
        first_image,
        huff_first: 0,
        huff_count: 0,
        ncx,
        flows,
        fragments,
        skeletons,
        title: "The Tin Box · KF8".as_bytes().to_vec(),
        exth: vec![(100, b"Ultra Reader Samples".to_vec()), (524, b"en".to_vec()), (201, 0u32.to_be_bytes().to_vec())],
    }
    .bytes();
    records
}

pub fn sample_azw3() -> Vec<u8> {
    let mut records = newer_records(Packing::PalmDoc);
    records.push(END.to_vec());
    palm_db("The_Tin_Box", b"BOOKMOBI", &records)
}

/// A book in both forms: the older one first, then the mark between them, then KF8.
pub fn both() -> Vec<u8> {
    let mut records = older_records(&Older { packing: Packing::PalmDoc, utf8: true, encryption: 0, index: false, paragraphs: 3 });
    let boundary = records.len() as u32 + 1;
    // The older header names the record at which the newer form starts.
    let first = std::mem::take(&mut records[0]);
    let exth_at = 16 + 248;
    let mut patched = first[..exth_at + 12].to_vec();
    let count = u32::from_be_bytes([first[exth_at + 8], first[exth_at + 9], first[exth_at + 10], first[exth_at + 11]]);
    patched[exth_at + 8..exth_at + 12].copy_from_slice(&(count + 1).to_be_bytes());
    let old_len = u32::from_be_bytes([first[exth_at + 4], first[exth_at + 5], first[exth_at + 6], first[exth_at + 7]]);
    patched[exth_at + 4..exth_at + 8].copy_from_slice(&(old_len + 12).to_be_bytes());
    patched.extend_from_slice(&121u32.to_be_bytes());
    patched.extend_from_slice(&12u32.to_be_bytes());
    patched.extend_from_slice(&boundary.to_be_bytes());
    patched.extend_from_slice(&first[exth_at + 12..]);
    let name_at = u32::from_be_bytes([first[84], first[85], first[86], first[87]]) + 12;
    patched[84..88].copy_from_slice(&name_at.to_be_bytes());
    records[0] = patched;
    records.push(b"BOUNDARY".to_vec());
    records.extend(newer_records(Packing::PalmDoc));
    records.push(END.to_vec());
    palm_db("The_Tin_Box", b"BOOKMOBI", &records)
}

/// A text of the Palm, without Mobipocket's header.
pub fn palm_text(text: &str) -> Vec<u8> {
    let data = text.as_bytes();
    let chunks: Vec<Vec<u8>> = data.chunks(4096).map(palmdoc_pack).collect();
    let mut header = Vec::new();
    header.extend_from_slice(&2u16.to_be_bytes());
    header.extend_from_slice(&0u16.to_be_bytes());
    header.extend_from_slice(&(data.len() as u32).to_be_bytes());
    header.extend_from_slice(&(chunks.len() as u16).to_be_bytes());
    header.extend_from_slice(&4096u16.to_be_bytes());
    header.extend_from_slice(&[0; 4]);
    let mut records = vec![header];
    records.extend(chunks);
    palm_db("Harbour Notes", b"TEXtREAd", &records)
}
