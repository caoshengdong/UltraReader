//! The text of a book in parts a model can be asked about, and finding words in it whatever their
//! spaces, punctuation and case.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{Spot, hash};

/// A paragraph, or what is like one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Passage {
    pub spot: Spot,
    /// Where it starts in its paragraph, in bytes and in characters: some books have a whole
    /// chapter in one, which is cut.
    pub start: (u32, u32),
    pub text: String,
}

/// Paragraphs of more tokens than this are cut.
const LONG: usize = 1200;
/// In pieces of at least this many.
const ENOUGH: usize = 400;

impl Passage {
    /// Cuts a very long one after its sentences.
    fn split(self) -> Vec<Self> {
        if size(&self.text) <= LONG {
            return vec![self];
        }
        let mut found = Vec::new();
        let (mut start, mut letters) = ((0usize, 0u32), 0u32);
        let (mut east, mut other) = (0usize, 0usize);
        let mut ended = false;
        for (at, c) in self.text.char_indices() {
            let is_end = matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | '…' | '．' | '\n' | '।' | '؟');
            // What closes a quotation still belongs to its sentence.
            let goes_on = is_end || c.is_whitespace() || matches!(c, '”' | '’' | '"' | '\'' | '」' | '』' | '）' | ')' | '»');
            let so_far = east + other / 4;
            if (ended && !goes_on && so_far >= ENOUGH) || so_far >= LONG {
                found.push((start, at));
                start = (at, letters);
                (east, other) = (0, 0);
            }
            if is_end { ended = true } else if !goes_on { ended = false }
            if is_east(c) { east += 1 } else { other += 1 }
            letters += 1;
        }
        found.push((start, self.text.len()));
        found.into_iter().map(|((from, letters), to)| Self {
            spot: self.spot, start: (self.start.0 + from as u32, self.start.1 + letters), text: self.text[from..to].to_owned(),
        }).collect()
    }

    /// The bytes of the paragraph that some bytes of this are.
    pub fn whole(&self, (from, to): (u32, u32)) -> (u32, u32) {
        (self.start.0 + from, self.start.0 + to)
    }
}

/// A chapter, or a piece of a long one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    pub title: String,
    /// Which piece of its chapter this is, from 1, and of how many.
    pub piece: (u32, u32),
    pub passages: Vec<Passage>,
}

/// What is told of a part without its text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartAbout {
    pub title: String,
    pub piece: (u32, u32),
    /// About how many tokens its text is.
    pub size: u32,
    /// Of its text: another one means that the text changed.
    pub hash: String,
}

impl Part {
    /// The passage that has some bytes of a paragraph, and those words.
    pub fn words(&self, spot: Spot, from: u32, to: u32) -> Option<(&Passage, &str)> {
        self.passages.iter().filter(|passage| passage.spot == spot).find_map(|passage| {
            let within = |at: u32| Some(at.checked_sub(passage.start.0)? as usize);
            Some((passage, passage.text.get(within(from)?..within(to)?)?))
        })
    }

    pub fn about(&self) -> PartAbout {
        let text: String = self.passages.iter().flat_map(|passage| [passage.text.as_str(), "\n"]).collect();
        PartAbout { title: self.title.clone(), piece: self.piece, size: size(&text) as u32, hash: format!("{:016x}", hash(&text)) }
    }
}

/// Characters that stand close together, without spaces between the words.
fn is_east(c: char) -> bool {
    matches!(u32::from(c), 0x0E00..=0x0EFF | 0x1000..=0x109F | 0x1780..=0x17FF | 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

/// About how many tokens a text is. Good enough to cut by and to tell a price of.
pub fn size(text: &str) -> usize {
    let (mut east, mut other) = (0usize, 0usize);
    for c in text.chars() {
        if is_east(c) { east += 1 } else { other += 1 }
    }
    east + other.div_ceil(4)
}

/// Leaves out what Project Gutenberg writes before and after a book: it is not the book, and
/// to have it read costs as much as a chapter. Passages keep their numbers.
fn without_notices(passages: &mut Vec<Passage>) {
    let find = |passages: &[Passage], start: &str| passages.iter().position(|passage| {
        let text = passage.text.trim_start().trim_start_matches(['*', ' ']).to_uppercase();
        text.starts_with(start) && text.contains("PROJECT GUTENBERG")
    });
    if let Some(end) = find(passages, "END OF TH") {
        passages.truncate(end);
    }
    if let Some(start) = find(passages, "START OF TH") {
        passages[..=start].iter_mut().for_each(|passage| passage.text.clear());
    }
}

/// Cuts a book in parts of at most about `most` tokens. `chapters` tells with which passage each
/// chapter starts, in order. Short chapters go with the next, under both names; one that is nearly
/// empty (a cover, a dedication) leaves no name.
pub fn parts(mut passages: Vec<Passage>, chapters: &[(usize, String)], most: usize) -> Vec<Part> {
    without_notices(&mut passages);
    let mut starts: Vec<(usize, &str)> = Vec::new();
    for (at, title) in chapters.iter().filter(|(at, _)| *at == 0 || *at < passages.len()) {
        let at = *at;
        match starts.last_mut() {
            // Of several at one place the last is the innermost, but the first is the chapter.
            Some((last, _)) if *last == at => {}
            Some((last, _)) if *last > at => {}
            _ => starts.push((at, title)),
        }
    }
    if starts.first().is_none_or(|(at, _)| *at > 0) {
        starts.insert(0, (0, ""));
    }
    let least = most / 20;
    let empty = least / 6;
    let mut rest = passages.into_iter();
    let mut taken = 0;
    // What was too little for a part.
    let mut before: Vec<Passage> = Vec::new();
    let mut first = "";
    let mut parts: Vec<Part> = Vec::new();
    for (index, (at, title)) in starts.iter().enumerate() {
        let end = starts.get(index + 1).map(|(at, _)| *at);
        let own: Vec<Passage> = match end {
            Some(end) => rest.by_ref().take(end - at).collect(),
            None => rest.by_ref().collect(),
        };
        taken += own.len();
        debug_assert!(end.is_none_or(|end| end == taken));
        let own_size: usize = own.iter().map(|passage| size(&passage.text)).sum();
        let mut all = std::mem::take(&mut before);
        all.extend(own.into_iter().filter(|passage| !passage.text.trim().is_empty()).flat_map(Passage::split));
        let total: usize = all.iter().map(|passage| size(&passage.text)).sum();
        if total < least && end.is_some() {
            before = all;
            if first.is_empty() && own_size >= empty {
                first = title;
            }
            continue;
        }
        if all.is_empty() {
            continue;
        }
        let first = std::mem::take(&mut first);
        let title = if first.is_empty() || first == *title { (*title).to_owned() } else if title.is_empty() { first.to_owned() } else { format!("{first} – {title}") };
        parts.extend(pieces(&title, all, total, most));
    }
    parts
}

fn pieces(title: &str, passages: Vec<Passage>, total: usize, most: usize) -> Vec<Part> {
    let count = total.div_ceil(most.max(1)).max(1);
    // As equal as the passages allow, not one long piece and a rest.
    let goal = total.div_ceil(count);
    let mut pieces: Vec<Vec<Passage>> = vec![Vec::new()];
    let mut so_far = 0;
    for passage in passages {
        let own = size(&passage.text);
        if so_far > 0 && so_far + own / 2 > goal && pieces.len() < count {
            pieces.push(Vec::new());
            so_far = 0;
        }
        so_far += own;
        pieces.last_mut().expect("there is always one").push(passage);
    }
    let count = pieces.len() as u32;
    pieces.into_iter().enumerate()
        .map(|(index, passages)| Part { title: title.to_owned(), piece: (index as u32 + 1, count), passages }).collect()
}

/// The letters and digits of a text as they are compared: in lower case, wide ones as narrow ones,
/// without anything between them.
#[derive(Clone, Debug, Default)]
pub struct Letters {
    pub all: Vec<char>,
    /// Where each is in the text, in bytes, and where the next one after it starts.
    at: Vec<(u32, u32)>,
    /// Whether a word starts and ends with it.
    edges: Vec<(bool, bool)>,
}

fn narrow(c: char) -> char {
    match u32::from(c) {
        wide @ 0xFF01..=0xFF5E => char::from_u32(wide - 0xFEE0).unwrap_or(c),
        _ => c,
    }
}

impl Letters {
    pub fn of(text: &str) -> Self {
        let mut letters = Self::default();
        // Whether the character before is a letter that this one would go on with.
        let mut inside = false;
        for (at, c) in text.char_indices() {
            let c_narrow = narrow(c);
            if !c_narrow.is_alphanumeric() {
                if inside && let Some(last) = letters.edges.last_mut() {
                    last.1 = true;
                }
                inside = false;
                continue;
            }
            let east = is_east(c_narrow);
            if (east || !inside) && let Some(last) = letters.edges.last_mut() {
                last.1 = true;
            }
            let end = (at + c.len_utf8()) as u32;
            let starts = east || !inside;
            for lower in c_narrow.to_lowercase() {
                letters.all.push(lower);
                letters.at.push((at as u32, end));
                letters.edges.push((starts, east));
            }
            inside = !east;
        }
        if let Some(last) = letters.edges.last_mut() {
            last.1 = true;
        }
        letters
    }

    /// The bytes of the text some letters are.
    fn bytes(&self, from: usize, count: usize) -> (u32, u32) {
        (self.at[from].0, self.at[from + count - 1].1)
    }

    fn is_word(&self, from: usize, count: usize) -> bool {
        self.edges[from].0 && self.edges[from + count - 1].1
    }
}

/// A name as it is compared.
pub fn folded(name: &str) -> String {
    Letters::of(name).all.into_iter().collect()
}

/// Whether a name says enough to be looked for in a whole book: `羽` and `He` do not.
pub fn is_telling(folded: &str) -> bool {
    let mut letters = folded.chars();
    match (letters.next(), letters.next(), letters.next()) {
        (Some(first), Some(_), None) => is_east(first),
        (Some(_), Some(_), Some(_)) => true,
        _ => false,
    }
}

/// The bytes of a text where a quotation stands, or where most of it does.
pub fn find_quote(text: &str, quote: &str) -> Option<(u32, u32)> {
    let (text, quote) = (Letters::of(text), Letters::of(quote).all);
    if quote.is_empty() || text.all.is_empty() {
        return None;
    }
    if let Some(at) = text.all.windows(quote.len()).position(|part| part == quote) {
        return Some(text.bytes(at, quote.len()));
    }
    // Models leave words out and mend others. The longest run they kept tells the place.
    let (at, count) = longest_run(&text.all, &quote);
    (count >= 5 && count * 100 >= quote.len() * 55).then(|| text.bytes(at, count))
}

/// The longest run of letters two texts share: where it starts in the first, and its length.
fn longest_run(text: &[char], other: &[char]) -> (usize, usize) {
    let mut best = (0, 0);
    let mut row = vec![0usize; other.len() + 1];
    for (at, c) in text.iter().enumerate() {
        for index in (0..other.len()).rev() {
            row[index + 1] = if other[index] == *c { row[index] + 1 } else { 0 };
            if row[index + 1] > best.1 {
                best = (at + 1 - row[index + 1], row[index + 1]);
            }
        }
    }
    best
}

/// Finds many names at once. Where one is a part of another (`武王` in `周武王`) the longer is found.
#[derive(Default)]
pub struct Names {
    /// By its first letter: the names and who they are, the longest first.
    names: HashMap<char, Vec<(Vec<char>, usize)>>,
}

impl Names {
    pub fn new(names: impl IntoIterator<Item = (String, usize)>) -> Self {
        let mut found: HashMap<char, Vec<(Vec<char>, usize)>> = HashMap::new();
        for (name, who) in names {
            let letters: Vec<char> = name.chars().collect();
            if let Some(first) = letters.first() {
                found.entry(*first).or_default().push((letters, who));
            }
        }
        for same in found.values_mut() {
            same.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        }
        Self { names: found }
    }

    /// Calls `found` with who is named and the bytes of the name, from the start to the end.
    pub fn each(&self, text: &str, mut found: impl FnMut(usize, u32, u32)) {
        let letters = Letters::of(text);
        let mut at = 0;
        while at < letters.all.len() {
            let here = self.names.get(&letters.all[at]).into_iter().flatten()
                .find(|(name, _)| letters.all[at..].starts_with(name) && letters.is_word(at, name.len()));
            match here {
                Some((name, who)) => {
                    let (from, to) = letters.bytes(at, name.len());
                    found(*who, from, to);
                    at += name.len();
                }
                None => at += 1,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passages(texts: &[&str]) -> Vec<Passage> {
        texts.iter().enumerate().map(|(index, text)| Passage { spot: Spot(0, index as u32), text: (*text).to_owned(), ..Passage::default() }).collect()
    }

    #[test]
    fn notices_around_a_book_are_not_read() {
        let texts = ["The Project Gutenberg eBook of Emma", "*** START OF THE PROJECT GUTENBERG EBOOK EMMA ***", "Chapter I", "Emma Woodhouse was handsome.", "Chapter II", "Mr. Weston was a native of Highbury.",
            "*** END OF THE PROJECT GUTENBERG EBOOK EMMA ***", "THE FULL PROJECT GUTENBERG LICENSE", "Please read this before you distribute."];
        let passages: Vec<Passage> = texts.iter().enumerate().map(|(block, text)| Passage { spot: Spot(0, block as u32), text: (*text).into(), ..Passage::default() }).collect();
        let chapters = [(2, "Chapter I".to_owned()), (4, "Chapter II".to_owned()), (7, "LICENSE".to_owned())];
        let cut = parts(passages.clone(), &chapters, 20);
        assert_eq!(cut.iter().map(|part| part.title.as_str()).collect::<Vec<_>>(), ["Chapter I", "Chapter II"]);
        assert_eq!((cut[0].passages[0].spot, cut[1].passages.last().unwrap().spot), (Spot(0, 2), Spot(0, 5)));
        // A book that only tells of it is whole.
        let told = vec![Passage { text: "At the end of the day Project Gutenberg was founded.".into(), ..Passage::default() }];
        assert_eq!(parts(told, &[], 100)[0].passages.len(), 1);
    }

    #[test]
    fn a_book_is_cut_at_its_chapters() {
        let long = "项羽乃悉引兵渡河，皆沉船，破釜甑，烧庐舍。".repeat(10);
        let texts = ["献词", &long, &long, "中间", &long];
        let parts = parts(passages(&texts), &[(0, "献词".into()), (1, "第一章".into()), (3, "第二章".into()), (3, "第一节".into())], 2000);
        let told: Vec<(&str, usize)> = parts.iter().map(|part| (part.title.as_str(), part.passages.len())).collect();
        assert_eq!(told, [("第一章", 3), ("第二章", 2)]);
        assert_eq!(parts[0].piece, (1, 1));
    }

    #[test]
    fn a_long_chapter_is_cut_in_pieces_of_one_size() {
        let text = "One two three four five six seven eight nine ten.".to_owned();
        let texts: Vec<&str> = std::iter::repeat_n(text.as_str(), 100).collect();
        let parts = parts(passages(&texts), &[(0, "Only".into())], 500);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts.iter().map(|part| part.passages.len()).sum::<usize>(), 100);
        assert!(parts.iter().all(|part| (30..=37).contains(&part.passages.len())), "{:?}", parts.iter().map(|part| part.passages.len()).collect::<Vec<_>>());
        assert_eq!(parts[2].piece, (3, 3));
    }

    #[test]
    fn a_chapter_in_one_paragraph_is_cut_after_its_sentences() {
        let text = "项王曰：“吾为若德。”乃自刎而死。".repeat(1200);
        let parts = parts(vec![Passage { text: text.clone(), ..Passage::default() }], &[], 7000);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts.iter().flat_map(|part| &part.passages).map(|passage| passage.text.as_str()).collect::<String>(), text);
        for passage in parts.iter().flat_map(|part| &part.passages) {
            assert!(size(&passage.text) < 500 && passage.text.ends_with(['”', '。']));
            assert_eq!(text[..passage.start.0 as usize].chars().count(), passage.start.1 as usize);
        }
        let last = parts[2].passages.last().unwrap();
        let (from, to) = last.whole(find_quote(&last.text, "吾为若德").unwrap());
        assert_eq!(&text[from as usize..to as usize], "吾为若德");
        assert_eq!(parts[2].words(Spot(0, 0), from, to).map(|(_, words)| words), Some("吾为若德"));
        assert_eq!(parts[0].words(Spot(0, 0), from, to), None);
        // One without any sentence, too.
        assert!(super::parts(vec![Passage { text: "字".repeat(9000), ..Passage::default() }], &[], 7000).len() == 2);
    }

    #[test]
    fn short_chapters_keep_their_names() {
        let passage = |at: u32, letters: usize| Passage { spot: Spot(at, 0), text: "字".repeat(letters), ..Passage::default() };
        let names = |sizes: &[usize]| {
            let passages = sizes.iter().enumerate().map(|(at, letters)| passage(at as u32, *letters)).collect();
            let chapters: Vec<_> = (0..sizes.len()).map(|at| (at, format!("第{at}章"))).collect();
            parts(passages, &chapters, 2000).into_iter().map(|part| part.title).collect::<Vec<_>>()
        };
        assert_eq!(names(&[60, 200, 300]), ["第0章 – 第1章", "第2章"]);
        // A page with a dedication is no chapter to be told of.
        assert_eq!(names(&[5, 200, 300]), ["第1章", "第2章"]);
        assert_eq!(names(&[60, 5, 60, 50]), ["第0章 – 第2章", "第3章"]);
    }

    #[test]
    fn a_book_without_chapters_is_one() {
        assert_eq!(parts(passages(&["a b c"]), &[], 100).len(), 1);
        assert!(parts(passages(&["", " "]), &[], 100).is_empty());
        assert!(parts(Vec::new(), &[(4, "x".into())], 100).is_empty());
    }

    #[test]
    fn quotations_are_found_whatever_is_between_their_letters() {
        let text = "“项王军壁垓下，兵少食尽”，汉军及诸侯兵围之数重。";
        let found = |quote| find_quote(text, quote).map(|(from, to)| &text[from as usize..to as usize]);
        assert_eq!(found("项王军壁垓下, 兵少食尽"), Some("项王军壁垓下，兵少食尽"));
        // One word was changed at the end.
        assert_eq!(found("汉军及诸侯兵围之三重"), Some("汉军及诸侯兵围之"));
        assert_eq!(found("四面皆楚歌"), None);
        assert_eq!(found("，。"), None);
        let text = "Mr. Darcy  soon drew the attention\nof the room by his fine, tall person";
        assert_eq!(find_quote(text, "drew the attention of the room").map(|(from, to)| &text[from as usize..to as usize]),
            Some("drew the attention\nof the room"));
    }

    #[test]
    fn the_longest_name_is_found_and_only_whole_words() {
        let names = Names::new([("武王".to_owned(), 0), ("周武王".to_owned(), 1), (folded("Ann"), 2), (folded("Jane Bennet"), 3)]);
        let who = |text: &str| {
            let mut found = Vec::new();
            names.each(text, |who, from, to| found.push((who, text[from as usize..to as usize].to_owned())));
            found
        };
        assert_eq!(who("周武王伐纣，武王至"), [(1, "周武王".to_owned()), (0, "武王".to_owned())]);
        assert_eq!(who("Annual ann; Jane  Bennet’s Joann"), [(2, "ann".to_owned()), (3, "Jane  Bennet".to_owned())]);
    }

    #[test]
    fn only_telling_names_are_looked_for_everywhere() {
        assert!(is_telling("项羽") && is_telling("ann"));
        assert!(!is_telling("羽") && !is_telling("he") && !is_telling(""));
    }
}
