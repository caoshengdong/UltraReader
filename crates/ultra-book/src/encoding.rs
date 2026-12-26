//! From the bytes of a file to its text: what markup says about its own encoding, and text that
//! keeps track of places counted in bytes.

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};

/// The encoding an XML or HTML file declares, and how many bytes its mark at the start takes.
pub(crate) fn markup_encoding(data: &[u8]) -> (&'static Encoding, usize) {
    if data.starts_with(b"\xEF\xBB\xBF") {
        return (UTF_8, 3);
    }
    if data.starts_with(b"\xFF\xFE") {
        return (UTF_16LE, 2);
    }
    if data.starts_with(b"\xFE\xFF") {
        return (UTF_16BE, 2);
    }
    if data.starts_with(b"<\0") {
        return (UTF_16LE, 0);
    }
    if data.starts_with(b"\0<") {
        return (UTF_16BE, 0);
    }
    let head = String::from_utf8_lossy(&data[..data.len().min(4096)]).to_ascii_lowercase();
    let declared = |from: &str, key: &str| -> Option<&'static Encoding> {
        let rest = &from[from.find(key)? + key.len()..];
        let rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '=' || c == '"' || c == '\'');
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' || c == ':')).unwrap_or(rest.len());
        Encoding::for_label(&rest.as_bytes()[..end])
    };
    let declaration = head.find("<?xml").and_then(|start| head[start..].find("?>").map(|end| &head[start..start + end]));
    let found = declaration.and_then(|declaration| declared(declaration, "encoding")).or_else(|| declared(&head, "charset"));
    // A file that says UTF-16 and was read this far as bytes is not UTF-16.
    (found.filter(|encoding| *encoding != UTF_16LE && *encoding != UTF_16BE).unwrap_or(UTF_8), 0)
}

pub(crate) fn decode(data: &[u8], encoding: &'static Encoding) -> String {
    if encoding == UTF_8 {
        return String::from_utf8_lossy(data).into_owned();
    }
    encoding.decode_without_bom_handling(data).0.into_owned()
}

/// The text of an XML or HTML file.
pub(crate) fn decode_markup(data: &[u8]) -> String {
    let (encoding, skip) = markup_encoding(data);
    decode(&data[skip..], encoding)
}

/// The text of `data`, and where in it each of `places` lies: they are offsets in bytes into
/// `data`, in rising order.
pub(crate) fn decode_with_places(data: &[u8], encoding: &'static Encoding, places: &[usize]) -> (String, Vec<usize>) {
    if encoding == UTF_8
        && let Ok(text) = std::str::from_utf8(data)
    {
        return (text.to_string(), places.iter().map(|place| (*place).min(data.len())).collect());
    }
    let mut text = String::with_capacity(data.len() + data.len() / 8);
    let mut mapped = Vec::with_capacity(places.len());
    let mut from = 0usize;
    for place in places {
        let to = (*place).clamp(from, data.len());
        if to > from {
            text.push_str(&decode(&data[from..to], encoding));
            from = to;
        }
        mapped.push(text.len());
    }
    text.push_str(&decode(&data[from..], encoding));
    (text, mapped)
}
