//! Text between UTF-8 and the UTF-16 that PDFium speaks. Broken input becomes U+FFFD: text in a
//! PDF can hold anything.

const REPLACEMENT: u32 = 0xfffd;

fn append(result: &mut String, c: u32) {
    // Only whole characters come here: a half of a pair was replaced before.
    result.push(char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER));
}

/// UTF-16 as UTF-8. Half a pair becomes U+FFFD.
pub fn to_utf8(text: &[u16]) -> String {
    let mut result = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let c = u32::from(text[i]);
        if !(0xd800..=0xdfff).contains(&c) {
            append(&mut result, c);
        } else if c < 0xdc00 && i + 1 < text.len() && (0xdc00..=0xdfff).contains(&text[i + 1]) {
            i += 1;
            append(&mut result, 0x10000 + ((c - 0xd800) << 10) + (u32::from(text[i]) - 0xdc00));
        } else {
            append(&mut result, REPLACEMENT);
        }
        i += 1;
    }
    result
}

/// UTF-8 as UTF-16. The bytes need not be valid: a character that is cut off or out of range
/// becomes U+FFFD.
pub fn to_utf16(text: &[u8]) -> Vec<u16> {
    let mut result = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let lead = text[i];
        i += 1;
        let following: i32 = if lead < 0x80 {
            0
        } else if lead >= 0xf0 {
            3
        } else if lead >= 0xe0 {
            2
        } else if lead >= 0xc0 {
            1
        } else {
            -1
        };
        let mut c: u32 = match following {
            -1 => REPLACEMENT,
            0 => u32::from(lead),
            _ => u32::from(lead) & (0x3f >> following),
        };
        for _ in 0..following {
            if i >= text.len() || (text[i] & 0xc0) != 0x80 {
                c = REPLACEMENT;
                break;
            }
            c = (c << 6) | u32::from(text[i] & 0x3f);
            i += 1;
        }
        if c > 0x10ffff || (0xd800..=0xdfff).contains(&c) {
            c = REPLACEMENT;
        }
        if c < 0x10000 {
            result.push(c as u16);
        } else {
            result.push((0xd800 + ((c - 0x10000) >> 10)) as u16);
            result.push((0xdc00 + ((c - 0x10000) & 0x3ff)) as u16);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_survives_both_ways() {
        let text = "a é 几何 😀";
        assert_eq!(to_utf8(&to_utf16(text.as_bytes())), text);
        assert_eq!(to_utf16(text.as_bytes()), text.encode_utf16().collect::<Vec<_>>());
    }

    #[test]
    fn broken_text_is_replaced() {
        // Half a character, and a character that is cut off.
        assert_eq!(to_utf8(&[0xd83d, u16::from(b'!')]), "\u{fffd}!");
        assert_eq!(to_utf8(&[0xd83d, u16::from(b'!')]).as_bytes(), b"\xef\xbf\xbd!");
        assert_eq!(to_utf16(b"\xe5\x87"), [0xfffd]);
        // The second half first, a pair at the end, a byte that begins nothing.
        assert_eq!(to_utf8(&[0xdc00, 0xd83d, 0xde00, 0xd83d]), "\u{fffd}😀\u{fffd}");
        assert_eq!(to_utf16(b"\x80a"), [0xfffd, u16::from(b'a')]);
    }

    #[test]
    fn utf16_is_read_as_the_standard_library_reads_it() {
        let mut seed = 7u32;
        for _ in 0..2000 {
            let text: Vec<u16> = (0..12)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    // Many halves of pairs among them.
                    if seed >> 30 == 0 { 0xd800 + ((seed >> 8) % 0x800) as u16 } else { (seed >> 8) as u16 }
                })
                .collect();
            assert_eq!(to_utf8(&text), String::from_utf16_lossy(&text));
        }
    }
}
