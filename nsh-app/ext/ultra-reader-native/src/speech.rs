//! Reading aloud: the sentences of a text, as they are said.

use std::ops::Range;

/// A sentence longer than this is said in parts, in bytes.
const LONGEST: usize = 420;
/// What an English sentence does not end with, although a full stop follows.
const SHORTENED: [&str; 24] = [
    "mr", "mrs", "ms", "dr", "prof", "st", "vs", "etc", "e.g", "i.e", "cf", "fig", "figs", "eq", "eqs", "no", "vol", "ch", "sec", "pp", "al", "jr",
    "sr", "approx",
];

fn closes(c: char) -> bool {
    matches!(c, '"' | '\'' | ')' | ']' | '}' | '”' | '’' | '»' | '」' | '』' | '）' | '】' | '》' | '〉')
}

/// Whether the full stop at the end of `before` belongs to a word or a number.
fn is_shortened(before: &str) -> bool {
    let word = before.rsplit(|c: char| c.is_whitespace() || matches!(c, '(' | '[' | '“' | '"')).next().unwrap_or("");
    let mut letters = word.chars();
    // An initial, as in "D. Knuth".
    if letters.next().is_some_and(char::is_uppercase) && letters.next().is_none() {
        return true;
    }
    SHORTENED.contains(&word.to_lowercase().as_str())
}

/// The sentences of a text, as ranges of its bytes, without the white space around them.
pub fn sentences(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let wide = matches!(c, '。' | '！' | '？' | '；' | '…');
        if c == '\n' {
            // An empty line ends whatever stands before it.
            let rest = text[at + 1..].trim_start_matches([' ', '\t', '\r']);
            if rest.starts_with('\n') {
                push(text, start..at, &mut found);
                start = at;
            }
            continue;
        }
        if !wide && !matches!(c, '.' | '!' | '?') {
            continue;
        }
        let mut end = at + c.len_utf8();
        while let Some(&(next, sign)) = chars.peek() {
            if !closes(sign) && !matches!(sign, '.' | '!' | '?' | '。' | '！' | '？' | '…') {
                break;
            }
            end = next + sign.len_utf8();
            chars.next();
        }
        if !wide {
            let rest = &text[end..];
            if rest.chars().next().is_some_and(|next| !next.is_whitespace()) {
                continue;
            }
            // A sentence does not start with a small letter: "etc. and so on".
            if c == '.' && (is_shortened(&text[start..at]) || rest.trim_start().chars().next().is_some_and(char::is_lowercase)) {
                continue;
            }
        }
        push(text, start..end, &mut found);
        start = end;
    }
    push(text, start..text.len(), &mut found);
    found
}

/// Adds a sentence, in parts when it is a long one. What has no letter and no digit is not said.
fn push(text: &str, range: Range<usize>, found: &mut Vec<Range<usize>>) {
    let part = &text[range.clone()];
    let mut start = range.start + (part.len() - part.trim_start().len());
    let end = range.start + part.trim_end().len();
    while start < end {
        let mut stop = end;
        if end - start > LONGEST {
            let mut limit = start + LONGEST;
            while !text.is_char_boundary(limit) {
                limit -= 1;
            }
            let head = &text[start..limit];
            let after = |signs: &[char]| head.rfind(signs).map(|at| at + head[at..].chars().next().map_or(1, char::len_utf8));
            let cut = after(&[',', ';', ':', '，', '、', '；', '：', '—'])
                .filter(|at| *at > LONGEST / 3)
                .or_else(|| after(&[' ', '\n']).filter(|at| *at > LONGEST / 3))
                .unwrap_or(head.len());
            stop = start + cut;
        }
        if text[start..stop].chars().any(char::is_alphanumeric) {
            found.push(start..start + text[start..stop].trim_end().len());
        }
        start = stop + (text[stop..end].len() - text[stop..end].trim_start().len());
    }
}

fn is_dense(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// A sentence as it is said: on one line, with the words put together that a line break divided.
pub fn spoken(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut broken = false;
    let mut spaced = false;
    for c in text.chars() {
        match c {
            '\n' | '\r' => {
                broken = true;
                spaced = true;
            }
            '\u{00AD}' | '\u{FFFE}' | '\u{0002}' => {
                // PDFium's sign for a hyphen at the end of a line.
                if !out.ends_with('-') {
                    out.push('-');
                }
            }
            c if c.is_whitespace() || c.is_control() => spaced = true,
            c => {
                if spaced && !out.is_empty() {
                    if broken && out.ends_with('-') && c.is_lowercase() {
                        out.pop();
                    } else if !(broken && is_dense(c) && out.chars().next_back().is_some_and(is_dense)) {
                        out.push(' ');
                    }
                }
                (broken, spaced) = (false, false);
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(text: &str) -> Vec<&str> {
        sentences(text).into_iter().map(|range| &text[range]).collect()
    }

    #[test]
    fn a_text_is_cut_into_sentences() {
        assert_eq!(cut("One. Two! “Three?” Four"), ["One.", "Two!", "“Three?”", "Four"]);
        assert_eq!(cut("Dr. Smith met D. Knuth, e.g. in 3.5 hours. Then he left."), ["Dr. Smith met D. Knuth, e.g. in 3.5 hours.", "Then he left."]);
        assert_eq!(cut("他说：“走吧。”我们走了！然后呢……没有了。"), ["他说：“走吧。”", "我们走了！", "然后呢……", "没有了。"]);
        assert_eq!(cut("A heading\n\nThe text\ngoes on."), ["A heading", "The text\ngoes on."]);
        assert_eq!(cut(" * * * \n\n"), Vec::<&str>::new());
    }

    #[test]
    fn a_long_sentence_is_said_in_parts() {
        let text = "word, ".repeat(300);
        let parts = cut(&text);
        assert!(parts.len() > 3 && parts.iter().all(|part| part.len() <= LONGEST && part.ends_with(',')));
        let dense = "字".repeat(500);
        assert_eq!(cut(&dense).concat(), dense);
    }

    #[test]
    fn lines_are_put_together() {
        assert_eq!(spoken("exam-\r\nple of\r\n a line"), "example of a line");
        assert_eq!(spoken("exam\u{FFFE}\nple"), "example");
        assert_eq!(spoken("中文\n换行 English\ntext"), "中文换行 English text");
        assert_eq!(spoken("well-known  Jean-\nPaul"), "well-known Jean- Paul");
    }
}
