//! What the typesetter needs to know about single characters.

/// Chinese characters, and the punctuation and full-width forms set with them.
pub(crate) fn is_han(c: char) -> bool {
    matches!(c as u32,
        0x2E80..=0x2FDF      // radicals
        | 0x3000..=0x303F    // CJK symbols and punctuation
        | 0x3100..=0x312F    // bopomofo
        | 0x31A0..=0x31EF
        | 0x3200..=0x33FF    // enclosed letters, compatibility
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFE10..=0xFE1F
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60    // full-width forms
        | 0xFFE0..=0xFFE6
        | 0x20000..=0x323AF)
}

pub(crate) fn is_kana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF61..=0xFF9F | 0x1B000..=0x1B16F)
}

pub(crate) fn is_hangul(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xFFA0..=0xFFDC)
}

/// A character set on the square of East Asian type.
pub(crate) fn is_cjk(c: char) -> bool {
    is_han(c) || is_kana(c) || is_hangul(c)
}

/// A letter of East Asian writing, as opposed to its punctuation: what counts for deciding
/// whether a book is a Chinese, Japanese or Korean one.
pub(crate) fn is_cjk_letter(c: char) -> bool {
    matches!(c as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF
        | 0x3041..=0x3096 | 0x30A1..=0x30FA | 0xAC00..=0xD7A3)
}

/// Punctuation that Latin and Chinese type share: in Chinese text it is drawn on the square.
pub(crate) fn is_shared_punctuation(c: char) -> bool {
    matches!(c, '\u{2018}' | '\u{2019}' | '\u{201C}' | '\u{201D}' | '\u{2014}' | '\u{2026}' | '\u{00B7}' | '\u{2027}')
}

/// Nothing is drawn for these, and nothing is missing when a font lacks them.
pub(crate) fn is_invisible(c: char) -> bool {
    let u = c as u32;
    u < 0x20
        || (0x7F..=0x9F).contains(&u)
        || matches!(u,
            0x00AD | 0x034F | 0x061C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180B..=0x180F
            | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F
            | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFF8 | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF)
}

/// White space that a line may end at, or that takes the room of one.
pub(crate) fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\u{00A0}' | '\t' | '\n' | '\r' | '\u{2028}' | '\u{2029}' | '\u{000B}' | '\u{000C}')
        || matches!(c as u32, 0x2000..=0x200A | 0x202F | 0x205F | 0x1680)
}

/// Part of a word, for choosing the word under a point.
pub(crate) fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || matches!(c as u32, 0x0300..=0x036F)
}

/// May stand inside a word between two letters: `don't`, `well-known` stays two words.
pub(crate) fn joins_word(c: char) -> bool {
    matches!(c, '\'' | '\u{2019}' | '\u{00AD}')
}

pub(crate) fn is_rtl(c: char) -> bool {
    matches!(c as u32,
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF
        | 0x202B | 0x202E | 0x2067 | 0x200F)
}
