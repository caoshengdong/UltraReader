//! The answers as the JSON text the interface reads. It is written by hand and not by a JSON
//! library, so that it stays what it was byte for byte: numbers with six decimals, and
//! `\u00xx` for every control character.

use std::fmt::Write;

use crate::{OutlineItem, PageLink, PageRect, PlacedLink, SearchResults, TextSelection};

/// Appends a JSON string.
pub fn append_text(target: &mut String, text: &str) {
    target.push('"');
    for c in text.chars() {
        if c == '"' || c == '\\' {
            target.push('\\');
            target.push(c);
        } else if (c as u32) < 0x20 {
            let _ = write!(target, "\\u00{:02x}", c as u32);
        } else {
            target.push(c);
        }
    }
    target.push('"');
}

/// Appends a number as C's `%f` writes it, which is what `std::to_string` does.
pub fn append_number(target: &mut String, value: f32) {
    let _ = write!(target, "{:.6}", f64::from(value));
}

fn append_rect(target: &mut String, rect: &PageRect) {
    target.push_str("{\"x\":");
    append_number(target, rect.x);
    target.push_str(",\"y\":");
    append_number(target, rect.y);
    target.push_str(",\"width\":");
    append_number(target, rect.width);
    target.push_str(",\"height\":");
    append_number(target, rect.height);
    target.push('}');
}

/// Appends `[{"x","y","width","height"}]`.
pub fn append_rects(target: &mut String, rects: &[PageRect]) {
    target.push('[');
    for (index, rect) in rects.iter().enumerate() {
        if index > 0 {
            target.push(',');
        }
        append_rect(target, rect);
    }
    target.push(']');
}

/// `[{"title","page","depth"}]`, pages from 0 and -1 for a heading without one.
pub fn outline(items: &[OutlineItem]) -> String {
    let mut json = String::from("[");
    for item in items {
        if json.len() > 1 {
            json.push(',');
        }
        json.push_str("{\"title\":");
        append_text(&mut json, &item.title);
        let _ = write!(json, ",\"page\":{},\"depth\":{}}}", item.page, item.depth);
    }
    json.push(']');
    json
}

/// `{"matches": [{"page","before","text","after","rects"}], "next": the page to go on with}`
pub fn search(results: &SearchResults) -> String {
    let mut json = String::from("{\"matches\":[");
    for (index, (page, found)) in results.matches.iter().enumerate() {
        json.push_str(if index == 0 { "{\"page\":" } else { ",{\"page\":" });
        let _ = write!(json, "{page},\"before\":");
        append_text(&mut json, &found.before);
        json.push_str(",\"text\":");
        append_text(&mut json, &found.text);
        json.push_str(",\"after\":");
        append_text(&mut json, &found.after);
        json.push_str(",\"rects\":");
        append_rects(&mut json, &found.rects);
        json.push('}');
    }
    let _ = write!(json, "],\"next\":{}}}", results.next);
    json
}

/// `{"text","rects"}`
pub fn selection(selection: &TextSelection) -> String {
    let mut json = String::from("{\"text\":");
    append_text(&mut json, &selection.text);
    json.push_str(",\"rects\":");
    append_rects(&mut json, &selection.rects);
    json.push('}');
    json
}

/// `{"page","address","y"}`, or `null` where there is no link.
pub fn link(link: Option<&PageLink>) -> String {
    let Some(link) = link else {
        return "null".to_owned();
    };
    let mut json = format!("{{\"page\":{},\"address\":", link.page);
    append_text(&mut json, &link.address);
    json.push_str(",\"y\":");
    append_number(&mut json, link.y);
    json.push_str(",\"x\":");
    append_number(&mut json, link.x);
    json.push('}');
    json
}

/// `[{"rects","page","address"}]`: the links of a page.
pub fn links(links: &[PlacedLink]) -> String {
    let mut json = String::from("[");
    for placed in links {
        if json.len() > 1 {
            json.push(',');
        }
        json.push_str("{\"rects\":");
        append_rects(&mut json, &placed.rects);
        let _ = write!(json, ",\"page\":{},\"address\":", placed.link.page);
        append_text(&mut json, &placed.link.address);
        json.push('}');
    }
    json.push(']');
    json
}

/// `{"x","y","width","height"}` of what is printed on a page, 0..1, or `null` for an empty page.
pub fn content_box(content: Option<&PageRect>) -> String {
    let Some(content) = content else {
        return "null".to_owned();
    };
    let mut json = String::new();
    append_rect(&mut json, content);
    json
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TextMatch;
    use std::ffi::{c_char, c_double, c_int};

    unsafe extern "C" {
        fn snprintf(buffer: *mut c_char, size: usize, format: *const c_char, ...) -> c_int;
    }

    fn printed(value: f32) -> String {
        let mut buffer = [0u8; 128];
        let length = unsafe {
            snprintf(buffer.as_mut_ptr().cast(), buffer.len(), c"%f".as_ptr(), c_double::from(value))
        };
        String::from_utf8(buffer[..length as usize].to_vec()).unwrap()
    }

    fn number(value: f32) -> String {
        let mut text = String::new();
        append_number(&mut text, value);
        text
    }

    #[test]
    fn numbers_are_written_as_c_writes_them() {
        // Among them the halves that are rounded to the even digit, which a float can hold.
        let mut values = vec![0.0, -0.0, 1.0, 0.5, 0.25, 0.123_456_7, 0.007_812_5, 0.023_437_5, 0.000_000_5,
                              0.999_999_5, 1.0e-7, 12_345.678, -3.5, 1.0e10, f32::MAX, f32::MIN_POSITIVE,
                              0.015, 1.0 / 3.0, 2.0 / 3.0];
        for exponent in 1..=24 {
            for odd in [1, 3, 5, 7, 9, 11, 13, 15, 125, 375] {
                values.push(odd as f32 / (1u32 << exponent) as f32);
            }
        }
        for units in 0..=100_000 {
            values.push(units as f32 * (1.0f32 / 100_000.0));
        }
        let mut seed = 99u32;
        for _ in 0..100_000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            values.push((seed >> 8) as f32 / (1u32 << 24) as f32);
            values.push(f32::from_bits(seed % 0x7f80_0000));
        }
        for value in values {
            assert_eq!(number(value), printed(value), "{value:e}");
            assert_eq!(number(-value), printed(-value), "-{value:e}");
        }
    }

    #[test]
    fn text_is_escaped_as_before() {
        let mut text = String::new();
        append_text(&mut text, "a\"b\\c\n\t\u{1}\u{1f} \u{7f}é几😀/");
        assert_eq!(text, "\"a\\\"b\\\\c\\u000a\\u0009\\u0001\\u001f \u{7f}é几😀/\"");
        let read: String = serde_json::from_str(&text).unwrap();
        assert_eq!(read, "a\"b\\c\n\t\u{1}\u{1f} \u{7f}é几😀/");
    }

    #[test]
    fn answers_are_written_as_before() {
        let rect = PageRect { x: 0.25, y: 0.5, width: 0.125, height: 1.0 };
        assert_eq!(outline(&[]), "[]");
        assert_eq!(
            outline(&[OutlineItem { title: "One".into(), page: 0, depth: 0 },
                      OutlineItem { title: "几何".into(), page: -1, depth: 2 }]),
            r#"[{"title":"One","page":0,"depth":0},{"title":"几何","page":-1,"depth":2}]"#
        );
        assert_eq!(search(&SearchResults { matches: Vec::new(), next: 1 }), r#"{"matches":[],"next":1}"#);
        let found = TextMatch { rects: vec![rect, rect], before: "The ".into(), text: "golden".into(), after: " ratio".into() };
        let one = r#"{"x":0.250000,"y":0.500000,"width":0.125000,"height":1.000000}"#;
        assert_eq!(
            search(&SearchResults { matches: vec![(1, found.clone()), (4, TextMatch::default())], next: 6 }),
            format!(r#"{{"matches":[{{"page":1,"before":"The ","text":"golden","after":" ratio","rects":[{one},{one}]}},{{"page":4,"before":"","text":"","after":"","rects":[]}}],"next":6}}"#)
        );
        assert_eq!(selection(&TextSelection::default()), r#"{"text":"","rects":[]}"#);
        assert_eq!(selection(&TextSelection { text: "a\nb".into(), rects: vec![rect] }),
                   format!(r#"{{"text":"a\u000ab","rects":[{one}]}}"#));
        assert_eq!(link(None), "null");
        assert_eq!(link(Some(&PageLink { page: 5, address: String::new(), y: 0.25, x: 0.5 })), r#"{"page":5,"address":"","y":0.250000,"x":0.500000}"#);
        assert_eq!(link(Some(&PageLink { page: -1, address: "https://example.com/book".into(), y: 0.0, x: 0.0 })),
                   r#"{"page":-1,"address":"https://example.com/book","y":0.000000,"x":0.000000}"#);
        assert_eq!(content_box(None), "null");
        assert_eq!(content_box(Some(&rect)), one);
    }
}
