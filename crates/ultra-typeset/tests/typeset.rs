//! The typesetter on books built in code.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ultra_typeset::model::{Align, Block, BlockKind, Book, Kind, NoPictures, OutlineEntry, Section, Span, Target};
use ultra_typeset::{Colors, Family, Link, Place, Rect, Settings, Typeset, font_families};

#[allow(dead_code)]
#[path = "../examples/books/mod.rs"]
mod books;

fn later() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

fn typeset(book: Book) -> Typeset {
    Typeset::new(Arc::new(book), Settings::default())
}

fn one_section(blocks: Vec<Block>) -> Book {
    Book::of_text("test", vec![Section { name: "s".into(), blocks }])
}

/// Whether the system has a font for Chinese: without one the tests on Chinese lines say
/// so and pass.
fn has_chinese() -> bool {
    let found = font_families(Family::Serif).iter().any(|(what, name)| *what == "simplified chinese" && name != "(none)");
    if !found {
        println!("note: no Chinese font on this system, the Chinese part of this test is skipped");
    }
    found
}

/// The text without white space and soft hyphens: what must be on the pages, in order.
fn squeezed(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace() && *c != '\u{AD}' && *c != '\u{3000}').collect()
}

fn book_text(book: &Book) -> String {
    book.sections.iter().flat_map(|section| &section.blocks).map(|block| block.plain_text()).collect::<Vec<_>>().join("\n")
}

fn pages_text(pages: &Typeset) -> String {
    (0..pages.page_count()).map(|page| pages.page_text(page)).collect::<Vec<_>>().join("\n")
}

const ENGLISH: &str = "The compositor of metal type worked with a stick held in the left hand, adding letters with the right and feeling, rather than seeing, when the line was nearly full. Thin slips of brass and lead went between the words until the line stood tight against the end of the stick. The whole art was in those slips: which spaces took them, and how many, and whether the line above had been set loose or tight, so that no two neighbours looked like strangers.";
const CHINESE: &str = "他今年六十七岁，在这座山上住了四十年。年轻的时候，他是镇上印刷厂的排字工，每天站在字架前，左手托着手盘，右手从几千个铅字里一个一个地拣。那时候讲究“齐、匀、正”：行要齐，字距要匀，版心要正。师傅常说：“字是给人看的，不是给人数的；排得好，读的人就忘了字，只记得话。”这句话他记了一辈子。";

fn inside_text_area(pages: &Typeset, what: &str) {
    let settings = pages.settings();
    let (left, right) = (settings.margin / settings.page_width, 1.0 - settings.margin / settings.page_width);
    let (top, bottom) = (settings.margin / settings.page_height, 1.0 - settings.margin / settings.page_height);
    let mut seen = 0;
    for page in 0..pages.page_count() {
        let Some(selection) = pages.select(page, (0.0, 0.0), (1.0, 1.0), false) else { continue };
        for rect in &selection.rects {
            seen += 1;
            assert!(rect.width > 0.0 && rect.height > 0.0, "{what}: an empty rectangle {rect:?}");
            assert!(rect.x >= left - 1e-4 && rect.x + rect.width <= right + 1e-4, "{what}: page {page}: {rect:?} leaves {left}..{right}");
            assert!(rect.y >= top - 1e-4 && rect.y + rect.height <= bottom + 1e-4, "{what}: page {page}: {rect:?} leaves {top}..{bottom}");
        }
    }
    assert!(seen > 0, "{what}: nothing on the pages");
}

#[test]
fn every_character_is_on_the_pages_once_and_in_order() {
    for book in [books::sample(), books::novel(40_000, false), books::novel(40_000, true)] {
        let expected = squeezed(&book_text(&book));
        for settings in [Settings::default(), Settings { font_size: 17.0, justify: false, family: Family::Sans, ..Settings::default() }] {
            let pages = Typeset::new(Arc::new(book.clone()), settings);
            let found = squeezed(&pages_text(&pages));
            assert_eq!(found.chars().count(), expected.chars().count(), "{}", book.title);
            assert!(found == expected, "the text of the pages of {} is not the text of the book", book.title);
        }
    }
}

#[test]
fn white_space_at_line_ends_is_kept_as_it_is_in_the_book() {
    let pages = typeset(one_section(vec![Block::paragraph(ENGLISH), Block::paragraph(CHINESE)]));
    assert_eq!(pages.page_count(), 1);
    assert_eq!(pages.page_text(0), format!("{ENGLISH}\n{CHINESE}"));
}

#[test]
fn larger_type_gives_more_pages() {
    let book = Arc::new(books::novel(30_000, false));
    let small = Typeset::new(book.clone(), Settings::default());
    let large = Typeset::new(book.clone(), Settings { font_size: 16.0, ..Settings::default() });
    let narrow = Typeset::new(book, Settings { page_width: 300.0, ..Settings::default() });
    assert!(small.page_count() > 10);
    assert!(large.page_count() > small.page_count());
    assert!(narrow.page_count() > small.page_count());
}

#[test]
fn places_survive_a_new_layout() {
    let book = Arc::new(books::novel(30_000, false));
    let a = Typeset::new(book.clone(), Settings::default());
    let b = Typeset::new(book.clone(), Settings { font_size: 15.0, margin: 30.0, ..Settings::default() });
    for pages in [&a, &b] {
        let mut last = None;
        for page in 0..pages.page_count() {
            let place = pages.place(page);
            assert_eq!(pages.page_of(place), page);
            assert!(last < Some(place), "the places of the pages go up");
            last = Some(place);
        }
    }
    // What is at the top of a page of one layout is on the page the other layout says.
    for page in 0..a.page_count() {
        let place = a.place(page);
        let there = b.page_of(place);
        assert!(b.place(there) <= place);
        if there + 1 < b.page_count() {
            assert!(b.place(there + 1) > place);
        }
    }
    // A selection of one layout is the same text in the other.
    let page = a.page_count() / 2;
    let selection = a.select(page, (0.3, 0.3), (0.6, 0.5), false).expect("text in the middle of a page");
    assert!(selection.from < selection.to);
    assert!(selection.text.len() > 100);
    let same = a.rects_between(selection.from, selection.to);
    assert_eq!(same, vec![(page, selection.rects.clone())]);
    let moved = b.rects_between(selection.from, selection.to);
    assert!(!moved.is_empty());
    // The text between the two places of the book is the text of the selection.
    assert_eq!(selection.from.section, selection.to.section);
    let blocks = &book.sections[selection.from.section as usize].blocks;
    let mut expected = Vec::new();
    for index in selection.from.block..=selection.to.block {
        let text = blocks[index as usize].plain_text();
        let start = if index == selection.from.block { selection.from.offset as usize } else { 0 };
        let end = if index == selection.to.block { selection.to.offset as usize } else { text.len() };
        expected.push(text[start..end].to_string());
    }
    assert_eq!(expected.join("\n"), selection.text);
    // The same number of characters is covered: the rectangles of the other layout hold
    // the same text.
    let (first_page, first_rects) = &moved[0];
    assert_eq!(*first_page, b.page_of(selection.from));
    let top_left = first_rects[0];
    let again = b.place_at(*first_page, top_left.x + 0.001, top_left.y + top_left.height / 2.0).expect("text under the rectangle");
    assert_eq!(again, selection.from);
}

#[test]
fn a_place_at_a_point_is_the_character_there() {
    let pages = typeset(one_section(vec![Block::paragraph(ENGLISH)]));
    let (found, _) = pages.search("brass", 0, later());
    let rect = found[0].rects[0];
    let place = pages.place_at(0, rect.x + 0.001, rect.y + rect.height / 2.0).expect("a place");
    assert_eq!(place, Place { section: 0, block: 0, offset: ENGLISH.find("brass").expect("the word") as u32 });
    assert_eq!(found[0].from, place);
    assert_eq!(found[0].to.offset, place.offset + 5);
    assert_eq!(pages.rects_between(found[0].from, found[0].to), vec![(0, found[0].rects.clone())]);
}

fn lines_of(rects: &[Rect]) -> usize {
    let mut tops: Vec<i64> = rects.iter().map(|rect| (rect.y * 100_000.0) as i64).collect();
    tops.dedup();
    tops.len()
}

#[test]
fn search_finds_a_phrase_broken_over_two_lines() {
    let pages = typeset(one_section(vec![Block::paragraph(ENGLISH)]));
    let words: Vec<&str> = ENGLISH.split(' ').collect();
    let mut broken = 0;
    for start in 0..words.len() - 2 {
        let phrase = words[start..start + 3].join(" ");
        let (found, next) = pages.search(&phrase.to_uppercase(), 0, later());
        assert_eq!(next, pages.page_count());
        assert!(!found.is_empty(), "{phrase} is not found");
        let first = &found[0];
        assert_eq!(first.text.to_lowercase(), phrase.to_lowercase());
        assert!(!first.rects.is_empty());
        if lines_of(&first.rects) == 2 {
            broken += 1;
        }
    }
    assert!(broken >= 3, "the paragraph has lines, and phrases go over their ends");
}

#[test]
fn search_finds_a_phrase_broken_over_two_chinese_lines() {
    if !has_chinese() {
        return;
    }
    let pages = typeset(one_section(vec![Block::paragraph(CHINESE)]));
    let characters: Vec<char> = CHINESE.chars().collect();
    let mut broken = 0;
    for start in 0..characters.len() - 4 {
        let phrase: String = characters[start..start + 4].iter().collect();
        let (found, _) = pages.search(&phrase, 0, later());
        assert!(!found.is_empty(), "{phrase} is not found");
        assert_eq!(found[0].text, phrase);
        if lines_of(&found[0].rects) == 2 {
            broken += 1;
        }
    }
    assert!(broken >= 3, "the paragraph has lines, and phrases go over their ends");
}

#[test]
fn search_tells_where_and_what_is_around() {
    let book = Arc::new(books::novel(30_000, false));
    let pages = Typeset::new(book, Settings::default());
    let (all, next) = pages.search("Chapter 3", 0, later());
    assert_eq!(next, pages.page_count());
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].text, "Chapter 3");
    assert_eq!(pages.page_of(all[0].from), all[0].page);
    // With no time at all, a call still searches a page and says where to go on.
    let (_, next) = pages.search("the", 0, Instant::now() - Duration::from_secs(1));
    assert_eq!(next, 1);
    let (some, next) = pages.search("the", 5, Instant::now() - Duration::from_secs(1));
    assert_eq!(next, 6);
    assert!(some.iter().all(|found| found.page == 5));
    assert!(some.iter().any(|found| !found.before.is_empty() && !found.after.is_empty()));
    assert_eq!(pages.search("", 0, later()), (Vec::new(), pages.page_count()));
    assert_eq!(pages.search("no such words anywhere", 0, later()), (Vec::new(), pages.page_count()));
    // Soft hyphens in the book do not hide a word.
    let hyphened = typeset(one_section(vec![Block::paragraph("An extra\u{AD}ordinary circum\u{AD}stance.")]));
    assert_eq!(hyphened.search("extraordinary circumstance", 0, later()).0.len(), 1);
    assert_eq!(hyphened.page_text(0), "An extraordinary circumstance.");
}

#[test]
fn select_returns_the_word_under_a_point() {
    let pages = typeset(one_section(vec![Block::paragraph(ENGLISH), Block::paragraph("It isn\u{2019}t a well-known rule.")]));
    for word in ["compositor", "neighbours", "strangers", "isn\u{2019}t", "well", "known"] {
        let (found, _) = pages.search(word, 0, later());
        let rect = found[0].rects[0];
        let point = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        let selection = pages.select(0, point, point, true).expect("a word");
        assert_eq!(selection.text, word);
        assert_eq!(selection.rects.len(), 1);
        assert!((selection.rects[0].x - rect.x).abs() < 1e-4 && (selection.rects[0].width - rect.width).abs() < 1e-4);
        assert_eq!(pages.rects_between(selection.from, selection.to), vec![(0, selection.rects.clone())]);
    }
    // Nothing in the margin, and nothing below the text.
    assert!(pages.select(0, (0.01, 0.2), (0.01, 0.2), true).is_none());
    assert!(pages.select(0, (0.5, 0.95), (0.5, 0.95), true).is_none());
}

#[test]
fn select_returns_the_text_between_two_points_in_reading_order() {
    let pages = typeset(one_section(vec![Block::paragraph(ENGLISH), Block::paragraph(CHINESE)]));
    let whole = pages.select(0, (0.0, 0.0), (1.0, 1.0), false).expect("the page");
    assert_eq!(whole.text, pages.page_text(0));
    assert_eq!(whole.from, Place { section: 0, block: 0, offset: 0 });
    assert_eq!(whole.to, Place { section: 0, block: 1, offset: CHINESE.len() as u32 });
    let backwards = pages.select(0, (1.0, 1.0), (0.0, 0.0), false).expect("the page");
    assert_eq!(backwards, whole);
    assert_eq!(pages.rects_between(whole.from, whole.to), vec![(0, whole.rects.clone())]);
    // From the middle of a line to the middle of a later one.
    let (from, _) = pages.search("Thin slips", 0, later());
    let (to, _) = pages.search("strangers", 0, later());
    let (a, b) = (from[0].rects[0], to[0].rects[0]);
    let part = pages.select(0, (a.x, a.y + a.height / 2.0), (b.x + b.width, b.y + b.height / 2.0), false).expect("a part");
    assert!(part.text.starts_with("Thin slips of brass"));
    assert!(part.text.ends_with("looked like strangers"));
    assert!(lines_of(&part.rects) >= 3);
}

#[test]
fn a_link_answers_where_it_is_drawn() {
    let book = books::sample();
    let pages = typeset(book);
    let mut urls = 0;
    let mut places = 0;
    for page in 0..pages.page_count() {
        for (rect, link) in pages.links(page) {
            let found = pages.link(page, rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
            assert_eq!(found.as_ref(), Some(&link));
            match link {
                Link::Url(url) => {
                    assert!(url.starts_with("https://example.org/"));
                    urls += 1;
                }
                Link::Page { page: target, y } => {
                    // The note is in the last section, under its heading.
                    assert_eq!(target, pages.page_count() - 1);
                    assert!(y > 0.1 && y < 0.5);
                    places += 1;
                }
            }
            // Beside the link there is none.
            assert_eq!(pages.link(page, rect.x + rect.width / 2.0, rect.y - 0.04), None);
        }
    }
    assert!(urls >= 2, "the long address is on two lines");
    assert_eq!(places, 1);
    assert_eq!(pages.link(0, 0.5, 0.9), None);
}

#[test]
fn everything_lies_inside_the_text_area() {
    inside_text_area(&typeset(one_section(vec![Block::paragraph(ENGLISH); 12])), "English");
    if has_chinese() {
        inside_text_area(&typeset(one_section(vec![Block::paragraph(CHINESE); 12])), "Chinese");
        inside_text_area(&typeset(one_section(vec![Block::paragraph(format!("{CHINESE} The year 2026 and {ENGLISH}")); 4])), "mixed");
    }
    let word = "abcdefghij".repeat(40);
    inside_text_area(&typeset(one_section(vec![Block::paragraph(format!("A word of 400 letters: {word} and what follows it."))])), "a long word");
    let url = "https://example.org/a/rather/long/address/that-must-wrap/when-it-reaches-the-end-of-the-line/and-then-goes-on/for-quite-a-while?with=a&query=too";
    inside_text_area(&typeset(one_section(vec![Block::paragraph(format!("See {url} for more.")), Block::paragraph(url)])), "an address");
    inside_text_area(&typeset(books::sample()), "the sampler");
    for settings in [
        Settings { justify: false, ..Settings::default() },
        Settings { font_size: 24.0, page_width: 200.0, margin: 10.0, ..Settings::default() },
        Settings { family: Family::Sans, margin: 60.0, ..Settings::default() },
    ] {
        inside_text_area(&Typeset::new(Arc::new(books::sample()), settings), "the sampler in other settings");
    }
}

#[test]
fn a_long_word_is_broken_only_because_it_must_be() {
    let word = "abcdefghij".repeat(40);
    let pages = typeset(one_section(vec![Block::paragraph(format!("Before {word} after."))]));
    let selection = pages.select(0, (0.0, 0.0), (1.0, 1.0), false).expect("text");
    let lines = lines_of(&selection.rects);
    assert!((6..=9).contains(&lines), "{lines} lines");
    // Ordinary words are never broken: every line of a paragraph ends at a space.
    let pages = typeset(one_section(vec![Block::paragraph(ENGLISH)]));
    let selection = pages.select(0, (0.0, 0.0), (1.0, 1.0), false).expect("text");
    for rect in &selection.rects[..selection.rects.len() - 1] {
        let line = pages.select(0, (0.0, rect.y + rect.height / 2.0), (1.0, rect.y + rect.height / 2.0), false).expect("a line");
        let end = line.to.offset as usize;
        assert_eq!(&ENGLISH[end..end + 1], " ", "a line ends inside {:?}", &ENGLISH[end.saturating_sub(8)..end + 8]);
    }
}

#[test]
fn justified_lines_end_at_the_margin_and_the_last_one_does_not() {
    let pages = typeset(one_section(vec![Block::paragraph(ENGLISH)]));
    let selection = pages.select(0, (0.0, 0.0), (1.0, 1.0), false).expect("text");
    let right = 1.0 - 42.0 / 420.0;
    let count = selection.rects.len();
    assert!(count >= 6);
    for (index, rect) in selection.rects.iter().enumerate() {
        let end = rect.x + rect.width;
        if index + 1 == count {
            assert!(end < right - 0.05, "the last line is not stretched");
        } else {
            assert!((end - right).abs() < 2e-3, "line {index} ends at {end}, not at {right}");
        }
    }
    let ragged = Typeset::new(Arc::new(one_section(vec![Block::paragraph(ENGLISH)])), Settings { justify: false, ..Settings::default() });
    let selection = ragged.select(0, (0.0, 0.0), (1.0, 1.0), false).expect("text");
    assert!(selection.rects.iter().any(|rect| rect.x + rect.width < right - 0.01));
    // Centered and to the end.
    let centered = typeset(one_section(vec![
        Block { align: Align::Center, ..Block::paragraph("In the middle") },
        Block { align: Align::End, ..Block::paragraph("At the end") },
    ]));
    let selection = centered.select(0, (0.0, 0.0), (1.0, 1.0), false).expect("text");
    let middle = selection.rects[0];
    assert!((middle.x + middle.width / 2.0 - 0.5).abs() < 2e-3);
    let end = selection.rects[1];
    assert!((end.x + end.width - right).abs() < 2e-3);
}

#[test]
fn a_heading_is_never_the_last_line_of_a_page() {
    // Paragraphs of every length, so that headings come to stand at every height.
    let mut blocks = Vec::new();
    for index in 0..120 {
        blocks.push(Block::heading(1 + (index % 4) as u8, format!("Heading {index}")));
        let words = 20 + (index * 37) % 150;
        blocks.push(Block::paragraph(ENGLISH.split(' ').cycle().take(words).collect::<Vec<_>>().join(" ")));
    }
    let book = Arc::new(one_section(blocks));
    for settings in [Settings::default(), Settings { font_size: 14.0, ..Settings::default() }, Settings { page_height: 400.0, ..Settings::default() }] {
        let pages = Typeset::new(book.clone(), settings);
        assert!(pages.page_count() > 20);
        for page in 0..pages.page_count() {
            let last = pages.place_at(page, 0.5, 1.0).expect("text on every page");
            let block = &book.sections[0].blocks[last.block as usize];
            assert!(!matches!(block.kind, BlockKind::Heading(_)), "page {page} ends with the heading {:?}", block.plain_text());
        }
    }
}

#[test]
fn no_line_of_a_paragraph_is_alone_at_the_head_or_the_foot_of_a_page() {
    // Paragraphs of four lines and more, of every length.
    let blocks: Vec<Block> =
        (0..160).map(|index| Block::paragraph(ENGLISH.split(' ').cycle().skip(index).take(45 + (index * 29) % 140).collect::<Vec<_>>().join(" "))).collect();
    let book = Arc::new(one_section(blocks));
    for settings in [Settings::default(), Settings { font_size: 13.0, ..Settings::default() }, Settings { page_height: 500.0, justify: false, ..Settings::default() }] {
        let pages = Typeset::new(book.clone(), settings);
        assert!(pages.page_count() > 20);
        for page in 1..pages.page_count() {
            let first = pages.place(page);
            if first.offset == 0 {
                continue;
            }
            // The paragraph goes over the turn of the page: two lines of it at least are
            // on either side.
            let length = book.sections[0].blocks[first.block as usize].plain_text().len() as u32;
            let start = Place { offset: 0, ..first };
            let end = Place { offset: length, ..first };
            let before = pages.rects_between(start, first);
            let after = pages.rects_between(first, end);
            let (_, foot) = before.last().expect("the lines before the turn");
            let (_, head) = after.first().expect("the lines after the turn");
            assert!(lines_of(foot) >= 2 || before.len() > 1, "page {} ends with the first line of a paragraph", page - 1);
            assert!(lines_of(head) >= 2 || after.len() > 1, "page {page} starts with the last line of a paragraph");
        }
    }
}

#[test]
fn sections_and_page_breaks_start_pages() {
    let book = Book::of_text(
        "t",
        vec![
            Section { name: "a".into(), blocks: vec![Block::paragraph("One."), Block { kind: BlockKind::PageBreak, ..Block::default() }, Block::paragraph("Two.")] },
            Section { name: "b".into(), blocks: vec![] },
            Section { name: "c".into(), blocks: vec![Block::paragraph("Three.")] },
        ],
    );
    let pages = typeset(book);
    assert_eq!(pages.page_count(), 3);
    assert_eq!((pages.page_text(0), pages.page_text(1), pages.page_text(2)), ("One.".to_string(), "Two.".to_string(), "Three.".to_string()));
    assert_eq!(pages.place(1), Place { section: 0, block: 2, offset: 0 });
    assert_eq!(pages.page_of(Place { section: 1, block: 0, offset: 0 }), 1, "an empty section is where the text before it ends");
    assert_eq!(pages.page_of(Place { section: 2, block: 0, offset: 3 }), 2);
    assert_eq!(pages.page_of(Place { section: 9, block: 0, offset: 0 }), 2);
}

#[test]
fn the_outline_leads_to_pages() {
    let mut book = books::novel(30_000, false);
    let chapters = book.sections.len();
    book.sections[2].blocks[5].anchors.push("middle".into());
    book.outline = vec![
        OutlineEntry { title: "First".into(), depth: 0, section: 0, anchor: String::new() },
        OutlineEntry { title: "Third".into(), depth: 0, section: 2, anchor: String::new() },
        OutlineEntry { title: "In the third".into(), depth: 1, section: 2, anchor: "middle".into() },
        OutlineEntry { title: "No such name".into(), depth: 1, section: 2, anchor: "nowhere".into() },
        OutlineEntry { title: "Nowhere".into(), depth: 0, section: chapters + 3, anchor: String::new() },
    ];
    let pages = typeset(book);
    let outline = pages.outline();
    assert_eq!(outline.len(), 5);
    assert_eq!(outline[0].page, 0);
    assert_eq!(outline[1].page as usize, pages.page_of(Place { section: 2, block: 0, offset: 0 }));
    assert!(outline[1].page > 0);
    assert_eq!(outline[2].page as usize, pages.page_of(Place { section: 2, block: 5, offset: 0 }));
    assert!(outline[2].page >= outline[1].page);
    assert_eq!(outline[2].depth, 1);
    assert_eq!(outline[3].page, outline[1].page, "a name that is not there leads to the start of its section");
    assert_eq!(outline[4].page, -1);
    assert_eq!(outline[1].title, "Third");
}

fn pixel(bitmap: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let at = (y as usize * width as usize + x as usize) * 4;
    [bitmap[at], bitmap[at + 1], bitmap[at + 2], bitmap[at + 3]]
}

#[test]
fn render_draws_ink_inside_the_margins_only() {
    let pages = typeset(one_section(vec![Block::paragraph(ENGLISH); 14]));
    assert!(pages.page_count() >= 2);
    let colors = Colors { paper: [250, 244, 230], ink: [20, 20, 20], link: [0, 0, 200], dim_pictures: false };
    for (width, height) in [(840u32, 1190u32), (420, 595), (1260, 1785), (333, 777)] {
        let bitmap = pages.render(0, width, height, &colors);
        assert_eq!(bitmap.len(), (width * height * 4) as usize);
        // The margin, less a hair beside the text for letters that reach over their edge.
        let (across, down) = (width as f32 / 420.0, height as f32 / 595.0);
        let (left, right) = ((40.5 * across) as u32, width - (40.5 * across) as u32);
        let (top, bottom) = ((40.5 * down) as u32, height - (40.5 * down) as u32);
        let mut ink = 0usize;
        for y in 0..height {
            for x in 0..width {
                let [r, g, b, a] = pixel(&bitmap, width, x, y);
                assert_eq!(a, 255);
                if x < left || x >= right || y < top || y >= bottom {
                    assert_eq!([r, g, b], colors.paper, "{width}×{height}: the margin at {x},{y} is not paper");
                } else if (r as u32) < 100 {
                    ink += 1;
                }
            }
        }
        let area = ((right - left) * (bottom - top)) as usize;
        assert!(ink > area / 80 && ink < area / 3, "{width}×{height}: {ink} dark pixels of {area}");
    }
    // A page that is not there, and a bitmap of nothing.
    let none = pages.render(99, 40, 30, &colors);
    assert!(none.as_chunks::<4>().0.iter().all(|pixel| *pixel == [250, 244, 230, 255]));
    assert!(pages.render(0, 0, 100, &colors).is_empty());
}

#[test]
fn render_draws_the_same_page_the_same_way() {
    let pages = typeset(books::sample());
    for page in 0..pages.page_count() {
        let first = pages.render(page, 420, 595, &Colors::LIGHT);
        let again = pages.render(page, 420, 595, &Colors::LIGHT);
        assert!(first == again, "page {page} differs from one drawing to the next");
        let dark = pages.render(page, 420, 595, &Colors::DARK);
        assert_eq!(pixel(&dark, 420, 2, 2), [24, 24, 26, 255]);
        assert!(first != dark);
    }
}

#[test]
fn links_are_drawn_in_their_color_and_pictures_dimmed() {
    let pages = typeset(books::sample());
    let colors = Colors { paper: [255, 255, 255], ink: [0, 0, 0], link: [255, 0, 0], dim_pictures: false };
    // The page of the long address: another one may have no more than the number of a note.
    let address = |page: &usize| pages.links(*page).iter().any(|(_, target)| matches!(target, Link::Url(_)));
    let page = (0..pages.page_count()).find(address).expect("a page with an address");
    let bitmap = pages.render(page, 840, 1190, &colors);
    let red = bitmap.as_chunks::<4>().0.iter().filter(|pixel| pixel[0] > 200 && pixel[1] < 60 && pixel[2] < 60).count();
    assert!(red > 50, "{red} pixels in the color of links");
    // The landscape of the sampler: its sky is light, and less so when pictures are dimmed.
    let page = (0..pages.page_count()).find(|page| pages.page_text(*page).contains("Pictures interrupt")).expect("the page of the picture");
    let plain = pages.render(page, 420, 595, &colors);
    let dimmed = pages.render(page, 420, 595, &Colors { dim_pictures: true, ..colors });
    let sum = |bitmap: &[u8]| bitmap.iter().map(|byte| *byte as u64).sum::<u64>();
    assert!(sum(&dimmed) < sum(&plain));
    // Only the picture changes, wherever the font of this system puts it. Its sky is light and blue.
    let changed: Vec<_> = plain.as_chunks::<4>().0.iter().zip(dimmed.as_chunks::<4>().0).filter(|(a, b)| a != b).collect();
    assert!(changed.len() > 420 * 595 / 20, "{} pixels of the picture are dimmed", changed.len());
    let sky: Vec<_> = changed.iter().filter(|(plain, _)| plain[2] > 200 && plain[2] > plain[0]).collect();
    assert!(sky.len() > changed.len() / 10, "{} of {} pixels are sky", sky.len(), changed.len());
    // The edge of the picture is mixed with the paper around it.
    let dimmed_well = sky.iter().filter(|(plain, dim)| (dim[2] as f32 - plain[2] as f32 * 0.8).abs() < 4.0).count();
    assert!(dimmed_well > sky.len() * 9 / 10, "{dimmed_well} of {} pixels of the sky are dimmed by a fifth", sky.len());
}

#[test]
fn an_empty_book_has_one_page() {
    for book in [
        Book::of_text("", Vec::new()),
        Book::of_text("", vec![Section::default(), Section::default()]),
        one_section(vec![Block::default(), Block::paragraph(""), Block::heading(1, ""), Block { kind: BlockKind::Rule, ..Block::default() }]),
        one_section(vec![Block { kind: BlockKind::PageBreak, ..Block::default() }; 3]),
        Book { kind: Kind::Pictures, ..Book::of_text("", Vec::new()) },
    ] {
        let pages = typeset(book);
        assert_eq!(pages.page_count(), 1);
        assert_eq!(pages.page_size(0), (420.0, 595.0));
        assert_eq!(pages.page_text(0), "");
        assert_eq!(pages.render(0, 50, 70, &Colors::LIGHT).len(), 50 * 70 * 4);
        assert_eq!(pages.place(0), Place { section: 0, block: 0, offset: 0 });
        assert_eq!(pages.page_of(Place { section: 3, block: 2, offset: 1 }), 0);
        assert!(pages.select(0, (0.0, 0.0), (1.0, 1.0), false).is_none());
        assert!(pages.select(0, (0.5, 0.5), (0.5, 0.5), true).is_none());
        assert!(pages.link(0, 0.5, 0.5).is_none());
        assert!(pages.place_at(0, 0.5, 0.5).is_none());
        assert!(pages.outline().is_empty());
        assert_eq!(pages.search("a", 0, later()), (Vec::new(), 1));
        assert!(pages.rects_between(Place { section: 0, block: 0, offset: 0 }, Place { section: 9, block: 0, offset: 0 }).is_empty());
    }
}

#[test]
fn pictures_that_are_garbage_show_their_words_or_nothing() {
    let garbage = Arc::new(books::Memory(vec![b"not a picture at all".to_vec(), vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 1], Vec::new(), b"<svg".to_vec()]));
    let book = Book {
        pictures: garbage.clone(),
        cover: Some(1),
        ..one_section(vec![
            Block { kind: BlockKind::Picture(0), ..Block::default() },
            Block { kind: BlockKind::Picture(2), spans: vec![Span::text("A picture of a hill")], ..Block::default() },
            Block { kind: BlockKind::Picture(77), ..Block::default() },
            Block { spans: vec![Span::text("Before "), Span { picture: Some(3), ..Span::text("[a sign]") }, Span::text(" after.")], ..Block::default() },
            Block { spans: vec![Span { picture: Some(1), ..Span::default() }], ..Block::default() },
        ])
    };
    let pages = typeset(book);
    assert_eq!(pages.page_count(), 1);
    assert_eq!(pages.page_text(0), "A picture of a hill\nBefore [a sign] after.");
    assert_eq!(pages.render(0, 210, 297, &Colors::DARK).len(), 210 * 297 * 4);
    // A comic of garbage has its pages, blank ones.
    let comic = Book { kind: Kind::Pictures, pictures: garbage, ..Book::of_text("", Vec::new()) };
    let pages = typeset(comic);
    assert_eq!(pages.page_count(), 4);
    assert_eq!(pages.page_size(2), (420.0, 595.0));
    let blank = pages.render(2, 30, 40, &Colors::LIGHT);
    assert!(blank.as_chunks::<4>().0.iter().all(|pixel| *pixel == [255, 255, 255, 255]));
}

#[test]
fn a_comic_has_a_page_a_picture_in_its_proportions() {
    let solid = |width: u32, height: u32, color: [u8; 3]| books::png(width, height, move |_, _| [color[0], color[1], color[2], 255]);
    let pictures = Arc::new(books::Memory(vec![solid(300, 400, [200, 30, 30]), solid(800, 400, [30, 200, 30]), solid(250, 250, [30, 30, 200])]));
    let book = Book {
        kind: Kind::Pictures,
        pictures,
        outline: vec![OutlineEntry { title: "Third".into(), depth: 0, section: 0, anchor: "three".into() }],
        ..one_section(vec![
            Block { kind: BlockKind::Picture(0), ..Block::default() },
            Block { kind: BlockKind::Picture(1), ..Block::default() },
            Block { kind: BlockKind::Picture(2), anchors: vec!["three".into()], ..Block::default() },
        ])
    };
    let pages = typeset(book.clone());
    assert_eq!(pages.page_count(), 3);
    let close = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
    assert!(close(pages.page_size(0), (446.25, 595.0)), "{:?}", pages.page_size(0));
    assert!(close(pages.page_size(1), (595.0, 297.5)), "{:?}", pages.page_size(1));
    assert!(close(pages.page_size(2), (595.0, 595.0)), "{:?}", pages.page_size(2));
    let first = pages.render(0, 150, 200, &Colors::LIGHT);
    assert_eq!(first.len(), 150 * 200 * 4);
    assert!(first.as_chunks::<4>().0.iter().all(|pixel| *pixel == [200, 30, 30, 255]), "the picture fills its page");
    let dimmed = pages.render(1, 200, 100, &Colors::DARK);
    assert_eq!(pixel(&dimmed, 200, 100, 50), [24, 160, 24, 255]);
    // A bitmap of other proportions: the picture whole, paper beside it.
    let wide = pages.render(2, 200, 100, &Colors::LIGHT);
    assert_eq!(pixel(&wide, 200, 100, 50), [30, 30, 200, 255]);
    assert_eq!(pixel(&wide, 200, 10, 50), [255, 255, 255, 255]);
    assert_eq!(pages.outline()[0].page, 2);
    assert_eq!(pages.place(1), Place { section: 0, block: 1, offset: 0 });
    assert_eq!(pages.page_of(pages.place(2)), 2);
    assert_eq!(pages.page_text(0), "");
    assert_eq!(pages.search("a", 0, later()), (Vec::new(), 3));
    // Without blocks, the pictures of the book in their order.
    let bare = Book { sections: Vec::new(), outline: Vec::new(), ..book };
    let pages = typeset(bare);
    assert_eq!(pages.page_count(), 3);
    assert!(close(pages.page_size(1), (595.0, 297.5)));
}

#[test]
fn a_picture_is_scaled_to_the_text_and_goes_to_the_next_page_when_it_must() {
    let tall = books::png(600, 1200, |_, y| if y < 600 { [200, 0, 0, 255] } else { [0, 0, 200, 255] });
    let pictures = Arc::new(books::Memory(vec![tall]));
    let book = Book {
        pictures,
        ..one_section(vec![Block::paragraph(ENGLISH), Block { kind: BlockKind::Picture(0), ..Block::default() }, Block::paragraph("After the picture.")])
    };
    let pages = typeset(book);
    assert_eq!(pages.page_count(), 3, "the text, the picture as high as the text, the text after it");
    assert_eq!(pages.page_text(1), "");
    let bitmap = pages.render(1, 420, 595, &Colors::LIGHT);
    // 511 points high and half as wide, in the middle of the page.
    assert_eq!(pixel(&bitmap, 420, 210, 60), [200, 0, 0, 255]);
    assert_eq!(pixel(&bitmap, 420, 210, 540), [0, 0, 200, 255]);
    assert_eq!(pixel(&bitmap, 420, 210, 36), [255, 255, 255, 255]);
    assert_eq!(pixel(&bitmap, 420, 210, 560), [255, 255, 255, 255]);
    assert_eq!(pixel(&bitmap, 420, 70, 300), [255, 255, 255, 255]);
    assert_eq!(pixel(&bitmap, 420, 100, 300)[1], 0);
}

#[test]
fn large_pictures_of_one_paragraph_stand_below_one_another() {
    let solid = |width: u32, height: u32, color: [u8; 3]| books::png(width, height, move |_, _| [color[0], color[1], color[2], 255]);
    let pictures = Arc::new(books::Memory(vec![solid(300, 200, [200, 0, 0]), solid(300, 200, [0, 200, 0]), solid(300, 900, [0, 0, 200]), solid(16, 16, [9, 9, 9])]));
    let strip = |all: &[usize]| {
        let mut spans = Vec::new();
        for picture in all {
            spans.push(Span { picture: Some(*picture), ..Span::text("[p]") });
            spans.push(Span::text(" "));
        }
        Block { spans, ..Block::default() }
    };
    let pages = typeset(Book { pictures: pictures.clone(), ..one_section(vec![strip(&[0, 1, 2])]) });
    assert_eq!(pages.page_count(), 2, "two on the first page, the high one on the next");
    let first = pages.render(0, 420, 595, &Colors::LIGHT);
    let color = |y: u32| pixel(&first, 420, 210, y);
    assert_eq!((color(50), color(180), color(200), color(330)), ([200, 0, 0, 255], [200, 0, 0, 255], [0, 200, 0, 255], [0, 200, 0, 255]));
    assert_eq!((pages.picture(0, 0.5, 50.0 / 595.0), pages.picture(0, 0.5, 330.0 / 595.0), pages.picture(0, 0.01, 0.01)), (Some(0), Some(1), None));
    assert_eq!(pages.page_text(0).trim(), "[p] [p] [p]");
    assert_eq!(pages.page_text(1), "");
    // Each page knows its own place, and the way back leads to it.
    assert_eq!(pages.place(1), Place { section: 0, block: 0, offset: 8 });
    assert_eq!((pages.page_of(pages.place(0)), pages.page_of(pages.place(1))), (0, 1));
    // Small ones stay in their line.
    let pages = typeset(Book { pictures, ..one_section(vec![strip(&[3, 3, 3]), Block::paragraph("After.")]) });
    let line = pages.render(0, 420, 595, &Colors::LIGHT);
    let dark = (0..420).filter(|x| (40..60).any(|y| pixel(&line, 420, *x, y) == [9, 9, 9, 255])).count();
    assert!(dark > 24, "three beside one another, {dark} wide");
}

#[test]
fn a_line_is_justified_all_the_way_or_not_at_all() {
    // Before a word too long for its line the spaces open as wide as they may, or stay.
    let right = 1.0 - 42.0 / 420.0;
    let long = "Donaudampfschifffahrtsgesellschaftskapitaenswitwen";
    let (mut full, mut short) = (0, 0);
    for words in 1..12 {
        let text = format!("{} {long} and so on and on until the last line of it.", ["word"; 12][..words].join(" "));
        let pages = typeset(one_section(vec![Block::paragraph(text.as_str())]));
        let selection = pages.select(0, (0.0, 0.0), (1.0, 1.0), false).expect("text");
        let ragged = Typeset::new(Arc::new(one_section(vec![Block::paragraph(text.as_str())])), Settings { justify: false, ..Settings::default() });
        let natural = ragged.select(0, (0.0, 0.0), (1.0, 1.0), false).expect("text");
        let (first, loose) = (selection.rects[0], natural.rects[0]);
        if (first.x + first.width - right).abs() < 2e-3 {
            full += 1;
        } else {
            assert!((first.width - loose.width).abs() < 2e-3, "{words} words: {} wide, {} by nature", first.width, loose.width);
            short += 1;
        }
    }
    assert!(full > 0 && short > 0, "{full} full, {short} short");
}

#[test]
fn the_cover_is_the_first_page() {
    let cover = books::png(400, 600, |_, _| [10, 120, 60, 255]);
    let pictures = Arc::new(books::Memory(vec![cover]));
    let text = one_section(vec![Block::heading(1, "A Book"), Block::paragraph(ENGLISH)]);
    let with = Book { pictures: pictures.clone(), cover: Some(0), ..text.clone() };
    let pages = typeset(with);
    assert_eq!(pages.page_count(), 2);
    assert_eq!(pages.page_text(0), "");
    let bitmap = pages.render(0, 210, 297, &Colors::LIGHT);
    assert_eq!(pixel(&bitmap, 210, 105, 150), [10, 120, 60, 255]);
    assert_eq!(pixel(&bitmap, 210, 3, 150), [10, 120, 60, 255], "a cover of nearly the page's proportions fills the page");
    assert_eq!(pages.page_of(pages.place(0)), 0);
    assert_eq!(pages.page_of(Place { section: 0, block: 0, offset: 1 }), 1);
    let found = pages.search("compositor", 0, later()).0;
    assert_eq!(found[0].page, 1);
    assert_eq!(pages.rects_between(found[0].from, found[0].to), vec![(1, found[0].rects.clone())]);
    // A book that starts with its cover does not show it twice.
    let mut starts = text;
    starts.sections[0].blocks.insert(0, Block { kind: BlockKind::Picture(0), ..Block::default() });
    let pages = typeset(Book { pictures, cover: Some(0), ..starts });
    assert!(pages.page_text(0).is_empty() || pages.page_text(0).starts_with("A Book"));
    assert!(!pages.page_text(1).is_empty());
}

#[test]
fn a_cover_in_the_text_fills_its_page_and_a_picture_alone_stands_in_the_middle() {
    let cover = books::png(400, 600, |_, _| [10, 120, 60, 255]);
    let wide = books::png(600, 200, |_, _| [200, 0, 0, 255]);
    let picture = |index| Section { blocks: vec![Block { kind: BlockKind::Picture(index), ..Block::default() }], ..Section::default() };
    let mut book = one_section(vec![Block::paragraph(ENGLISH)]);
    book.sections.insert(0, picture(1));
    book.sections.insert(0, picture(0));
    let pages = typeset(Book { pictures: Arc::new(books::Memory(vec![cover, wide])), cover: Some(0), ..book });
    assert_eq!(pages.page_count(), 3);
    let bitmap = pages.render(0, 210, 297, &Colors::LIGHT);
    for (x, y) in [(3, 150), (206, 150), (105, 3), (105, 293)] {
        assert_eq!(pixel(&bitmap, 210, x, y), [10, 120, 60, 255], "the cover at {x}, {y}");
    }
    let bitmap = pages.render(1, 420, 594, &Colors::LIGHT);
    let red: Vec<u32> = (0..594).filter(|y| pixel(&bitmap, 420, 210, *y) == [200, 0, 0, 255]).collect();
    let (above, below) = (red[0], 593 - red[red.len() - 1]);
    assert!(above > 100 && above.abs_diff(below) <= 2, "{above} above, {below} below");
}

#[test]
fn settings_that_cannot_be_are_survived() {
    let book = Arc::new(books::sample());
    for settings in [
        Settings { page_width: 20.0, page_height: 20.0, margin: 100.0, ..Settings::default() },
        Settings { font_size: 300.0, ..Settings::default() },
        Settings { font_size: 0.0, line_height: 0.0, ..Settings::default() },
        Settings { page_width: f32::NAN, page_height: f32::INFINITY, margin: f32::NAN, font_size: f32::NAN, line_height: f32::NEG_INFINITY, ..Settings::default() },
        Settings { page_width: -5.0, page_height: 0.0, margin: -3.0, ..Settings::default() },
        Settings { page_width: 60.0, page_height: 30.0, margin: 2.0, font_size: 28.0, ..Settings::default() },
    ] {
        let pages = Typeset::new(book.clone(), settings.clone());
        assert_eq!(format!("{:?}", pages.settings()), format!("{settings:?}"));
        assert!(pages.page_count() >= 1);
        let (width, height) = pages.page_size(0);
        assert!(width > 0.0 && height > 0.0);
        let last = pages.page_count() - 1;
        for page in [0, pages.page_count() / 2, last] {
            assert_eq!(pages.render(page, 64, 48, &Colors::LIGHT).len(), 64 * 48 * 4);
            let _ = pages.page_text(page);
            let _ = pages.select(page, (0.2, 0.2), (0.9, 0.9), false);
            let _ = pages.select(page, (f32::NAN, 0.2), (0.9, f32::INFINITY), true);
            let _ = pages.link(page, 0.5, 0.5);
            let _ = pages.place_at(page, -1.0, 7.0);
            assert_eq!(pages.page_of(pages.place(page)), page);
        }
        assert_eq!(squeezed(&pages_text(&pages)), squeezed(&book_text(&book)));
        let _ = pages.search("page", 0, later());
        let _ = pages.outline();
    }
}

#[test]
fn characters_of_every_kind_are_survived() {
    let texts = [
        "Unknown \u{E000}\u{F8FF}\u{10FFFF} characters, a zero width\u{200B}space, a tab\tand a\u{2028}line separator.",
        "Right to left: שלום עולם and العربية مع English in the middle, then back.",
        "مرحبا بالعالم هذا نص عربي طويل بما يكفي لينكسر على أكثر من سطر واحد في الصفحة حتى نرى أن كل شيء يعمل كما ينبغي دون أن يضيع حرف.",
        "Emoji 😀👍🏽 and a family 👨‍👩‍👧, combining e\u{301}a\u{308}o\u{302}, Thai ภาษาไทยไม่มีช่องว่างระหว่างคำ, Hindi नमस्ते दुनिया.",
        "\u{FEFF}\u{AD}\u{AD}soft\u{AD}\u{AD}hyphens\u{AD}everywhere\u{AD} and   several   spaces  ",
        "　　全角空格开头的段落，后面跟着ＡＢＣ全角字母和１２３数字；日本語のテキストも、한국어 텍스트도.",
        "\n\n\nline breaks\r\nin a paragraph\n",
        "a",
        " ",
    ];
    let mut blocks: Vec<Block> = texts.iter().map(|text| Block::paragraph(*text)).collect();
    blocks.push(Block { kind: BlockKind::Preformatted, ..Block::paragraph("\tfn main() {\n\t\tlet x = 1;\r\n\n\n}\n\n") });
    blocks.push(Block { marker: "•".into(), indent: 200, quote: true, ..Block::paragraph("Far in.") });
    blocks.push(Block { marker: "A very long marker that is wider than any step:".into(), indent: 1, ..Block::paragraph("An item.") });
    blocks.push(Block::heading(0, "Level nought"));
    blocks.push(Block::heading(200, "Level two hundred"));
    blocks.push(Block {
        spans: vec![
            Span { link: Some(Target::Place { section: 40, anchor: "x".into() }), ..Span::text("a link to nowhere") },
            Span { link: Some(Target::Url(String::new())), bold: true, italic: true, code: true, underline: true, strike: true, ..Span::text(" everything at once") },
        ],
        ..Block::default()
    });
    let book = Book { language: "ar".into(), ..one_section(blocks) };
    for settings in [Settings::default(), Settings { page_width: 120.0, page_height: 160.0, margin: 12.0, family: Family::Sans, ..Settings::default() }] {
        let pages = Typeset::new(Arc::new(book.clone()), settings);
        assert_eq!(squeezed(&pages_text(&pages)), squeezed(&book_text(&book)));
        for page in 0..pages.page_count() {
            assert_eq!(pages.render(page, 240, 320, &Colors::LIGHT).len(), 240 * 320 * 4);
            let _ = pages.select(page, (0.0, 0.0), (1.0, 1.0), false);
            for (rect, _) in pages.links(page) {
                assert!(rect.width > 0.0);
            }
        }
        assert!(pages.search("العربية", 0, later()).0.len() == 1);
        assert!(pages.search("hyphens everywhere", 0, later()).0.is_empty());
        assert_eq!(pages.search("softhyphenseverywhere", 0, later()).0.len(), 1);
    }
}

#[test]
fn soft_hyphens_are_honoured() {
    let text = "typo\u{AD}graph\u{AD}i\u{AD}cal\u{AD}ly ".repeat(30);
    let line_ends = |text: &str, page_width: f32| -> Vec<String> {
        let narrow = Settings { page_width, margin: 20.0, ..Settings::default() };
        let pages = Typeset::new(Arc::new(one_section(vec![Block::paragraph(text.trim_end())])), narrow);
        let whole = pages.select(0, (0.0, 0.0), (1.0, 1.0), false).expect("text");
        whole
            .rects
            .iter()
            .map(|rect| {
                let line = pages.select(0, (0.0, rect.y + rect.height / 2.0), (1.0, rect.y + rect.height / 2.0), false).expect("a line");
                // A line that ends with a hyphen is wider than its letters.
                assert!(rect.x + rect.width <= (page_width - 20.0) / page_width + 1e-4);
                line.text.split(' ').next_back().unwrap_or("").to_string()
            })
            .collect()
    };
    // Which of the soft hyphens a line ends at, and at which width one does, depends on the font.
    let widths = [150.0, 165.0, 180.0, 195.0];
    let with: Vec<String> = widths.iter().flat_map(|width| line_ends(&text, *width)).collect();
    assert!(with.iter().any(|end| ["typo", "typograph", "typographi", "typographical"].contains(&end.as_str())), "lines end at soft hyphens: {with:?}");
    assert!(with.iter().all(|end| ["typo", "typograph", "typographi", "typographical", "typographically", "graphically", "ically", "cally", "ly"].contains(&end.as_str())), "{with:?}");
    let without: Vec<String> = widths.iter().flat_map(|width| line_ends(&text.replace('\u{AD}', ""), *width)).collect();
    assert!(without.iter().all(|end| end == "typographically"), "words without soft hyphens are whole: {without:?}");
}

#[test]
fn chinese_books_are_set_in_their_manner() {
    if !has_chinese() {
        return;
    }
    let chinese = typeset(one_section(vec![Block::heading(2, "第一章"), Block::paragraph(CHINESE), Block::paragraph(CHINESE)]));
    let latin = typeset(one_section(vec![Block::heading(2, "Chapter One"), Block::paragraph(ENGLISH), Block::paragraph(ENGLISH)]));
    let firsts = |pages: &Typeset, text: &str| -> Vec<Rect> {
        // The first line of both paragraphs.
        let first: String = text.chars().take(3).collect();
        pages.search(&first, 0, later()).0.iter().filter(|found| found.from.offset == 0).map(|found| found.rects[0]).collect()
    };
    let left = 42.0 / 420.0;
    let em = 11.5 / 420.0;
    let c = firsts(&chinese, CHINESE);
    assert_eq!(c.len(), 2);
    assert!((c[0].x - left - 2.0 * em).abs() < 1e-3 && (c[1].x - left - 2.0 * em).abs() < 1e-3, "two ems before every paragraph");
    let l = firsts(&latin, ENGLISH);
    assert_eq!(l.len(), 2);
    assert!((l[0].x - left).abs() < 1e-3, "no indent after a heading");
    assert!((l[1].x - left - 1.3 * em).abs() < 1e-3, "an indent before the next paragraph");
    // No Chinese line starts with a closing sign.
    let whole = chinese.select(0, (0.0, 0.0), (1.0, 1.0), false).expect("text");
    for rect in &whole.rects {
        let line = chinese.select(0, (0.0, rect.y + rect.height / 2.0), (1.0, rect.y + rect.height / 2.0), false).expect("a line");
        let first = line.text.chars().next().expect("a character");
        assert!(!"，。、；：！？”’）》」".contains(first), "a line starts with {first}");
    }
}

#[test]
fn a_typeset_is_shared_between_threads() {
    let pages = Arc::new(typeset(books::sample()));
    let handles: Vec<_> = (0..4)
        .map(|index| {
            let pages = pages.clone();
            std::thread::spawn(move || {
                let page = index % pages.page_count();
                (pages.render(page, 210, 297, &Colors::LIGHT), pages.page_text(page))
            })
        })
        .collect();
    for (index, handle) in handles.into_iter().enumerate() {
        let (bitmap, text) = handle.join().expect("a thread that draws");
        let page = index % pages.page_count();
        assert!(bitmap == pages.render(page, 210, 297, &Colors::LIGHT));
        assert_eq!(text, pages.page_text(page));
    }
    let _ = NoPictures;
}

#[test]
fn the_type_follows_the_settings() {
    let text = "A line of words that is long enough to be broken into a few lines on a page of this width, and then some.";
    let book = || Arc::new(one_section(vec![Block::paragraph(text), Block::paragraph(text), Block::paragraph(text)]));
    let set = |change: &dyn Fn(&mut Settings)| {
        let mut settings = Settings { justify: false, ..Settings::default() };
        change(&mut settings);
        Typeset::new(book(), settings)
    };
    // The left edge of the line at a place, and its top.
    let first = |typeset: &Typeset, block: u32| {
        let from = Place { section: 0, block, offset: 0 };
        typeset.rects_between(from, Place { offset: 1, ..from })[0].1[0]
    };
    let usual = set(&|_| ());
    let apart = set(&|settings| settings.paragraph_gap = Some(1.0));
    assert_eq!(first(&usual, 0).y, first(&apart, 0).y);
    assert!(first(&apart, 1).y > first(&usual, 1).y + 0.02);
    let indented = set(&|settings| settings.indent = Some(2.0));
    assert!((first(&indented, 0).x - first(&usual, 0).x - 2.0 * 11.5 / 420.0).abs() < 0.001);
    let flush = set(&|settings| settings.indent = Some(0.0));
    assert_eq!(first(&flush, 1).x, first(&usual, 0).x);
    assert!(first(&usual, 1).x > first(&flush, 1).x);

    // Letters apart: the same text, and its first word is wider.
    let word = |typeset: &Typeset| {
        let from = Place { section: 0, block: 0, offset: 2 };
        typeset.rects_between(from, Place { offset: 6, ..from })[0].1[0].width
    };
    let spaced = set(&|settings| settings.letter_spacing = 0.1);
    assert!((word(&spaced) - word(&usual) - 4.0 * 1.15 / 420.0).abs() < 0.002, "{} {}", word(&spaced), word(&usual));
    assert_eq!(squeezed(&spaced.page_text(0)), squeezed(&usual.page_text(0)));

    // Heavier type is darker, on the same lines.
    let ink = |typeset: &Typeset| {
        typeset.render(0, 420, 595, &Colors::LIGHT).chunks(4).map(|pixel| 255 - pixel[0] as u64).sum::<u64>()
    };
    let heavy = set(&|settings| settings.weight = 0.03);
    assert_eq!(first(&heavy, 2), first(&usual, 2));
    assert!(ink(&heavy) > ink(&usual) * 110 / 100, "{} {}", ink(&heavy), ink(&usual));
}

#[test]
fn a_font_is_chosen_by_its_name() {
    let fonts = ultra_typeset::installed_fonts();
    assert!(fonts.windows(2).all(|pair| pair[0].name < pair[1].name));
    assert!(fonts.iter().all(|font| !font.name.starts_with('.')));
    let book = || Arc::new(one_section(vec![Block::paragraph("Words set in one font or another, and 中文。")]));
    let drawn = |font: &str| {
        let typeset = Typeset::new(book(), Settings { font: font.into(), ..Settings::default() });
        assert!(typeset.page_text(0).contains("Words set"));
        typeset.render(0, 420, 595, &Colors::LIGHT)
    };
    let usual = drawn("");
    // A font that is not there leaves everything as it is.
    assert_eq!(drawn("No Such Font At All"), usual);
    let mut looks: Vec<Vec<u8>> = Vec::new();
    for font in fonts.iter().filter(|font| !font.east).take(6) {
        let look = drawn(&font.name);
        if !looks.contains(&look) {
            looks.push(look);
        }
    }
    println!("{} fonts, {} looks", fonts.len(), looks.len());
    assert!(fonts.iter().filter(|font| !font.east).count() < 6 || looks.len() > 1);
}

#[test]
fn the_parts_of_all_pages_are_the_whole_text_once() {
    let text = "One sentence here. Another one there. ".repeat(400);
    let typeset = typeset(one_section(vec![Block::paragraph(text.trim())]));
    let cut = |text: &str| -> Vec<std::ops::Range<usize>> {
        let mut start = 0;
        text.match_indices('.').map(|(at, _)| std::mem::replace(&mut start, at + 2)..at + 1).collect()
    };
    let parts: Vec<_> = (0..typeset.page_count()).flat_map(|page| typeset.parts(page, cut)).collect();
    assert!(typeset.page_count() > 2);
    assert_eq!(parts.len(), 800);
    assert!(parts.iter().all(|part| !part.rects.is_empty() && part.text.ends_with('.')));
}

#[test]
fn a_book_is_searched_without_being_laid_out() {
    let book = one_section(vec![
        Block { spans: vec![Span::text("The lan"), Span::text("tern\u{a0} keeper")], ..Block::default() },
        Block::paragraph("守灯人说：LANTERN  Keeper, lantern keeper."),
    ]);
    let found = ultra_typeset::search_book(&book, " lantern keeper ", 9, || true);
    assert_eq!(found.iter().map(|it| (it.place.block, it.place.offset)).collect::<Vec<_>>(), [(0, 4), (1, 15), (1, 32)]);
    assert_eq!((found[1].before.as_str(), found[1].after.as_str()), ("守灯人说：", ", lantern keeper."));
    assert_eq!(ultra_typeset::search_book(&book, "lantern", 2, || true).len(), 2);
    assert!(ultra_typeset::search_book(&book, "  ", 9, || true).is_empty() && ultra_typeset::search_book(&book, "lantern", 9, || false).is_empty());
}

#[test]
fn long_words_are_parted_where_the_reader_wants_it() {
    let text = "Internationalization and responsibility notwithstanding, extraordinary circumstances occasionally necessitate considerable reorganization of administrative procedures. ".repeat(12);
    let book = |kind: BlockKind| Arc::new(Book { language: "en".into(), ..one_section(vec![Block { kind, ..Block::paragraph(&text) }]) });
    let narrow = Settings { page_width: 200.0, margin: 20.0, ..Settings::default() };
    let whole = Typeset::new(book(BlockKind::Paragraph), narrow.clone());
    let parted = Typeset::new(book(BlockKind::Paragraph), Settings { hyphenate: true, ..narrow.clone() });
    // The text is the same, to the last letter, also where a search goes over a hyphen.
    assert_eq!(squeezed(&pages_text(&whole)), squeezed(&pages_text(&parted)));
    assert_eq!(whole.search("extraordinary circumstances", 0, later()).0.len(), parted.search("extraordinary circumstances", 0, later()).0.len());
    inside_text_area(&parted, "with hyphens");
    let ink = |pages: &Typeset| pages.render(0, 400, 1190, &Colors::LIGHT);
    if ink(&whole) == ink(&parted) {
        eprintln!("no patterns for English are installed here");
        return;
    }
    // The lines are fuller. The hyphen itself is no text, so it is not in what is selected.
    let full = |pages: &Typeset| {
        let rects: Vec<Rect> = (0..pages.page_count()).flat_map(|page| pages.select(page, (0.0, 0.0), (1.0, 1.0), false).unwrap().rects).collect();
        rects.iter().map(|rect| rect.width).sum::<f32>() / rects.len() as f32
    };
    assert!(full(&parted) > full(&whole) * 1.03, "{} of the page, {} without", full(&parted), full(&whole));
    // A book in a language nobody has patterns for is set as before.
    let other = |hyphenate| Typeset::new(Arc::new(Book { language: "tlh".into(), ..one_section(vec![Block::paragraph(&text)]) }), Settings { hyphenate, ..narrow.clone() });
    assert_eq!(ink(&other(true)), ink(&other(false)));
}
