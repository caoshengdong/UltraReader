//! Books in Simplified or Traditional Chinese characters, whichever they were written in.
//!
//! Every character becomes one character, so that a place in the text stays the same place.

use std::collections::HashMap;
use std::sync::LazyLock;

use ultra_book_model::Book;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Simplified,
    Traditional,
}

/// What becomes of characters, and of words whose characters would become others alone: 后 is 後, but not in 皇后.
#[derive(Default)]
struct Table {
    characters: HashMap<char, char>,
    /// By their first character, the longest first.
    words: HashMap<char, Vec<(Vec<char>, Vec<char>)>>,
}

static TABLES: LazyLock<[Table; 2]> = LazyLock::new(|| {
    let text = include_str!("chinese.txt");
    ["[simplified]", "[traditional]"].map(|name| {
        let mut table = Table::default();
        let mut lines = text.lines().skip_while(|line| *line != name).skip(1);
        let (from, to) = (lines.next().unwrap_or_default(), lines.next().unwrap_or_default());
        table.characters = from.chars().zip(to.chars()).collect();
        for entry in lines.next().unwrap_or_default().split(' ') {
            let both: Vec<char> = entry.chars().collect();
            let (from, to) = both.split_at(both.len() / 2);
            if let Some(first) = from.first() {
                table.words.entry(*first).or_default().push((from.to_vec(), to.to_vec()));
            }
        }
        for words in table.words.values_mut() {
            words.sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
        }
        table
    })
});

/// A text in the other characters. It has as many of them, and as many bytes.
pub fn convert_text(text: &str, script: Script) -> String {
    if text.is_ascii() {
        return text.to_owned();
    }
    let table = &TABLES[script as usize];
    let text: Vec<char> = text.chars().collect();
    let mut result = String::with_capacity(text.len() * 3);
    let mut at = 0;
    while let Some(letter) = text.get(at) {
        let word = table.words.get(letter).and_then(|words| words.iter().find(|(from, _)| text[at..].starts_with(from)));
        if let Some((from, to)) = word {
            result.extend(to);
            at += from.len();
        } else {
            result.push(*table.characters.get(letter).unwrap_or(letter));
            at += 1;
        }
    }
    result
}

/// The book in the other characters. Its pictures are shared.
pub fn convert(book: &Book, script: Script) -> Book {
    let mut book = book.clone();
    let turn = |text: &mut String| *text = convert_text(text, script);
    turn(&mut book.title);
    turn(&mut book.author);
    book.outline.iter_mut().for_each(|entry| turn(&mut entry.title));
    for block in book.sections.iter_mut().flat_map(|section| &mut section.blocks) {
        turn(&mut block.marker);
        block.spans.iter_mut().for_each(|span| turn(&mut span.text));
    }
    book
}

/// Whether a book is Chinese: it says so, or it says nothing of use and its text looks like it. Japanese and
/// Korean use some of the same characters, which must stay as they are.
pub fn is_chinese(book: &Book) -> bool {
    const LOOKED_AT: usize = 4000;
    let language = book.language.to_ascii_lowercase();
    if language.starts_with("zh") || language.starts_with("yue") {
        return true;
    }
    if language.starts_with("ja") || language.starts_with("ko") {
        return false;
    }
    let (mut han, mut other, mut foreign) = (0, 0, 0);
    let blocks = book.sections.iter().flat_map(|section| &section.blocks);
    for letter in blocks.flat_map(|block| &block.spans).flat_map(|span| span.text.chars()).filter(|letter| letter.is_alphabetic()).take(LOOKED_AT) {
        match letter {
            '\u{3400}'..='\u{9fff}' | '\u{20000}'..='\u{3ffff}' => han += 1,
            '\u{3040}'..='\u{30ff}' | '\u{1100}'..='\u{11ff}' | '\u{ac00}'..='\u{d7af}' => foreign += 1,
            _ => other += 1,
        }
    }
    han > 0 && foreign * 20 < han && other < han * 4
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultra_book_model::{Block, Section};

    #[test]
    fn words_decide_what_a_character_becomes() {
        let to = |text| convert_text(text, Script::Traditional);
        assert_eq!(to("皇后在后面，头发发现了。"), "皇后在後面，頭髮發現了。");
        assert_eq!(to("干净的树干 abc"), "乾淨的樹幹 abc");
        assert_eq!(to("三只猫只有一颗心脏"), "三隻貓只有一顆心臟");
        let back = |text| convert_text(text, Script::Simplified);
        assert_eq!(back("頭髮發現，乾淨的樹幹；乾坤。"), "头发发现，干净的树干；乾坤。");
        assert_eq!(back(""), "");
        // A place in the text is a number of bytes.
        for table in TABLES.iter() {
            assert!(table.characters.len() > 2500 && table.words.len() > 300);
            assert!(table.characters.iter().all(|(from, to)| from.len_utf8() == to.len_utf8()));
            assert!(table.words.values().flatten().all(|(from, to)| from.len() == to.len()));
        }
    }

    #[test]
    fn a_book_is_turned_and_told_from_a_japanese_one() {
        let book = |language: &str, text: &str| Book {
            language: language.into(),
            ..Book::of_text("后面", vec![Section { name: String::new(), blocks: vec![Block::paragraph(text)] }])
        };
        let turned = convert(&book("zh", "说了一句话"), Script::Traditional);
        assert_eq!((turned.title.as_str(), turned.sections[0].blocks[0].plain_text().as_str()), ("後面", "說了一句話"));
        assert!(is_chinese(&book("zh-Hant", "")) && is_chinese(&book("", "这是一本没有写明语言的书。")) && is_chinese(&book("en", "这是一本写错语言的书。")));
        assert!(!is_chinese(&book("", "これは日本語の本です。")) && !is_chinese(&book("ja", "日本国憲法")) && !is_chinese(&book("en", "An English book about 道.")));
    }
}
