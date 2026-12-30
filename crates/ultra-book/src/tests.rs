//! Every reader against books the test kit writes, whole and cut short.

use std::rc::Rc;

use crate::css::Sheet;
use crate::html::{self, Host};
use crate::markup::Tag;
use crate::model::{Align, Block, BlockKind, Book, Kind, Script, Section, Span, Target};
use crate::testkit::{self, Zip, mobi as kit};
use crate::{Error, Format, format_of_bytes, open_bytes};

const PNG: &[u8] = b"\x89PNG\r\n\x1A\n";

fn texts(section: &Section) -> Vec<String> {
    section.blocks.iter().map(Block::plain_text).collect()
}

/// The first block whose text holds `needle`, and the number of its section.
fn block<'a>(book: &'a Book, needle: &str) -> (usize, &'a Block) {
    for (index, section) in book.sections.iter().enumerate() {
        if let Some(block) = section.blocks.iter().find(|block| block.plain_text().contains(needle)) {
            return (index, block);
        }
    }
    panic!("no block holds {needle:?}");
}

/// The first span whose text holds `needle`.
fn span<'a>(book: &'a Book, needle: &str) -> &'a Span {
    book.sections.iter().flat_map(|section| &section.blocks).flat_map(|block| &block.spans).find(|span| span.text.contains(needle)).unwrap_or_else(|| panic!("no span holds {needle:?}"))
}

fn place(section: usize, anchor: &str) -> Option<Target> {
    Some(Target::Place { section, anchor: anchor.to_string() })
}

/// The block a link or an outline entry leads to.
fn landing<'a>(book: &'a Book, section: usize, anchor: &str) -> &'a Block {
    let blocks = &book.sections[section].blocks;
    if anchor.is_empty() { &blocks[0] } else { blocks.iter().find(|block| block.anchors.iter().any(|name| name == anchor)).unwrap_or_else(|| panic!("no block answers to {anchor:?}")) }
}

/// What every book that opens must keep: sections with something in them, and links and
/// outline entries that lead to places that exist.
fn sound(book: &Book) {
    assert!(!book.sections.is_empty());
    for section in &book.sections {
        assert!(!section.blocks.is_empty());
        assert_ne!(section.blocks[0].kind, BlockKind::PageBreak);
        assert_ne!(section.blocks.last().map(|block| block.kind), Some(BlockKind::PageBreak));
        for block in &section.blocks {
            match block.kind {
                BlockKind::Paragraph | BlockKind::Heading(_) | BlockKind::Preformatted => {
                    assert!(!block.spans.is_empty());
                    assert!(block.spans.iter().all(|span| span.picture.is_some() || !span.text.is_empty()));
                    if block.kind != BlockKind::Preformatted {
                        assert!(!block.plain_text().contains('\n'));
                    }
                }
                BlockKind::Picture(picture) => assert!(picture < book.pictures.len()),
                BlockKind::Rule | BlockKind::PageBreak => assert!(block.spans.is_empty()),
            }
            for span in &block.spans {
                if let Some(picture) = span.picture {
                    assert!(picture < book.pictures.len());
                }
                if let Some(Target::Place { section, anchor }) = &span.link {
                    landing(book, *section, anchor);
                }
            }
        }
    }
    for entry in &book.outline {
        assert!(!entry.title.is_empty());
        landing(book, entry.section, &entry.anchor);
    }
    if let Some(cover) = book.cover {
        assert!(cover < book.pictures.len());
    }
}

/// Opens every start of `data` (each `step` bytes) and a scattering of spoiled copies: none
/// may panic, and a start that is not the whole must not open.
fn cut_and_spoil(name: &str, data: &[u8], step: usize) {
    let mut at = 0;
    while at < data.len() {
        let cut = open_bytes(name, data[..at].to_vec());
        assert!(cut.is_err(), "{name} cut at {at} of {} opened", data.len());
        at += step.max(1);
    }
    for near_end in 1..data.len().min(40) {
        assert!(open_bytes(name, data[..data.len() - near_end].to_vec()).is_err(), "{name} without its last {near_end} bytes opened");
    }
    spoil(name, data);
}

/// Opens copies of `data` with bytes changed here and there: none may panic.
fn spoil(name: &str, data: &[u8]) {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for round in 0..300 {
        let mut copy = data.to_vec();
        for _ in 0..1 + round % 4 {
            let at = (next() % copy.len() as u64) as usize;
            copy[at] = match round % 3 {
                0 => next() as u8,
                1 => 0xFF,
                _ => 0,
            };
        }
        if let Ok(book) = open_bytes(name, copy) {
            sound(&book);
        }
    }
}

struct NoHost;

impl Host for NoHost {
    fn link(&mut self, tag: &Tag<'_>) -> Option<Target> {
        tag.attr("href").map(|href| Target::Url(href.to_string()))
    }
    fn picture(&mut self, tag: &Tag<'_>) -> Option<usize> {
        tag.attr("src").or_else(|| tag.attr_local("href")).and_then(|src| src.strip_prefix("pic").and_then(|number| number.parse().ok()))
    }
    fn stylesheet(&mut self, _: &str) -> Option<Rc<Sheet>> {
        None
    }
    fn drawing(&mut self, _: &str) -> Option<usize> {
        Some(99)
    }
}

fn blocks_of(html: &str) -> Vec<Block> {
    html::convert(html, &mut NoHost, &[])
}

fn plain(blocks: &[Block]) -> Vec<String> {
    blocks.iter().map(Block::plain_text).collect()
}

mod pages {
    use super::*;

    #[test]
    fn white_space_and_entities() {
        let blocks = blocks_of("<p>  one \n\t two&nbsp;three &amp; &lt;four&gt; &#233;&#xE9;&eacute; &mdash; &unknown; &hellip;</p>\n\n<p> </p><p>&nbsp;</p><div>\n</div>");
        assert_eq!(plain(&blocks), ["one two\u{A0}three & <four> ééé — &unknown; …"]);
    }

    #[test]
    fn sides_of_the_page_in_text_from_the_right() {
        // A line starts at the right there, so `right` is its start.
        let html = "<p style='text-align:right'>שלום עולם</p><p align='left'>שלום</p><p style='text-align:start'>שלום</p><p style='text-align:end'>שלום</p>\
            <p style='text-align:right'>Hello</p><p style='text-align:left'>12 مرحبا</p><p style='text-align:center'>שלום</p>";
        let aligns: Vec<Align> = blocks_of(html).iter().map(|block| block.align).collect();
        assert_eq!(aligns, [Align::Start, Align::End, Align::Start, Align::End, Align::End, Align::End, Align::Center]);
        // What a block says about itself comes before what it is in.
        let inner = blocks_of("<div style='text-align:right'><p>שלום</p><p style='text-align:end'>שלום</p></div>");
        assert_eq!((inner[0].align, inner[1].align), (Align::Start, Align::End));
    }

    #[test]
    fn a_drawing_of_nothing_is_no_picture() {
        let blocks = blocks_of("<div><svg viewBox='0 0 1536 2048' width='100%'></svg></div><p>a</p><div><svg><title>Cover</title><g></g></svg></div><p>b</p>");
        assert_eq!(plain(&blocks), ["a", "b"]);
        assert_eq!(blocks_of("<div><svg><g><path d='M0 0H9V9z'/></g></svg></div>").len(), 1);
    }

    #[test]
    fn of_a_switch_the_default() {
        let blocks = blocks_of(
            "<p>a</p><epub:switch><epub:case required-namespace='x'><chem><atom>H</atom></chem></epub:case><epub:default><p>water</p></epub:default></epub:switch>\
             <switch><case required-namespace='x'>O</case><default><p>air</p></default></switch><p>b</p>",
        );
        assert_eq!(plain(&blocks), ["a", "water", "air", "b"]);
    }

    #[test]
    fn lines_of_the_file_within_chinese() {
        let blocks = blocks_of("<p>此開卷第一回也，\n作者自云：\r\n  因曾<b>歷過\n</b>一番</p><p>有 空格</p><p>中文\nEnglish\n中文</p><p>한국\n어</p><p>語<img src='a.png' alt='畫'/>\n言</p>");
        assert_eq!(plain(&blocks[..4]), ["此開卷第一回也，作者自云：因曾歷過一番", "有 空格", "中文 English 中文", "한국 어"]);
        assert_eq!(blocks[0].spans[1].text, "歷過");
    }

    #[test]
    fn styles_of_tags() {
        let blocks = blocks_of("<p>a<b>b</b><i>c</i><u>d</u><s>e</s><code>f</code><sup>g</sup><sub>h</sub><strong><em>i</em></strong> <a href='http://x.test/'>j</a></p>");
        let spans = &blocks[0].spans;
        assert_eq!(spans.len(), 11);
        assert!(spans[1].bold && spans[2].italic && spans[3].underline && spans[4].strike && spans[5].code);
        assert_eq!((spans[6].script, spans[7].script), (Script::Superscript, Script::Subscript));
        assert!(spans[8].bold && spans[8].italic);
        assert_eq!((spans[9].text.as_str(), spans[9].link.clone()), (" ", None));
        assert_eq!(spans[10].link, Some(Target::Url("http://x.test/".into())));
        assert_eq!(spans[10].text, "j");
    }

    #[test]
    fn headings_breaks_and_rules() {
        let blocks = blocks_of("<h1>One<br>line</h1><h6>six</h6><p>a<br/>b<br><br>c</p><hr><p>d</p>");
        assert_eq!(plain(&blocks), ["One line", "six", "a", "b", "c", "", "d"]);
        assert_eq!(blocks[0].kind, BlockKind::Heading(1));
        assert_eq!(blocks[1].kind, BlockKind::Heading(6));
        assert_eq!(blocks[5].kind, BlockKind::Rule);
    }

    #[test]
    fn nested_lists() {
        let blocks = blocks_of(
            "<ul><li>a</li><li>b<ol start='3'><li>c</li><li value='7'>d<ul><li>deep</li></ul></li><li>e</li></ol></li><li><p>f</p><p>g</p></li></ul>\
             <ol type='a'><li>x<li>y</ol><ol type='I'><li>r</li></ol><ul style='list-style: none'><li>bare</li></ul>",
        );
        let seen: Vec<(String, &str, u8)> = blocks.iter().map(|block| (block.plain_text(), block.marker.as_str(), block.indent)).collect();
        let want = [
            ("a", "•", 1),
            ("b", "•", 1),
            ("c", "3.", 2),
            ("d", "7.", 2),
            ("deep", "▪", 3),
            ("e", "8.", 2),
            ("f", "•", 1),
            ("g", "", 1),
            ("x", "a.", 1),
            ("y", "b.", 1),
            ("r", "I.", 1),
            ("bare", "", 1),
        ];
        assert_eq!(seen.len(), want.len());
        for (seen, want) in seen.iter().zip(want) {
            assert_eq!((seen.0.as_str(), seen.1, seen.2), want);
        }
    }

    #[test]
    fn quotes_definitions_and_preformatted() {
        let blocks = blocks_of("<blockquote><p>said</p><blockquote>twice</blockquote></blockquote><dl><dt>term</dt><dd>meaning</dd></dl><pre>\n  a\n    b\t<b>c</b>\n</pre><p>He said <q>so</q>.</p>");
        assert!(blocks[0].quote && blocks[0].indent == 1);
        assert!(blocks[1].quote && blocks[1].indent == 2);
        assert_eq!((blocks[2].indent, blocks[3].indent), (0, 1));
        assert_eq!(blocks[4].kind, BlockKind::Preformatted);
        assert_eq!(blocks[4].plain_text(), "  a\n    b\tc");
        assert_eq!(blocks[5].plain_text(), "He said “so”.");
    }

    #[test]
    fn pictures_alone_and_in_the_line() {
        let blocks = blocks_of("<p><img src='pic3' alt='three'/></p><p>see <img src='pic4' alt='four'> here</p><div><svg><image xlink:href='pic5'/></svg></div><p><svg viewBox='0 0 1 1'><circle r='1'/><text>no</text></svg></p><p><img src='missing' alt='gone'></p>");
        assert_eq!(blocks[0].kind, BlockKind::Picture(3));
        assert!(blocks[0].spans.is_empty());
        assert_eq!(blocks[1].kind, BlockKind::Paragraph);
        assert_eq!(blocks[1].spans[1].picture, Some(4));
        assert_eq!(blocks[1].plain_text(), "see four here");
        assert_eq!(blocks[2].kind, BlockKind::Picture(5));
        assert_eq!(blocks[3].kind, BlockKind::Picture(99));
        assert_eq!(blocks[4].plain_text(), "gone");
    }

    #[test]
    fn tables() {
        let blocks = blocks_of("<table><tr><th>a</th><th>b</th></tr><tr><td><p>1</p></td><td>2</td></tr></table><table><tr><td><h2>Layout</h2><p>first</p><p>second</p></td></tr></table>");
        assert_eq!(plain(&blocks), ["a │ b", "1 │ 2", "Layout", "first", "second"]);
        assert!(blocks[0].spans[0].bold);
        assert_eq!(blocks[2].kind, BlockKind::Heading(2));
    }

    #[test]
    fn what_is_not_shown() {
        let blocks = blocks_of(
            "<html><head><title>T</title><style>p.x { display: none } .c { text-align: center; font-weight: bold } #i { font-style: italic }</style><script>if (a < b) { document.write('<p>no</p>') }</script></head>\
             <body><p class='x'>hidden</p><p hidden>also</p><p style='display:none'>and this</p><p class='c'>shown</p><p id='i'>slanted <ruby>漢<rp>(</rp><rt>kan</rt><rp>)</rp></ruby></p><span epub:type='pagebreak'>12</span><template>t</template></body></html>",
        );
        assert_eq!(plain(&blocks), ["shown", "slanted 漢"]);
        assert_eq!(blocks[0].align, Align::Center);
        assert!(blocks[0].spans[0].bold);
        assert!(blocks[1].spans[0].italic);
    }

    #[test]
    fn styles_of_sheets() {
        let blocks = blocks_of(
            "<style>.r { text-align: right } .u { text-decoration: underline } .up { vertical-align: super } .m { font-family: monospace } .n { font-weight: normal } div.poem p { font-style: italic } .brk { page-break-before: always } .after { page-break-after: always }</style>\
             <p class='r'>right</p><p><span class='u'>u</span><span class='up'>2</span><span class='m'>code</span><b class='n'>plain</b></p><div class='poem'><p>verse</p></div><p align='center'>mid</p><center>too</center>\
             <div class='brk'>new page</div><p class='after'>last here</p><p>next</p><p class='after'>end</p>",
        );
        assert_eq!(blocks[0].align, Align::End);
        let spans = &blocks[1].spans;
        assert!(spans[0].underline && spans[1].script == Script::Superscript && spans[2].code && !spans[3].bold);
        assert!(blocks[2].spans[0].italic);
        assert_eq!((blocks[3].align, blocks[4].align), (Align::Center, Align::Center));
        let kinds: Vec<BlockKind> = blocks[5..].iter().map(|block| block.kind).collect();
        assert_eq!(kinds, [BlockKind::PageBreak, BlockKind::Paragraph, BlockKind::Paragraph, BlockKind::PageBreak, BlockKind::Paragraph, BlockKind::Paragraph]);
    }

    #[test]
    fn anchors_belong_to_what_they_name() {
        let blocks = blocks_of("<div id='top'>loose text<p id='p1'>first <a id='mid'></a>middle</p><a name='between'></a><div id='empty'></div><h2 id='h'>head</h2><p>last</p><span id='end'></span></div>");
        assert_eq!(plain(&blocks), ["loose text", "first middle", "head", "last"]);
        assert_eq!(blocks[0].anchors, ["top"]);
        assert_eq!(blocks[1].anchors, ["p1", "mid"]);
        assert_eq!(blocks[2].anchors, ["between", "empty", "h"]);
        assert_eq!(blocks[3].anchors, ["end"]);
    }

    #[test]
    fn places_by_offset() {
        let source = "<p>one</p><p>two and more</p><p>three</p>";
        let at = |needle: &str| source.find(needle).unwrap_or(0);
        let places = [(at("<p>one"), "a".to_string()), (at("and more"), "b".to_string()), (at("<p>three"), "c".to_string()), (source.len(), "d".to_string())];
        let blocks = html::convert(source, &mut NoHost, &places);
        assert_eq!(blocks[0].anchors, ["a"]);
        assert_eq!(blocks[1].anchors, ["b"]);
        assert_eq!(blocks[2].anchors, ["c", "d"]);
    }

    #[test]
    fn careless_markup() {
        let blocks = blocks_of("<p>one<p>two<div>three</b></i></div></p></p>four<li>item<li>next</ul><table><tr><td>x<tr><td>y</table><P ALIGN=center>Five</P><a href=http://x.test/>six</a> < seven <b>eight");
        assert_eq!(plain(&blocks), ["one", "two", "three", "four", "item", "next", "x", "y", "Five", "six < seven eight"]);
        assert_eq!(blocks[8].align, Align::Center);
        assert_eq!(blocks[9].spans[0].link, Some(Target::Url("http://x.test/".into())));
        assert!(blocks[9].spans.last().is_some_and(|span| span.bold));
    }

    #[test]
    fn depth_and_rubbish_do_not_hurt() {
        let deep = "<div><b>".repeat(50_000) + "deep" + &"</b></div>".repeat(50_000);
        assert_eq!(plain(&blocks_of(&deep)), ["deep"]);
        let open = "<blockquote><ul><li><table><tr><td><svg><p><span>".repeat(20_000);
        blocks_of(&open);
        for rubbish in ["<", "<<<<", "<a", "<a href=", "<a href='x", "</", "<!--", "<![CDATA[", "<p <p <p", "&#99999999999;&#xFFFFFFFF;&;&#;", "<svg>", "<svg><svg>", "<style>", "<style>p{", "<pre>", "<tr>", "<td>", "<li>", "<q>", "\u{0}<\u{0}"] {
            blocks_of(rubbish);
            crate::markup::Doc::parse(rubbish);
        }
        let mut seed = 7u32;
        let pieces = ["<p>", "</p>", "<div class='a'>", "</div>", "<b>", "</i>", "text ", "<br>", "<li>", "<ul>", "</ul>", "<table>", "<tr>", "<td>", "</table>", "<svg>", "</svg>", "<img src=pic1>", "<pre>", "&amp;", "<a id=x>", "<style>.a{display:none}</style>", "<hr>", "<h2>", "<blockquote>", "<!--", "-->", "<q>"];
        for _ in 0..300 {
            let mut page = String::new();
            for _ in 0..60 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                page.push_str(pieces[(seed >> 16) as usize % pieces.len()]);
            }
            for block in blocks_of(&page) {
                assert!(block.kind != BlockKind::Paragraph || !block.spans.is_empty(), "{page}");
            }
        }
    }
}

mod epub {
    use super::*;

    fn sample() -> Book {
        open_bytes("sample.epub", testkit::sample_epub()).expect("the sample opens")
    }

    #[test]
    fn metadata_and_order() {
        let book = sample();
        sound(&book);
        assert_eq!(format_of_bytes("anything.bin", &testkit::sample_epub()), Some(Format::Epub));
        assert_eq!((book.title.as_str(), book.author.as_str(), book.language.as_str()), ("The Lantern Keeper & 守灯人", "Ultra Reader Samples", "en"));
        assert_eq!(book.kind, Kind::Text);
        let names: Vec<&str> = book.sections.iter().map(|section| section.name.as_str()).collect();
        assert_eq!(names, ["OEBPS/text/cover.xhtml", "OEBPS/text/ch1.xhtml", "OEBPS/text/ch2.xhtml", "OEBPS/text/ch3.xhtml", "OEBPS/text/notes.xhtml"]);
    }

    #[test]
    fn pictures_and_cover() {
        let book = sample();
        assert_eq!(book.pictures.len(), 3);
        let cover = book.cover.expect("a cover");
        assert_eq!(book.pictures.bytes(cover), Some(testkit::cover_picture()));
        assert_eq!(book.pictures.name(cover), "OEBPS/images/cover.png");
        assert_eq!(book.sections[0].blocks.len(), 1);
        assert_eq!(book.sections[0].blocks[0].kind, BlockKind::Picture(cover));
        for index in 0..book.pictures.len() {
            assert!(book.pictures.bytes(index).is_some_and(|bytes| bytes.starts_with(PNG)));
        }
        assert_eq!(book.pictures.bytes(3), None);
        // One in the line, one on lines of its own.
        let (_, inline) = block(&book, "盒子里只有一张纸条");
        assert_eq!(inline.kind, BlockKind::Paragraph);
        let picture = inline.spans.iter().find(|span| span.picture.is_some()).expect("a picture in the line");
        assert_eq!(picture.text, "[印记]");
        let lamp = book.sections[3].blocks.iter().find_map(|block| match block.kind {
            BlockKind::Picture(picture) => Some(picture),
            _ => None,
        });
        assert_eq!(lamp.map(|picture| book.pictures.name(picture)), Some("OEBPS/images/lamp.png".to_string()));
    }

    #[test]
    fn outline() {
        let book = sample();
        let seen: Vec<(&str, u8, usize, &str)> = book.outline.iter().map(|entry| (entry.title.as_str(), entry.depth, entry.section, entry.anchor.as_str())).collect();
        assert_eq!(
            seen,
            [
                ("Chapter One: The Lantern Keeper", 0, 1, ""),
                ("第二章 潮信", 0, 2, "two"),
                ("Chapter Three", 0, 3, ""),
                ("The Harbour · 港口", 1, 3, "harbor"),
                ("Notes", 0, 4, ""),
            ]
        );
        assert_eq!(landing(&book, 3, "harbor").plain_text(), "The Harbour · 港口");
    }

    #[test]
    fn outline_of_epub_2_and_of_none() {
        let mut files = testkit::epub_files();
        files.retain(|(name, _)| *name != "OEBPS/nav.xhtml");
        let book = open_bytes("two.epub", testkit::zip_of(&files)).expect("opens without its nav page");
        sound(&book);
        let seen: Vec<(&str, u8, usize, &str)> = book.outline.iter().map(|entry| (entry.title.as_str(), entry.depth, entry.section, entry.anchor.as_str())).collect();
        assert_eq!(seen[1], ("第二章 潮信", 0, 2, "two"));
        assert_eq!(seen[3], ("The Harbour · 港口", 1, 3, "harbor"));
        assert_eq!(seen.len(), 5);

        files.retain(|(name, _)| *name != "OEBPS/toc.ncx");
        let book = open_bytes("none.epub", testkit::zip_of(&files)).expect("opens without any table of contents");
        sound(&book);
        let titles: Vec<&str> = book.outline.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(titles, ["Chapter One The Lantern Keeper", "第二章　潮信", "Chapter Three", "The Harbour · 港口", "Notes"]);
        assert_eq!(book.outline[3].depth, 1);
    }

    #[test]
    fn what_cannot_be_shown_gives_way_to_its_fallback() {
        let book = |spine: &str| {
            let package = format!(
                "<package><metadata/><manifest><item id='film' href='film.bin' media-type='video/x-own' fallback='disk'/>\
                 <item id='disk' href='disk.dmg' media-type='application/octet-stream' fallback='page'/>\
                 <item id='page' href='page.xhtml' media-type='application/xhtml+xml'/>\
                 <item id='a' href='a.psd' media-type='image/psd' fallback='b'/><item id='b' href='b.psd' media-type='image/psd' fallback='a'/>\
                 <item id='odd' href='odd.html' media-type='application/octet-stream'/></manifest><spine>{spine}</spine></package>"
            );
            let files: [(&str, &str); 6] = [
                ("META-INF/container.xml", "<container><rootfiles><rootfile full-path='a.opf'/></rootfiles></container>"),
                ("a.opf", &package), ("film.bin", "film film film"), ("disk.dmg", "disk disk"),
                ("page.xhtml", "<html><body><p>Instead of the film</p></body></html>"), ("odd.html", "<html><body><p>A page of a wrong type</p></body></html>"),
            ];
            let zip = files.iter().fold(Zip::default(), |zip, (name, data)| zip.stored(name, data.as_bytes()));
            open_bytes("fallback.epub", zip.finish())
        };
        let text = |book: &Book| book.sections.iter().flat_map(|section| &section.blocks).map(Block::plain_text).collect::<Vec<_>>();
        let shown = book("<itemref idref='film'/><itemref idref='a'/><itemref idref='odd'/>").expect("opens");
        sound(&shown);
        assert_eq!(text(&shown), ["Instead of the film", "A page of a wrong type"]);
        assert!(book("<itemref idref='a'/>").is_err(), "nothing of it can be shown");
    }

    /// An EPUB whose only page has this in its body, and whose outline has one entry.
    fn plain_text_epub(body: &str) -> Book {
        let page = format!("<html xmlns='http://www.w3.org/1999/xhtml'><body>{body}</body></html>");
        let files: [(&str, &str); 4] = [
            ("META-INF/container.xml", "<container><rootfiles><rootfile full-path='a.opf'/></rootfiles></container>"),
            (
                "a.opf",
                "<package><metadata/><manifest><item id='p' href='p.xhtml' media-type='application/xhtml+xml'/>\
                 <item id='n' href='n.xhtml' media-type='application/xhtml+xml' properties='nav'/></manifest><spine><itemref idref='p'/></spine></package>",
            ),
            ("n.xhtml", "<html><body><nav epub:type='toc'><ol><li><a href='p.xhtml#end'>The licence</a></li></ol></nav></body></html>"),
            ("p.xhtml", &page),
        ];
        let mut zip = Zip::default();
        for (name, data) in files {
            zip = zip.stored(name, data.as_bytes());
        }
        let book = open_bytes("plain.epub", zip.finish()).expect("opens");
        sound(&book);
        book
    }

    #[test]
    fn chapters_that_are_plain_paragraphs() {
        let titles = |book: &Book| book.outline.iter().map(|entry| (entry.title.clone(), entry.depth)).collect::<Vec<_>>();
        let mut body = String::from("<p>目錄</p><p>第一回</p><p>第二回</p><p>第三回</p><p>第四回</p>");
        for number in ["一", "二", "三", "四", "五", "六"] {
            body += &format!("<p>第{number}回　風雨<br/></p><p id='x{number}'>————————</p><p>第{number}回說完了，且聽下回分解。</p><p>話說此人。</p>");
        }
        body += "<p id='end'>License</p>";
        let book = plain_text_epub(&body);
        let seen = titles(&book);
        assert_eq!(seen.len(), 7, "{seen:?}");
        assert_eq!((seen[0].0.as_str(), seen[5].0.as_str(), seen[6].0.as_str()), ("第一回 風雨", "第六回 風雨", "The licence"));
        assert_eq!(landing(&book, 0, &book.outline[3].anchor).plain_text(), "第四回\u{3000}風雨");

        // Ruled lines are no part of the title, and parts are above chapters.
        let mut body = String::new();
        for part in ["一", "二"] {
            body += &format!("<p>第{part}卷 ————— 春</p><p>序。</p>");
            for number in ["一", "二", "三"] {
                body += &format!("<p>第{number}章</p><p>正文。</p>");
            }
        }
        let seen = titles(&plain_text_epub(&(body + "<p id='end'>End</p>")));
        assert_eq!(seen.len(), 9);
        assert_eq!((seen[0].0.as_str(), seen[0].1, seen[1].1, seen[4].1), ("第一卷 春", 0, 1, 0));

        // A few are too few, and links to the chapters are not the chapters.
        assert_eq!(titles(&plain_text_epub("<p>第一章</p><p>a</p><p>第二章</p><p id='end'>b</p>")).len(), 1);
        let links: String = (1..9).map(|n| format!("<p><a href='#end'>Chapter {n}</a></p><p>text</p>")).collect();
        assert_eq!(titles(&plain_text_epub(&(links + "<p id='end'>b</p>"))).len(), 1);
    }

    #[test]
    fn links() {
        let book = sample();
        assert_eq!(span(&book, "the whole harbour").link, place(3, "harbor"));
        assert_eq!(span(&book, "Hydrographic Office").link, Some(Target::Url("https://example.org/hydrographic-office".into())));
        let note = span(&book, "1");
        assert!(book.sections[1].blocks.iter().flat_map(|block| &block.spans).any(|span| span.link == place(4, "n1") && span.script == Script::Superscript));
        let _ = note;
        assert!(landing(&book, 4, "n1").plain_text().starts_with("1. The list"));
        assert_eq!(span(&book, "Back to the beginning").link, place(1, "one"));
        assert_eq!(landing(&book, 1, "one").kind, BlockKind::Heading(1));
        assert_eq!(span(&book, "Return to the text").link, place(1, ""));
    }

    #[test]
    fn chapter_one() {
        let book = sample();
        let section = &book.sections[1];
        let heading = &section.blocks[0];
        assert_eq!((heading.kind, heading.align, heading.plain_text().as_str()), (BlockKind::Heading(1), Align::Center, "Chapter One The Lantern Keeper"));
        let opening = &section.blocks[1];
        assert!(opening.spans.iter().all(|span| span.bold));
        assert_eq!(opening.align, Align::Auto);
        let second = &section.blocks[2];
        assert!(second.plain_text().contains("oil — never more"));
        assert!(second.plain_text().ends_with("sixty years\u{A0}running."));
        assert!(second.spans.iter().any(|span| span.italic && span.text == "one"));
        assert!(second.spans.iter().any(|span| span.bold && span.text == "one"));
        let (_, quote) = block(&book, "A light is a promise");
        assert!(quote.quote && quote.indent == 1);
        assert!(quote.plain_text().starts_with('“'));
        let items: Vec<(String, &str, u8)> = section.blocks.iter().filter(|block| block.indent > 0 && !block.quote).map(|block| (block.plain_text(), block.marker.as_str(), block.indent)).collect();
        let want = [("the wick, trimmed square;", "•", 1), ("the oil, enough for twelve hours:", "•", 1), ("the day tank,", "1.", 2), ("the reserve under the stairs;", "2.", 2), ("the shutters, latched against the west wind.", "•", 1)];
        assert_eq!(items.len(), want.len());
        for (seen, want) in items.iter().zip(want) {
            assert_eq!((seen.0.as_str(), seen.1, seen.2), want);
        }
        assert!(!texts(section).iter().any(|text| text.contains("hidden by the style sheet")));
        let (_, aside) = block(&book, "Nobody had asked her");
        assert!(aside.spans[0].italic);
    }

    #[test]
    fn chapter_two_and_three() {
        let book = sample();
        let two = &book.sections[2];
        assert_eq!(two.blocks[0].plain_text(), "第二章　潮信");
        assert!(two.blocks[1].plain_text().starts_with("第二天清晨"));
        assert!(span(&book, "LAT 54.1 N").code);
        let code = two.blocks.iter().find(|block| block.kind == BlockKind::Preformatted).expect("a block of code");
        assert_eq!(code.plain_text(), "潮高  3.2 米\n风向  西南\n灯    不灭");
        assert!(span(&book, "她决定把它扔回海里。").strike);
        assert!(!span(&book, "她决定把它留下来。").strike);
        assert_eq!(block(&book, "时刻").1.plain_text(), "时刻 │ 潮位");
        assert_eq!(block(&book, "子时").1.plain_text(), "子时 │ 涨");
        let (_, verse) = block(&book, "潮来有信");
        assert!(verse.align == Align::Center && verse.spans[0].italic);

        let three = &book.sections[3];
        let kinds: Vec<BlockKind> = three.blocks.iter().map(|block| block.kind).collect();
        assert_eq!(kinds[0], BlockKind::Heading(1));
        assert_eq!(kinds[1], BlockKind::Heading(2));
        assert!(matches!(kinds[3], BlockKind::Picture(_)));
        assert_eq!(three.blocks[4].plain_text(), "The lamp room, drawn from memory.");
        assert_eq!(kinds[5], BlockKind::Rule);
        assert!(three.blocks[2].plain_text().contains("Saint Orm’s Road; and Maren’s grandmother"));
        assert_eq!((three.blocks[6].indent, three.blocks[7].indent), (0, 1));
        assert_eq!(kinds[kinds.len() - 2], BlockKind::PageBreak);
    }

    #[test]
    fn encodings_of_pages() {
        let mut files = testkit::epub_files();
        let page = "<?xml version=\"1.0\" encoding=\"windows-1251\"?><html><body><h1>Глава</h1><p>Привет, маяк.</p></body></html>";
        files[7].1 = encoding_rs::WINDOWS_1251.encode(page).0.into_owned();
        let page = "<?xml version=\"1.0\" encoding=\"utf-16\"?><html><body><p>十六位的文字 and Latin.</p></body></html>";
        let mut wide = vec![0xFF, 0xFE];
        wide.extend(page.encode_utf16().flat_map(u16::to_le_bytes));
        files[8].1 = wide;
        let book = open_bytes("coded.epub", testkit::zip_of(&files)).expect("opens");
        sound(&book);
        assert_eq!(texts(&book.sections[1]), ["Глава", "Привет, маяк."]);
        assert_eq!(texts(&book.sections[2]), ["十六位的文字 and Latin."]);
    }

    #[test]
    fn style_sheets_that_name_others() {
        let mut files = testkit::epub_files();
        let sheet = files.iter().position(|(name, _)| *name == "OEBPS/style/book.css").expect("the style sheet");
        files[sheet].1 = b"@import url('more/extra.css');\n@import \"https://example.org/remote.css\";\nh1 { text-align: right }".to_vec();
        files.push(("OEBPS/style/more/extra.css", b"@import '../book.css'; p.opening { font-style: italic } blockquote > p { font-weight: bold } h1 { text-align: center }".to_vec()));
        let book = open_bytes("imports.epub", testkit::zip_of(&files)).expect("opens");
        sound(&book);
        let section = &book.sections[1];
        assert_eq!(section.blocks[0].align, Align::End);
        assert!(section.blocks[1].spans[0].italic && !section.blocks[1].spans[0].bold);
        assert!(block(&book, "A light is a promise").1.spans[0].bold);
    }

    #[test]
    fn protection() {
        let fonts = r#"<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:EncryptedData><enc:EncryptionMethod Algorithm="http://www.idpf.org/2008/embedding"/><enc:CipherData><enc:CipherReference URI="OEBPS/fonts/a.otf"/></enc:CipherData></enc:EncryptedData></encryption>"#;
        let mut files = testkit::epub_files();
        files.push(("META-INF/encryption.xml", fonts.as_bytes().to_vec()));
        assert!(open_bytes("fonts.epub", testkit::zip_of(&files)).is_ok());
        let locked = fonts.replace("http://www.idpf.org/2008/embedding", "http://www.w3.org/2001/04/xmlenc#aes256-cbc");
        files.pop();
        files.push(("META-INF/encryption.xml", locked.into_bytes()));
        assert!(matches!(open_bytes("locked.epub", testkit::zip_of(&files)), Err(Error::Protected)));
    }

    #[test]
    fn missing_parts() {
        let mut files = testkit::epub_files();
        files.retain(|(name, _)| *name != "META-INF/container.xml" && *name != "OEBPS/text/ch2.xhtml" && *name != "OEBPS/style/book.css");
        let book = open_bytes("holes.epub", testkit::zip_of(&files)).expect("opens with what is there");
        sound(&book);
        assert_eq!(book.sections.len(), 4);
        // The chapter that is gone is passed over: what named it now names the one after.
        assert_eq!(book.outline[1].section, 2);
        assert_eq!(book.outline[2].section, 2);
        assert_eq!(span(&book, "the whole harbour").link, place(2, "harbor"));

        let no_pages: Vec<(&str, Vec<u8>)> = testkit::epub_files().into_iter().filter(|(name, _)| !name.contains("/text/")).collect();
        assert!(matches!(open_bytes("empty.epub", testkit::zip_of(&no_pages)), Err(Error::Damaged(_))));
        let no_package: Vec<(&str, Vec<u8>)> = testkit::epub_files().into_iter().filter(|(name, _)| !name.ends_with(".opf")).collect();
        assert!(matches!(open_bytes("bare.epub", testkit::zip_of(&no_package)), Err(Error::Damaged(_))));
    }

    #[test]
    fn cut_short_or_spoiled() {
        cut_and_spoil("sample.epub", &testkit::sample_epub(), 7);
    }
}

mod archive {
    use super::*;
    use crate::source::Source;
    use crate::zip::{Archive, join_path};
    use std::sync::Arc;

    #[test]
    fn stored_deflated_and_names() {
        let long = "many words ".repeat(500);
        let data = Zip::default().stored("a.txt", b"plain").deflated("folder/b.txt", long.as_bytes()).stored("Caps/C.TXT", b"c").finish();
        let archive = Archive::open(Arc::new(Source::memory(data.clone()))).expect("opens");
        assert_eq!(archive.entries().len(), 3);
        assert_eq!(archive.read_named("a.txt").ok().as_deref(), Some(&b"plain"[..]));
        assert_eq!(archive.read_named("folder/b.txt").ok(), Some(long.clone().into_bytes()));
        assert_eq!(archive.read_named("caps/c.txt").ok().as_deref(), Some(&b"c"[..]));
        assert!(archive.read_named("none").is_err());
        // Bytes before the archive, as a self-extracting one has.
        let mut shifted = b"#!/bin/sh\nexit\n".to_vec();
        shifted.extend_from_slice(&data);
        let archive = Archive::open(Arc::new(Source::memory(shifted))).expect("opens with bytes before it");
        assert_eq!(archive.read_named("folder/b.txt").ok(), Some(long.into_bytes()));
        // A checksum that does not hold.
        let mut wrong = data.clone();
        let at = wrong.windows(5).position(|window| window == b"plain").expect("the stored text");
        wrong[at] = b'P';
        let archive = Archive::open(Arc::new(Source::memory(wrong))).expect("opens");
        assert!(matches!(archive.read_named("a.txt"), Err(Error::Damaged(_))));
        assert!(archive.read(0, false).is_ok());
    }

    #[test]
    fn sizes_in_64_bits() {
        let long = "many words ".repeat(500);
        let data = Zip::wide().stored("a.txt", b"plain").deflated("folder/b.txt", long.as_bytes()).finish();
        let archive = Archive::open(Arc::new(Source::memory(data.clone()))).expect("opens");
        assert_eq!(archive.entries().len(), 2);
        assert_eq!(archive.read_named("a.txt").ok().as_deref(), Some(&b"plain"[..]));
        assert_eq!(archive.read_named("folder/b.txt").ok(), Some(long.into_bytes()));
        for cut in 0..data.len() {
            assert!(Archive::open(Arc::new(Source::memory(data[..cut].to_vec()))).is_err());
        }
        let mut pages = Zip::wide();
        for (name, data) in testkit::epub_files() {
            pages = pages.deflated(name, &data);
        }
        let book = open_bytes("wide.epub", pages.finish()).expect("an EPUB with 64-bit sizes opens");
        sound(&book);
        assert_eq!(book.sections.len(), 5);
    }

    #[test]
    fn paths() {
        assert_eq!(join_path("OEBPS/text/", "../images/a%20b.png"), "OEBPS/images/a b.png");
        assert_eq!(join_path("OEBPS/", "./x/../y.html"), "OEBPS/y.html");
        assert_eq!(join_path("", "../../z"), "z");
        assert_eq!(join_path("a/", "/b"), "b");
        assert_eq!(join_path("a/", "%E7%AB%A0.xhtml"), "a/章.xhtml");
        assert_eq!(join_path("a/", "100%.txt"), "a/100%.txt");
    }

    #[test]
    fn broken_archives() {
        for data in [&b""[..], b"PK", b"PK\x03\x04", b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0", &[b'P'; 100]] {
            let opened = Archive::open(Arc::new(Source::memory(data.to_vec())));
            assert!(opened.is_err() || opened.is_ok_and(|archive| archive.entries().is_empty()));
        }
        // A directory that promises more than a book may be.
        let mut bomb = Zip::default().deflated("big", &vec![0u8; 100_000]).finish();
        let end = bomb.len() - 22;
        let directory = u32::from_le_bytes([bomb[end + 16], bomb[end + 17], bomb[end + 18], bomb[end + 19]]) as usize;
        bomb[directory + 24..directory + 28].copy_from_slice(&50u32.to_le_bytes());
        let archive = Archive::open(Arc::new(Source::memory(bomb))).expect("opens");
        assert!(archive.read(0, false).is_err());
    }
}

mod text {
    use super::*;
    use crate::txt::{book_of, detect};
    use encoding_rs::{BIG5, EUC_KR, GB18030, GBK, SHIFT_JIS, UTF_8, UTF_16LE, WINDOWS_1251, WINDOWS_1252};

    const SIMPLIFIED: &str = "很多年以后，她仍然记得那个没有月亮的晚上。海风从西边吹来，带着盐和铁锈的味道。“今晚有船吗？”孩子问。她说每天晚上都有船，只是我们不一定看得见。";
    const TRADITIONAL: &str = "很多年以後，她仍然記得那個沒有月亮的晚上。海風從西邊吹來，帶著鹽和鐵鏽的味道。「今晚有船嗎？」孩子問。她說每天晚上都有船，只是我們不一定看得見。";
    const JAPANESE: &str = "何年もたってから、彼女は月のないあの夜のことをまだ覚えていた。風は西から吹いて、塩と錆のにおいがした。「今夜は船が来るの？」と子どもがきいた。";
    const KOREAN: &str = "여러 해가 지난 뒤에도 그녀는 달이 없던 그날 밤을 기억하고 있었다. 바람은 서쪽에서 불어왔고 소금과 녹의 냄새가 났다. 오늘 밤에 배가 오나요 하고 아이가 물었다.";
    const RUSSIAN: &str = "Много лет спустя она всё ещё помнила ту безлунную ночь. Ветер дул с запада и пах солью и ржавчиной. «Будет ли сегодня корабль?» — спросил ребёнок.";
    const FRENCH: &str = "Bien des années plus tard, elle se souvenait encore de cette nuit sans lune. Le vent soufflait de l’ouest et sentait le sel et la rouille. « Un bateau viendra-t-il ce soir ? » demanda l’enfant, très inquiet à l’idée d’être oublié.";

    #[test]
    fn encodings() {
        let cases = [(SIMPLIFIED, GBK, GB18030), (TRADITIONAL, BIG5, BIG5), (JAPANESE, SHIFT_JIS, SHIFT_JIS), (KOREAN, EUC_KR, EUC_KR), (RUSSIAN, WINDOWS_1251, WINDOWS_1251), (FRENCH, WINDOWS_1252, WINDOWS_1252)];
        for (text, written, want) in cases {
            for wrapping in ["", "Title\n\n", "A longer piece of plain ASCII before the text starts, as files often have.\r\n\r\n"] {
                let whole = format!("{wrapping}{text}\n{text}\n");
                let (bytes, _, lost) = written.encode(&whole);
                assert!(!lost, "{} cannot write the test text", written.name());
                assert_eq!(detect(&bytes).map(|encoding| encoding.name()).ok(), Some(want.name()), "written as {}", written.name());
                let book = open_bytes("t.txt", bytes.into_owned()).expect("opens");
                assert!(book.sections.iter().flat_map(|section| &section.blocks).any(|block| block.plain_text() == text.trim()));
            }
        }
        // Traditional characters written in GBK are still GBK.
        assert_eq!(detect(&GBK.encode(TRADITIONAL).0).map(|encoding| encoding.name()).ok(), Some("gb18030"));
    }

    #[test]
    fn unicode_with_and_without_marks() {
        assert_eq!(detect(SIMPLIFIED.as_bytes()).ok(), Some(UTF_8));
        let mut marked = b"\xEF\xBB\xBF".to_vec();
        marked.extend_from_slice(SIMPLIFIED.as_bytes());
        assert_eq!(open_bytes("m.txt", marked).expect("opens").sections[0].blocks[0].plain_text(), SIMPLIFIED);
        let mut wide = vec![0xFF, 0xFE];
        wide.extend(SIMPLIFIED.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(open_bytes("w.txt", wide).expect("opens").sections[0].blocks[0].plain_text(), SIMPLIFIED);
        let big: Vec<u8> = [0xFE, 0xFF].into_iter().chain(FRENCH.encode_utf16().flat_map(u16::to_be_bytes)).collect();
        assert_eq!(open_bytes("b.txt", big).expect("opens").sections[0].blocks[0].plain_text(), FRENCH);
        let unmarked: Vec<u8> = "Plain English text in sixteen bits, no mark.".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(detect(&unmarked).ok(), Some(UTF_16LE));
        // One byte gone wrong does not make a Chinese text something else.
        let mut spoiled = SIMPLIFIED.repeat(4).into_bytes();
        spoiled[40] = 0xFF;
        assert_eq!(detect(&spoiled).ok(), Some(UTF_8));
        assert!(matches!(open_bytes("bin.txt", vec![0, 1, 2, 3, 0, 0, 0, 9, 0xFF, 0xD8]), Err(Error::Unsupported(_))));
        assert!(matches!(open_bytes("empty.txt", Vec::new()), Err(Error::Damaged(_))));
        assert!(matches!(open_bytes("blank.txt", b" \n\n \r\n".to_vec()), Err(Error::Damaged(_))));
    }

    #[test]
    fn chinese_chapters() {
        let bytes = testkit::sample_gbk_txt();
        assert_eq!(format_of_bytes("novel.txt", &bytes), Some(Format::Text));
        let book = open_bytes("灯塔来信.txt", bytes).expect("opens");
        sound(&book);
        assert_eq!((book.title.as_str(), book.language.as_str()), ("灯塔来信", "zh"));
        let firsts: Vec<String> = book.sections.iter().map(|section| section.blocks[0].plain_text()).collect();
        assert_eq!(firsts, ["《灯塔来信》", "楔子", "第一卷 潮起", "第二章 铁皮盒子", "第二卷 潮落", "第四章 归处", "后记"]);
        assert_eq!(book.sections[2].blocks[0].kind, BlockKind::Heading(1));
        assert_eq!(book.sections[2].blocks[1].kind, BlockKind::Heading(2));
        assert_eq!(book.sections[2].blocks[1].plain_text(), "第一章 守灯的人");
        assert_eq!(book.sections[2].blocks.len(), 6);
        assert!(book.sections[2].blocks[2].plain_text().starts_with("海风从西边吹来"));
        let seen: Vec<(&str, u8, usize)> = book.outline.iter().map(|entry| (entry.title.as_str(), entry.depth, entry.section)).collect();
        assert_eq!(
            seen,
            [("楔子", 0, 1), ("第一卷 潮起", 0, 2), ("第一章 守灯的人", 1, 2), ("第二章 铁皮盒子", 1, 3), ("第二卷 潮落", 0, 4), ("第三章 没有鱼的船", 1, 4), ("第四章 归处", 1, 5), ("后记", 1, 6)]
        );
        assert_eq!(landing(&book, 2, &book.outline[2].anchor).plain_text(), "第一章 守灯的人");
    }

    #[test]
    fn headings_of_many_kinds() {
        let text = "Some words before.\n\nPROLOGUE\n\nIt began.\n\nChapter 1\n\nOne.\n\nCHAPTER IV\n\nFour.\n\nChapter Twelve: The Road\n\nTwelve.\n\nPart Two\n\nChapter 13. Onwards\n\nThirteen.\n\n# Marked\n\n## Smaller mark\n\ntext\n\n第十二回 风雪夜归人\n\n正文 第三百二十一章 重逢\n\n番外：夏天\n\n卷三 终局\n\n第1节 开端\n\n尾声\n\nEpilogue\n\nEnd.\n";
        let book = book_of(text, "t").expect("a book");
        let titles: Vec<&str> = book.outline.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(
            titles,
            ["PROLOGUE", "Chapter 1", "CHAPTER IV", "Chapter Twelve: The Road", "Part Two", "Chapter 13. Onwards", "Marked", "Smaller mark", "第十二回 风雪夜归人", "正文 第三百二十一章 重逢", "番外：夏天", "卷三 终局", "第1节 开端", "尾声", "Epilogue"]
        );
        let depth = |title: &str| book.outline.iter().find(|entry| entry.title == title).map(|entry| entry.depth);
        assert_eq!((depth("Part Two"), depth("Chapter 1"), depth("Marked"), depth("Smaller mark"), depth("卷三 终局"), depth("第1节 开端")), (Some(0), Some(1), Some(0), Some(1), Some(0), Some(2)));
    }

    #[test]
    fn what_is_no_heading() {
        let text = "第一次见到他的时候，天正在下雨。\n\n第二章的内容她已经忘了，只记得那盏灯。\n\nChapter 5 was the hardest one to write, he said, and nobody argued.\n\n前言不搭后语的人她见得多了，这个人却不一样。\n\n#hashtag\n\nPart of the problem was the weather.\n\n序\n";
        let book = book_of(text, "t").expect("a book");
        let titles: Vec<&str> = book.outline.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(titles, ["序"]);
    }

    #[test]
    fn broken_lines_are_joined() {
        let sentence = "The keeper climbed the ninety steps of the harbour light a little before the tide turned and trimmed the wick square as her grandmother had taught her to do.";
        let wrap = |text: &str, width: usize| -> String {
            let mut out = String::new();
            let mut line = 0;
            for word in text.split(' ') {
                if line > 0 && line + 1 + word.len() > width {
                    out.push('\n');
                    line = 0;
                } else if line > 0 {
                    out.push(' ');
                    line += 1;
                }
                out.push_str(word);
                line += word.len();
            }
            out
        };
        let paragraph = format!("{sentence} {sentence} {sentence}");
        // Paragraphs parted by empty lines.
        let text = format!("Chapter 1\n\n{}\n\n{}\n\nShort line.\n\n{}\n", wrap(&paragraph, 64), wrap(&paragraph, 64), wrap(&paragraph, 64));
        let book = book_of(&text, "t").expect("a book");
        assert_eq!(texts(&book.sections[0]), ["Chapter 1", paragraph.as_str(), paragraph.as_str(), "Short line.", paragraph.as_str()]);
        // Paragraphs that start set in, and lines that end early.
        let text = format!("  {}\n  {}\nAn early end.\nAnother one.\n{}\n", wrap(&paragraph, 70), wrap(&paragraph, 70), wrap(&paragraph, 70));
        let book = book_of(&text, "t").expect("a book");
        assert_eq!(texts(&book.sections[0]), [paragraph.as_str(), paragraph.as_str(), "An early end.", "Another one.", paragraph.as_str()]);
        // Chinese: lines of twenty characters, joined without spaces.
        let chinese: String = SIMPLIFIED.repeat(3);
        let lines: Vec<String> = chinese.chars().collect::<Vec<char>>().chunks(20).map(|line| line.iter().collect()).collect();
        let text = format!("{}\n\n{}\n", lines.join("\n"), lines.join("\r\n"));
        let book = book_of(&text, "t").expect("a book");
        assert_eq!(texts(&book.sections[0]), [chinese.as_str(), chinese.as_str()]);
        // A word broken at its hyphen stays one word.
        let text = wrap(&paragraph, 64).replacen("\n", "-\n", 1);
        let book = book_of(&text, "t").expect("a book");
        assert_eq!(texts(&book.sections[0]), [paragraph.replacen("light a little", "light a-little", 1).as_str()]);
    }

    #[test]
    fn one_paragraph_a_line() {
        let text = "　　“今晚有船吗？”孩子问。\n　　“每天晚上都有船，”她说，“只是我们不一定看得见。”\n　　石阶一共九十级。\n\n\n　　她数过很多遍，从来没有数错，哪怕是在最黑的夜里，哪怕风把灯吹得几乎要灭，哪怕她自己也不相信还有船会来，她还是一级一级地数上去，再一级一级地数下来。\nShort.\nA much longer line of English prose that does not stop where a narrow column would have made it stop, because nobody broke it.\n";
        let book = book_of(text, "t").expect("a book");
        let seen = texts(&book.sections[0]);
        assert_eq!(seen.len(), 6);
        assert_eq!(seen[0], "“今晚有船吗？”孩子问。");
        assert_eq!(seen[4], "Short.");
        assert!(book.outline.is_empty());
        // Old Macintosh line ends.
        let book = book_of("one\rtwo\rthree", "t").expect("a book");
        assert_eq!(texts(&book.sections[0]), ["one", "two", "three"]);
    }

    #[test]
    fn a_long_novel_opens() {
        let mut text = String::new();
        for chapter in 1..=300 {
            text.push_str(&format!("第{chapter}章 夜\n\n"));
            for _ in 0..40 {
                text.push_str("　　海风从西边吹来，带着盐和铁锈的味道。她把灯芯剪齐，又添了半壶油，然后在日志上写下今天的日期和风向。\n");
            }
        }
        let bytes = GBK.encode(&text).0.into_owned();
        assert!(bytes.len() > 1 << 20);
        let book = open_bytes("long.txt", bytes).expect("opens");
        assert_eq!((book.sections.len(), book.outline.len()), (300, 300));
        assert_eq!(book.sections[299].blocks.len(), 41);
    }

    #[test]
    fn a_text_cut_anywhere_still_reads() {
        let bytes = testkit::sample_gbk_txt();
        for at in 1..bytes.len() {
            if let Ok(book) = open_bytes("cut.txt", bytes[..at].to_vec()) {
                sound(&book);
            }
        }
        spoil("spoiled.txt", &bytes);
    }
}

mod fictionbook {
    use super::*;

    fn checks(book: &Book) {
        sound(book);
        assert_eq!((book.title.as_str(), book.author.as_str(), book.language.as_str()), ("Письма с маяка", "Вера Н. Орлова, second hand", "ru"));
        assert_eq!(book.sections.len(), 4);
        assert_eq!(texts(&book.sections[0]), ["Письма с маяка", "Свет не спрашивает, кто плывёт.", "Старая смотрительница"]);
        let front = &book.sections[0].blocks;
        assert_eq!(front[0].kind, BlockKind::Heading(1));
        assert!(front[1].quote && front[1].indent == 1);
        assert!(front[2].align == Align::End && front[2].spans[0].italic);

        let seen: Vec<(&str, u8, usize)> = book.outline.iter().map(|entry| (entry.title.as_str(), entry.depth, entry.section)).collect();
        assert_eq!(seen, [("Часть первая Осень", 0, 1), ("Письмо первое", 1, 1), ("Письмо второе", 1, 1), ("Часть вторая", 0, 2), ("Примечания", 0, 3)]);
        assert_eq!(book.outline[0].anchor, "");
        assert_eq!(landing(book, 1, &book.outline[1].anchor).plain_text(), "Письмо первое");
        assert_eq!(landing(book, 1, &book.outline[2].anchor).plain_text(), "Письмо второе");

        let part = &book.sections[1].blocks;
        assert_eq!((part[0].kind, part[1].kind, part[2].kind), (BlockKind::Heading(1), BlockKind::Heading(1), BlockKind::Heading(2)));
        assert_eq!(part[0].anchors, ["part1"]);
        assert!(span(book, "западный").italic && span(book, "горит").bold && span(book, "девяносто одна").strike && span(book, "ветер 7 м/с").code);
        let (_, formula) = block(book, "H2O");
        assert!(formula.spans.iter().any(|span| span.text == "2" && span.script == Script::Subscript));
        assert!(formula.spans.iter().any(|span| span.text == "2" && span.script == Script::Superscript));
        let note = span(book, "[1]");
        assert_eq!((note.link.clone(), note.script), (place(3, "note1"), Script::Superscript));
        assert_eq!(landing(book, 3, "note1").plain_text(), "1");
        assert_eq!(texts(&book.sections[3]), ["Примечания", "1", "Особенно ржаной."]);

        assert_eq!(block(book, "* * *").1.kind, BlockKind::Heading(3));
        let (_, cited) = block(book, "Маяк — это обещание");
        assert!(cited.quote && cited.indent == 1);
        let (_, verse) = block(book, "Вода приходит в свой черёд");
        assert_eq!((verse.indent, verse.align, verse.plain_text().as_str()), (1, Align::Start, "Вода приходит в свой черёд,"));
        assert!(block(book, "Прилив").1.spans[0].bold);
        assert_eq!(block(book, "Час │").1.plain_text(), "Час │ Вода");
        assert_eq!(span(book, "сайте").link, Some(Target::Url("https://example.org/lighthouse".into())));
        assert_eq!(span(book, "в первом письме").link, place(1, "letter1"));
        assert_eq!(landing(book, 1, "letter1").plain_text(), "Письмо первое");

        assert_eq!(book.pictures.len(), 2);
        assert_eq!(book.cover, Some(0));
        assert_eq!(book.pictures.name(1), "seal.png");
        for index in 0..2 {
            assert!(book.pictures.bytes(index).is_some_and(|bytes| bytes.starts_with(PNG) && bytes.ends_with(b"IEND\xAE\x42\x60\x82")));
        }
        assert!(book.sections[1].blocks.iter().any(|block| block.kind == BlockKind::Picture(1)));
        assert!(block(book, "Сегодня пришла лодка").1.spans.iter().any(|span| span.picture == Some(1)));
        assert_eq!(texts(&book.sections[2]), ["Часть вторая", "Зима наступила за одну ночь."]);
    }

    #[test]
    fn in_every_dress() {
        let plain = testkit::sample_fb2();
        assert_eq!(format_of_bytes("no-name", &plain), Some(Format::Fb2));
        checks(&open_bytes("sample.fb2", plain.clone()).expect("opens"));

        let cyrillic = encoding_rs::WINDOWS_1251.encode(&testkit::fb2_text("windows-1251")).0.into_owned();
        assert!(std::str::from_utf8(&cyrillic).is_err());
        checks(&open_bytes("cp1251.fb2", cyrillic.clone()).expect("opens in windows-1251"));

        let zipped = Zip::default().deflated("book.fb2", &cyrillic).finish();
        assert_eq!(format_of_bytes("book.fb2.zip", &zipped), Some(Format::Fb2));
        assert_eq!(format_of_bytes("book.zip", &zipped), Some(Format::Fb2));
        checks(&open_bytes("book.fbz", zipped).expect("opens from an archive"));

        let mut wide = vec![0xFF, 0xFE];
        wide.extend(testkit::fb2_text("utf-16").encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(format_of_bytes("wide.bin", &wide), Some(Format::Fb2));
        checks(&open_bytes("wide.fb2", wide).expect("opens in UTF-16"));
    }

    #[test]
    fn from_a_file_the_pictures_are_read_late() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("test-files");
        std::fs::create_dir_all(&folder).expect("a folder for test files");
        let path = folder.join("late.fb2");
        std::fs::write(&path, encoding_rs::WINDOWS_1251.encode(&testkit::fb2_text("windows-1251")).0).expect("written");
        assert_eq!(crate::format_of(&path), Some(Format::Fb2));
        let book = crate::open(&path).expect("opens");
        checks(&book);
        // With the file gone the text is still there; its pictures are not.
        let other = folder.join("gone.fb2");
        std::fs::write(&other, testkit::sample_fb2()).expect("written");
        let book = crate::open(&other).expect("opens");
        std::fs::write(&other, b"short").expect("written over");
        assert_eq!(book.pictures.bytes(0), None);
        assert_eq!(book.pictures.len(), 2);
        let _ = std::fs::remove_file(&other);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn cut_short_or_spoiled() {
        // What follows the book's last tag is nothing: a file cut there is whole.
        let plain = testkit::sample_fb2().trim_ascii_end().to_vec();
        cut_and_spoil("sample.fb2", &plain, 5);
        cut_and_spoil("sample.fbz", &Zip::default().deflated("book.fb2", &plain).finish(), 11);
        assert!(matches!(open_bytes("x.fb2", b"<FictionBook><description/></FictionBook>".to_vec()), Err(Error::Damaged(_))));
        assert!(matches!(open_bytes("x.fb2", b"<FictionBook><body></body></FictionBook>".to_vec()), Err(Error::Damaged(_))));
        assert!(matches!(open_bytes("x.fb2", b"not a book at all".to_vec()), Err(Error::Damaged(_))));
    }
}

mod comics {
    use super::*;
    use crate::comic::natural;
    use std::cmp::Ordering;

    #[test]
    fn pages_in_the_order_of_their_names() {
        let data = testkit::sample_cbz();
        assert_eq!(format_of_bytes("no-name", &data), Some(Format::Comic));
        let book = open_bytes("box.cbz", data).expect("opens");
        sound(&book);
        assert_eq!((book.kind, book.title.as_str(), book.author.as_str(), book.language.as_str()), (Kind::Pictures, "The Tin Box", "Ultra Reader Samples", "en"));
        assert_eq!(book.sections.len(), 3);
        let names: Vec<String> = (0..3).map(|index| book.pictures.name(index)).collect();
        assert_eq!(names, ["pages/page1.png", "pages/page2.png", "pages/page10.png"]);
        for (index, section) in book.sections.iter().enumerate() {
            assert_eq!(section.blocks.len(), 1);
            assert_eq!(section.blocks[0].kind, BlockKind::Picture(index));
            assert!(book.pictures.bytes(index).is_some_and(|bytes| bytes.starts_with(PNG)));
        }
        assert_eq!(book.pictures.bytes(0), Some(testkit::plate(90, 135, [38, 70, 110])));
        assert_eq!(book.cover, Some(0));
        assert!(book.outline.is_empty());
    }

    #[test]
    fn titles_folders_and_locks() {
        let page = testkit::plate(8, 8, [1, 2, 3]);
        let data = Zip::default().stored("b/2.jpg", &page).stored("a/10.JPG", &page).stored("a/9.jpeg", &page).stored("cover.webp", &page).finish();
        let book = open_bytes("My Comic v02.cbz", data).expect("opens");
        assert_eq!(book.title, "My Comic v02");
        let names: Vec<String> = (0..4).map(|index| book.pictures.name(index)).collect();
        assert_eq!(names, ["cover.webp", "a/9.jpeg", "a/10.JPG", "b/2.jpg"]);
        let chapters: Vec<(&str, usize)> = book.outline.iter().map(|entry| (entry.title.as_str(), entry.section)).collect();
        assert_eq!(chapters, [("a", 1), ("b", 3)]);

        let locked = Zip::default().locked("1.png", &page).finish();
        assert!(matches!(open_bytes("locked.cbz", locked), Err(Error::Protected)));
        let empty = Zip::default().stored("readme.txt", b"no pictures").finish();
        assert!(matches!(open_bytes("empty.cbz", empty), Err(Error::Damaged(_))));
    }

    #[test]
    fn other_archives_are_named() {
        let rar = b"Rar!\x1A\x07\x01\x00 and so on".to_vec();
        let error = open_bytes("comic.cbr", rar.clone()).err().expect("no RAR");
        assert!(matches!(&error, Error::Unsupported(what) if what.contains("RAR comics")));
        assert!(error.to_string().contains("RAR comics (CBR) are not supported"));
        assert_eq!(format_of_bytes("comic.cbr", &rar), None);
        assert!(matches!(open_bytes("comic.cb7", b"7z\xBC\xAF\x27\x1C....".to_vec()), Err(Error::Unsupported(_))));
        assert!(matches!(open_bytes("paper.pdf", b"%PDF-1.7 ...".to_vec()), Err(Error::Unsupported(_))));
        assert!(matches!(open_bytes("what.xyz", b"nothing known".to_vec()), Err(Error::Unsupported(_))));
        // A comic named .cbr that is a ZIP archive opens.
        assert!(open_bytes("zip.cbr", testkit::sample_cbz()).is_ok());
    }

    #[test]
    fn natural_order() {
        let mut names = vec!["page10.png", "Page2.png", "page1.png", "page02b.png", "page2a.png", "10.png", "9.png", "ch2/1.png", "ch10/1.png", "a.png", "ch2/01.png"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["9.png", "10.png", "a.png", "page1.png", "Page2.png", "page2a.png", "page02b.png", "page10.png", "ch2/01.png", "ch2/1.png", "ch10/1.png"]);
        assert_eq!(natural("a1", "a01"), Ordering::Greater);
        assert_eq!(natural("x99999999999999999999999", "x100000000000000000000000"), Ordering::Less);
    }

    #[test]
    fn cut_short_or_spoiled() {
        cut_and_spoil("sample.cbz", &testkit::sample_cbz(), 3);
    }
}

mod mobipocket {
    use super::*;
    use crate::mobi::tests_support::{huff_round_trip, index_of, palmdoc_round_trip, trailing_bytes};
    use kit::{Older, Packing};

    fn older(packing: Packing, utf8: bool, index: bool) -> Vec<u8> {
        kit::older(&Older { packing, utf8, encryption: 0, index, paragraphs: 40 })
    }

    fn checks(book: &Book, utf8: bool, index: bool) {
        sound(book);
        assert_eq!(book.title, if utf8 { "The Tin Box · 铁皮盒子" } else { "The Tin Box" });
        assert_eq!((book.author.as_str(), book.language.as_str(), book.kind), ("Ultra Reader Samples", "en", Kind::Text));
        assert_eq!(book.sections.len(), 4);
        let front = &book.sections[0].blocks;
        assert_eq!(front[0].kind, BlockKind::Heading(1));
        assert_eq!(front[1].align, Align::Center);
        assert_eq!(front[1].plain_text(), if utf8 { "A story in two chapters, with a café 咖啡馆 and a naïve passenger." } else { "A story in two chapters, with a café and a naïve passenger." });
        assert_eq!(front[2].kind, BlockKind::Picture(0));
        assert_eq!(book.cover, Some(0));
        assert_eq!(book.pictures.bytes(0), Some(kit::pictures()[0].clone()));
        assert_eq!(texts(&book.sections[1]), ["Contents", "One: The Boat", "Two: The Passenger"]);

        // The paragraphs that were never closed are paragraphs all the same.
        let one = &book.sections[2];
        assert_eq!(one.blocks.len(), 2 + 80);
        assert_eq!(one.blocks[2].plain_text(), "Paragraph 1: the tide rose and the tide fell, and the lamp burned on over the harbour and the hills.");
        assert_eq!(one.blocks[81].plain_text(), "An unclosed paragraph follows it, 40.");
        assert!(span(book, "and").italic || one.blocks[1].spans.iter().any(|span| span.italic && span.text.contains("and")));

        // Links by offset lead to the blocks that stand there.
        let contents = &book.sections[1].blocks;
        let Some(Target::Place { section, anchor }) = &contents[1].spans[0].link else { panic!("the contents do not link") };
        assert_eq!((*section, landing(book, *section, anchor).plain_text().as_str()), (2, "One: The Boat"));
        let Some(Target::Place { section, anchor }) = &contents[2].spans[0].link else { panic!("the contents do not link") };
        assert_eq!((*section, landing(book, *section, anchor).plain_text().as_str()), (3, "Two: The Passenger"));
        let Some(Target::Place { section, anchor }) = &span(book, "Skip to the letter").link else { panic!("no link to the letter") };
        assert_eq!(*section, 3);
        assert!(landing(book, 3, anchor).plain_text().starts_with("The letter said only"));
        assert_eq!(span(book, "the tide tables").link, Some(Target::Url("https://example.org/tides".into())));
        let Some(Target::Place { section, anchor }) = &span(book, "Back to chapter one").link else { panic!("no link back") };
        assert_eq!((*section, landing(book, *section, anchor).kind), (2, BlockKind::Heading(2)));

        let (_, seal) = block(book, "He carried a tin box");
        assert!(seal.spans.iter().any(|span| span.picture == Some(1) && span.text == "[seal]"));
        assert_eq!(book.pictures.bytes(1), Some(kit::pictures()[1].clone()));
        assert!(span(book, "The letter").bold);

        let seen: Vec<(&str, u8, usize)> = book.outline.iter().map(|entry| (entry.title.as_str(), entry.depth, entry.section)).collect();
        if index {
            assert_eq!(seen, [("One: The Boat", 0, 2), ("Two: The Passenger", 0, 3), ("The letter", 1, 3)]);
            assert!(landing(book, 3, &book.outline[2].anchor).plain_text().starts_with("The letter said only"));
        } else {
            assert_eq!(seen, [("One: The Boat", 0, 2), ("Two: The Passenger", 1, 3)]);
        }
    }

    #[test]
    fn every_packing_and_encoding() {
        for packing in [Packing::Plain, Packing::PalmDoc, Packing::Huff] {
            for utf8 in [false, true] {
                for index in [false, true] {
                    let data = older(packing, utf8, index);
                    assert_eq!(format_of_bytes("nameless", &data), Some(Format::Mobi));
                    let book = open_bytes("box.mobi", data).unwrap_or_else(|error| panic!("{error}"));
                    checks(&book, utf8, index);
                }
            }
        }
    }

    #[test]
    fn without_contents_the_headings_serve() {
        let template = "<html><body><h1>Book</h1><p>Start.</p><mbp:pagebreak/><h2>First</h2><p>One.</p><mbp:pagebreak/><h2>Second</h2><p>Two.</p><h3>Within</h3><p>Three.</p></body></html>";
        let texts = kit::text_records(template.as_bytes(), Packing::PalmDoc);
        let mut records = vec![Vec::new()];
        records.extend(texts.iter().cloned());
        records[0] = kit::Record0 {
            packing: Packing::PalmDoc,
            text_length: template.len(),
            text_records: texts.len(),
            encryption: 0,
            utf8: false,
            version: 6,
            locale: 4,
            first_image: u32::MAX,
            huff_first: 0,
            huff_count: 0,
            ncx: u32::MAX,
            flows: u32::MAX,
            fragments: u32::MAX,
            skeletons: u32::MAX,
            title: Vec::new(),
            exth: Vec::new(),
        }
        .bytes();
        records.push(b"\xE9\x8E\x0D\x0A".to_vec());
        let book = open_bytes("plain.prc", kit::palm_db("A_Plain_Name", b"BOOKMOBI", &records)).expect("opens");
        sound(&book);
        assert_eq!((book.title.as_str(), book.language.as_str(), book.cover), ("A Plain Name", "zh", None));
        let seen: Vec<(&str, u8, usize)> = book.outline.iter().map(|entry| (entry.title.as_str(), entry.depth, entry.section)).collect();
        assert_eq!(seen, [("Book", 0, 0), ("First", 1, 1), ("Second", 1, 2), ("Within", 2, 2)]);
        assert_eq!(landing(&book, 2, &book.outline[3].anchor).plain_text(), "Within");
    }

    #[test]
    fn protection_and_other_databases() {
        let locked = kit::older(&Older { packing: Packing::PalmDoc, utf8: true, encryption: 2, index: true, paragraphs: 3 });
        assert!(matches!(open_bytes("locked.azw", locked), Err(Error::Protected)));
        assert_eq!(Error::Protected.to_string(), "The book is protected by DRM and cannot be opened.");

        let notes = "Harbour notes\n\nThe tide tables are pinned inside the door.\nSecond line of the notes, a little longer than the first one was.\n".repeat(90);
        let data = kit::palm_text(&notes);
        assert_eq!(format_of_bytes("notes.pdb", &data), Some(Format::Mobi));
        let book = open_bytes("notes.pdb", data).expect("a Palm text opens");
        sound(&book);
        assert_eq!(book.title, "Harbour Notes");
        assert_eq!(book.sections[0].blocks.len(), 270);

        let other = kit::palm_db("Addresses", b"DATAaddr", &[b"one".to_vec(), b"two!".to_vec()]);
        assert!(open_bytes("other.prc", other).is_err());
    }

    #[test]
    fn kf8() {
        for (name, data) in [("alone.azw3", kit::sample_azw3()), ("both.mobi", kit::both())] {
            assert_eq!(format_of_bytes("nameless", &data), Some(Format::Mobi));
            let book = open_bytes(name, data).unwrap_or_else(|error| panic!("{name}: {error}"));
            sound(&book);
            assert_eq!((book.title.as_str(), book.author.as_str(), book.language.as_str()), ("The Tin Box · KF8", "Ultra Reader Samples", "en"));
            assert_eq!(book.sections.len(), 2, "{name}");
            assert_eq!(texts(&book.sections[0]), ["Chapter One · 第一章", "Maren lit the lamp. Go to chapter two, or to a place deep inside it.", "A second fragment of the first page.", ""]);
            let first = &book.sections[0].blocks;
            // The style sheet is a flow of its own.
            assert_eq!((first[0].kind, first[0].align), (BlockKind::Heading(1), Align::Center));
            assert!(first[2].spans[0].bold);
            assert_eq!(first[3].kind, BlockKind::Picture(0));
            assert_eq!(book.pictures.bytes(0), Some(kit::pictures()[0].clone()));
            assert_eq!(book.cover, Some(0));

            let Some(Target::Place { section, anchor }) = &span(&book, "Go to chapter two").link else { panic!("no link to chapter two") };
            assert_eq!((*section, landing(&book, *section, anchor).plain_text().as_str()), (1, "Chapter Two · 第二章"));
            let Some(Target::Place { section, anchor }) = &span(&book, "a place deep inside it").link else { panic!("no link to the deep place") };
            assert_eq!(*section, 1);
            assert!(landing(&book, 1, anchor).plain_text().starts_with("The deep place."));
            let Some(Target::Place { section, anchor }) = &span(&book, "back").link else { panic!("no link back") };
            assert_eq!((*section, landing(&book, *section, anchor).plain_text().as_str()), (0, "Chapter One · 第一章"));
            assert_eq!(span(&book, "Out").link, Some(Target::Url("https://example.org/".into())));
            assert_eq!(texts(&book.sections[1])[1], "海面平得像一块没有写字的石板。");

            let seen: Vec<(&str, u8, usize)> = book.outline.iter().map(|entry| (entry.title.as_str(), entry.depth, entry.section)).collect();
            assert_eq!(seen, [("Chapter One · 第一章", 0, 0), ("Chapter Two · 第二章", 0, 1), ("The deep place", 1, 1)]);
            assert!(landing(&book, 1, &book.outline[2].anchor).plain_text().starts_with("The deep place."));
        }
        // The same book packed with a dictionary.
        let mut records = kit::newer_records(Packing::Plain);
        records.push(b"\xE9\x8E\x0D\x0A".to_vec());
        let book = open_bytes("plain.azw3", kit::palm_db("x", b"BOOKMOBI", &records)).expect("opens unpacked");
        assert_eq!(book.sections.len(), 2);
    }

    #[test]
    fn packing_round_trips() {
        let text = "the lamp and the keeper and the lamp again; the tide, the lamp, and the theatre of the harbour. ".repeat(30) + "末尾 ÿ \u{1} \u{8} é";
        assert_eq!(palmdoc_round_trip(text.as_bytes()), text.as_bytes());
        assert_eq!(huff_round_trip(text.as_bytes()), text.as_bytes());
        let every: Vec<u8> = (0..=255u8).cycle().take(3000).collect();
        assert_eq!(palmdoc_round_trip(&every), every);
        assert_eq!(huff_round_trip(&every), every);
        // The bytes after the text of a record: an entry of five bytes, and two of a character.
        assert_eq!(trailing_bytes(b"text\xE4\xB8\x02xxxx\x85", 3), 8);
        assert_eq!(trailing_bytes(b"text\x00", 1), 1);
        assert_eq!(trailing_bytes(b"text", 0), 0);
        assert_eq!(trailing_bytes(b"", 0xFFFF), 0);
        assert_eq!(trailing_bytes(b"\xFF\xFF\xFF\xFF", 0xFFFF), 4);
    }

    #[test]
    fn indexes() {
        // A tag whose mask is two bits wide holds one value, two, or as many as fit a count of bytes.
        let table = [[1, 1, 3, 0], [6, 2, 12, 0], [9, 1, 16, 0], [0, 0, 0, 1]];
        let entries: Vec<kit::IndexEntry> = vec![
            (b"one".to_vec(), vec![(1, vec![5]), (6, vec![300, 70_000])]),
            (b"two".to_vec(), vec![(1, vec![1, 2]), (9, vec![4_000_000])]),
            (b"three".to_vec(), vec![(1, vec![1, 2, 3, 4, 5]), (6, vec![1, 2, 3, 4, 5, 6])]),
            (Vec::new(), Vec::new()),
        ];
        let (strings, at) = kit::index_strings(&["first", "second string"]);
        let index = index_of(kit::index_records(&table, &entries, Some(&strings))).expect("the index reads");
        assert_eq!(index.entries.len(), 4);
        for (read, (label, tags)) in index.entries.iter().zip(&entries) {
            assert_eq!(&read.label, label);
            for (tag, values) in tags {
                assert_eq!(read.tag(*tag), Some(values.as_slice()));
            }
        }
        assert_eq!(index.entries[1].tag(6), None);
        assert_eq!(index.string(at[1]), Some(&b"second string"[..]));
        assert_eq!(index.string(9999), None);
        // Cut anywhere, an index is an error and nothing worse.
        let records = kit::index_records(&table, &entries, Some(&strings));
        for record in 0..2 {
            for cut in 0..records[record].len() {
                let mut copy = records.clone();
                copy[record].truncate(cut);
                let _ = index_of(copy);
            }
        }
    }

    #[test]
    fn cut_short_or_spoiled() {
        cut_and_spoil("sample.mobi", &kit::sample_mobi(), 3);
        cut_and_spoil("sample.azw3", &kit::sample_azw3(), 3);
        cut_and_spoil("both.mobi", &kit::both(), 13);
        cut_and_spoil("huff.mobi", &older(Packing::Huff, true, true), 17);
        cut_and_spoil("notes.pdb", &kit::palm_text(&"A line of notes about the harbour.\n".repeat(200)), 5);
    }
}

#[test]
fn what_the_crate_says_of_itself() {
    assert_eq!(crate::EXTENSIONS, ["epub", "fb2", "fbz", "mobi", "azw", "azw3", "prc", "txt", "cbz", "cbt", "html", "htm", "xhtml", "md", "markdown", "docx", "docm", "odt"]);
    for (name, format) in [("a.epub", Format::Epub), ("a.FB2", Format::Fb2), ("a.fb2.zip", Format::Fb2), ("a.fbz", Format::Fb2), ("a.mobi", Format::Mobi), ("a.azw", Format::Mobi), ("a.AZW3", Format::Mobi), ("a.prc", Format::Mobi), ("a.txt", Format::Text), ("a.cbz", Format::Comic)] {
        assert_eq!(format_of_bytes(name, b"nothing that tells"), Some(format), "{name}");
    }
    assert_eq!(format_of_bytes("a.pdf", b"nothing that tells"), None);
    assert_eq!(format_of_bytes("epub", b""), None);
    assert_eq!(crate::format_of(std::path::Path::new("/no/such/file.epub")), None);
    assert!(matches!(crate::open(std::path::Path::new("/no/such/file.epub")), Err(Error::Io(_))));
    assert!(matches!(crate::open(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))), Err(Error::Io(_))));
    assert_eq!(Error::Damaged("the ZIP archive is broken: it is too short".into()).to_string(), "The book is damaged: the ZIP archive is broken: it is too short.");
    fn shared<T: Send + Sync>() {}
    shared::<Book>();
    shared::<Error>();
}

#[test]
fn the_samples_on_disk_are_the_samples() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/books");
    let samples = [
        ("sample.epub", testkit::sample_epub(), Format::Epub),
        ("sample.fb2", testkit::sample_fb2(), Format::Fb2),
        ("sample-gbk.txt", testkit::sample_gbk_txt(), Format::Text),
        ("sample.mobi", kit::sample_mobi(), Format::Mobi),
        ("sample.azw3", kit::sample_azw3(), Format::Mobi),
        ("sample.cbz", testkit::sample_cbz(), Format::Comic),
    ];
    for (name, data, format) in samples {
        let path = folder.join(name);
        let Ok(on_disk) = std::fs::read(&path) else {
            // The samples are written by the example; without them there is nothing to compare.
            continue;
        };
        assert_eq!(on_disk, data, "{name} is not what the example writes now: run it again");
        assert_eq!(crate::format_of(&path), Some(format));
        let book = crate::open(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
        sound(&book);
        for index in 0..book.pictures.len() {
            assert!(book.pictures.bytes(index).is_some_and(|bytes| bytes.starts_with(PNG)), "{name}: picture {index}");
        }
    }
}

mod pages_and_right_to_left {
    use super::*;

    #[test]
    fn a_page_of_html_with_a_picture_beside_it() {
        let folder = std::env::temp_dir().join(format!("ultra-book-page-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("art")).unwrap();
        std::fs::write(folder.join("art/one two.png"), testkit::cover_picture()).unwrap();
        std::fs::write(folder.join("page.html"), "<html lang='he' ><head><title>My &amp; page</title><meta name=Author content='A. Writer'></head>\
            <body><h1 id=top>One</h1><p>Text <a href='#top'>up</a></p><img src='art/one%20two.png'><img src='../../etc/x.png'><img src='http://a.b/c.png'><h2>Two</h2><p>More</p></body></html>").unwrap();
        let book = crate::open(&folder.join("page.html")).unwrap();
        assert_eq!((book.title.as_str(), book.author.as_str(), book.language.as_str(), book.right_to_left), ("My & page", "A. Writer", "he", true));
        assert_eq!(book.outline.iter().map(|entry| (entry.title.as_str(), entry.depth)).collect::<Vec<_>>(), [("One", 0), ("Two", 1)]);
        assert_eq!(book.pictures.len(), 1);
        assert_eq!(book.pictures.bytes(0), Some(testkit::cover_picture()));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn markdown_reads_as_what_it_stands_for() {
        let text = "---\ntitle: x\n---\n# The *Guide*\n\nSome `code` and **bold**.\n\n- [x] done\n- [ ] open\n\n## Table\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
        let book = open_bytes("guide.md", text.as_bytes().to_vec()).unwrap();
        assert_eq!(book.title, "The Guide");
        assert_eq!(book.outline.len(), 2);
        let lines = plain(&book.sections[0].blocks);
        assert!(lines.iter().any(|line| line == "Some code and bold."), "{lines:?}");
        assert!(lines.iter().any(|line| line.contains("\u{2611} done")) && lines.iter().any(|line| line.contains("\u{2610} open")), "{lines:?}");
        assert!(!lines.iter().any(|line| line.contains("title: x")), "{lines:?}");
    }

    /// The parser of Markdown took such a rule for facts about the text, and failed at the list.
    #[test]
    fn markdown_may_begin_with_a_rule() {
        for text in ["---\n\n- [ ] later\n", "---\n\nToday\n\n- one\n- two\n", "+++\n\n1. later"] {
            let book = open_bytes("notes.md", text.as_bytes().to_vec()).unwrap();
            let lines = plain(&book.sections[0].blocks);
            assert!(lines.iter().any(|line| line.contains("later") || line.contains("two")), "{lines:?}");
        }
    }

    fn tar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut entry = |name: &str, kind: u8, data: &[u8]| {
            let mut header = [0u8; 512];
            header[..name.len().min(100)].copy_from_slice(&name.as_bytes()[..name.len().min(100)]);
            header[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
            header[156] = kind;
            header[257..263].copy_from_slice(b"ustar\0");
            out.extend_from_slice(&header);
            out.extend_from_slice(data);
            out.resize(out.len().next_multiple_of(512), 0);
        };
        for (name, data) in files {
            if name.len() > 100 {
                entry("././@LongLink", b'L', name.as_bytes());
            }
            entry(name, b'0', data);
        }
        out.extend_from_slice(&[0; 1024]);
        out
    }

    #[test]
    fn a_comic_in_a_tape_archive() {
        let long = format!("{}/10.png", "x".repeat(120));
        let picture = testkit::cover_picture();
        let info = b"<ComicInfo><Title>T</Title><Manga>YesAndRightToLeft</Manga></ComicInfo>";
        let data = tar(&[(&long, &picture), ("a/2.png", b"two"), ("ComicInfo.xml", info), ("a/1.png", b"one")]);
        let book = open_bytes("comic.cbt", data.clone()).unwrap();
        assert_eq!((book.title.as_str(), book.right_to_left, book.sections.len()), ("T", true, 3));
        assert_eq!((book.pictures.bytes(0), book.pictures.bytes(2)), (Some(b"one".to_vec()), Some(picture)));
        assert_eq!(format_of_bytes("anything", &data), Some(Format::Comic));
        for end in [100, 700, 1100, 1600, data.len() - 1500] {
            let _ = open_bytes("cut.cbt", data[..end].to_vec());
        }
    }

    #[test]
    fn an_epub_says_which_way_its_pages_go() {
        let mut files = testkit::epub_files();
        assert!(!open_bytes("a.epub", testkit::zip_of(&files)).unwrap().right_to_left);
        let package = files.iter_mut().find(|file| file.0.ends_with(".opf")).unwrap();
        let text = String::from_utf8(package.1.clone()).unwrap().replace("<spine", "<spine page-progression-direction=\"rtl\"");
        package.1 = text.into_bytes();
        assert!(open_bytes("a.epub", testkit::zip_of(&files)).unwrap().right_to_left);
    }
}

fn docx() -> Vec<u8> {
    let text = r#"<?xml version="1.0"?><w:document xmlns:w="w" xmlns:r="r" xmlns:a="a" xmlns:m="m" xmlns:mc="mc"><w:body>
<w:p><w:pPr><w:pStyle w:val="Titel"/></w:pPr><w:r><w:t>A Report</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="TOC1"/></w:pPr><w:r><w:t>First part 3</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Kop1"/></w:pPr><w:bookmarkStart w:id="0" w:name="one"/><w:r><w:t>First part</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Plain, </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>bold &amp; </w:t></w:r><w:r><w:rPr><w:i w:val="0"/><w:vanish/></w:rPr><w:t>hidden</w:t></w:r><w:del><w:r><w:t>gone</w:t></w:r></w:del><w:ins><w:r><w:t>new</w:t></w:r></w:ins><w:r><w:footnoteReference w:id="2"/></w:r></w:p>
<w:p><w:hyperlink r:id="r1"><w:r><w:t>outside</w:t></w:r></w:hyperlink><w:hyperlink w:anchor="one"><w:r><w:t>inside</w:t></w:r></w:hyperlink></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>third</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>below</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>fourth</w:t></w:r></w:p>
<w:p><w:r><w:t>Between</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="4"/></w:numPr></w:pPr><w:r><w:t>fifth</w:t></w:r></w:p>
<w:p><w:r><mc:AlternateContent><mc:Choice><w:drawing><a:blip r:embed="r2"/><w:txbxContent><w:p><w:r><w:t>Box one</w:t></w:r></w:p></w:txbxContent><w:txbxContent><w:p><w:r><w:t>Box two</w:t></w:r></w:p></w:txbxContent></w:drawing></mc:Choice><mc:Fallback><w:pict><w:txbxContent><w:p><w:r><w:t>Box one</w:t></w:r></w:p></w:txbxContent></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>left</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>right</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><m:oMath><m:f><m:num><m:r><m:t>a+b</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f><m:r><m:t>=</m:t></m:r><m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>n</m:t></m:r></m:sup></m:sSup></m:oMath></w:p>
</w:body></w:document>"#;
    let styles = r#"<w:styles xmlns:w="w"><w:style w:styleId="Kop1"><w:name w:val="heading 1"/><w:rPr><w:b/></w:rPr></w:style><w:style w:styleId="Titel"><w:name w:val="Title"/></w:style><w:style w:styleId="TOC1"><w:name w:val="toc 1"/></w:style></w:styles>"#;
    let numbers = r#"<w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="9"><w:lvl w:ilvl="0"><w:start w:val="3"/><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:num w:numId="4"><w:abstractNumId w:val="9"/></w:num></w:numbering>"#;
    let notes = r#"<w:footnotes xmlns:w="w"><w:footnote w:id="0"><w:p/></w:footnote><w:footnote w:id="2"><w:p><w:r><w:t>What the note says</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
    let relations = r#"<Relationships><Relationship Id="r1" Target="https://example.org/a" TargetMode="External"/><Relationship Id="r2" Target="media/image1.png"/></Relationships>"#;
    let about = r#"<cp:coreProperties xmlns:dc="dc"><dc:title>Of the core</dc:title><dc:creator>Ada</dc:creator></cp:coreProperties>"#;
    testkit::zip_of(&[
        ("[Content_Types].xml", b"<Types/>".to_vec()), ("word/document.xml", text.into()), ("word/styles.xml", styles.into()), ("word/numbering.xml", numbers.into()),
        ("word/footnotes.xml", notes.into()), ("word/_rels/document.xml.rels", relations.into()), ("docProps/core.xml", about.into()),
        ("word/media/image1.png", testkit::plate(8, 8, [1, 2, 3])),
    ])
}

fn odt() -> Vec<u8> {
    let content = r#"<office:document-content xmlns:office="o" xmlns:text="t"><office:automatic-styles><style:style style:name="T1"><style:text-properties fo:font-weight="bold"/></style:style><text:list-style style:name="L1"><text:list-level-style-number text:level="1" style:num-format="1"/></text:list-style></office:automatic-styles><office:body><office:text>
<text:tracked-changes><text:p>Taken away</text:p></text:tracked-changes>
<text:h text:outline-level="2">First part</text:h><text:p>Plain,<text:s/><text:span text:style-name="T1">bold</text:span><text:note><text:note-citation>1</text:note-citation><text:note-body><text:p>What the note says</text:p></text:note-body></text:note></text:p>
<text:list text:style-name="L1"><text:list-item><text:p>one</text:p></text:list-item><text:list-item><text:p>two</text:p></text:list-item></text:list>
<table:table><table:table-row><table:table-cell><text:p>left</text:p></table:table-cell><table:table-cell><text:p>right</text:p></table:table-cell></table:table-row></table:table>
<text:p><draw:frame><draw:image xlink:href="Pictures/1.png"/></draw:frame></text:p></office:text></office:body></office:document-content>"#;
    testkit::zip_of(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text".to_vec()), ("content.xml", content.into()), ("Pictures/1.png", testkit::plate(8, 8, [1, 2, 3])),
        ("meta.xml", br#"<office:meta xmlns:dc="dc"><meta:initial-creator>Ada</meta:initial-creator></office:meta>"#.to_vec()),
    ])
}

#[test]
fn documents_of_word_processors_are_read() {
    let lines = |book: &Book| -> Vec<String> {
        book.sections.iter().flat_map(|section| &section.blocks).map(|block| {
            let kind = match block.kind { BlockKind::Heading(level) => format!("h{level} "), BlockKind::Picture(_) => "picture".to_owned(), BlockKind::PageBreak => "page".to_owned(), _ => String::new() };
            format!("{kind}{}{}{}", block.marker, if block.marker.is_empty() { "" } else { " " }, block.plain_text())
        }).collect()
    };
    let word = open_bytes("report.docx", docx()).unwrap();
    assert_eq!((word.title.as_str(), word.author.as_str(), word.outline.len()), ("Of the core", "Ada", 2));
    let found = lines(&word);
    let wanted = ["h1 A Report", "h1 First part", "Plain, bold & new1", "outsideinside", "3. third", "◦ below", "4. fourth", "Between", "5. fifth", "picture",
        "Box one", "Box two", "left │ right", "(a+b)/2=xn", "page", "[1] What the note says"];
    assert_eq!(found, wanted);
    let spans: Vec<_> = word.sections.iter().flat_map(|section| &section.blocks).flat_map(|block| &block.spans).collect();
    assert!(spans.iter().any(|span| span.bold && span.text == "bold & "), "{spans:?}");
    assert!(spans.iter().any(|span| span.link == Some(Target::Url("https://example.org/a".into()))));
    let places = spans.iter().filter(|span| matches!(span.link, Some(Target::Place { .. }))).count();
    assert_eq!(places, 3, "the bookmark, the note and the way back");

    let open = open_bytes("report.odt", odt()).unwrap();
    assert_eq!((open.title.as_str(), open.author.as_str(), open.outline.len()), ("report", "Ada", 1));
    assert_eq!(lines(&open), ["h2 First part", "Plain,\u{a0}bold1", "1. one", "2. two", "left │ right", "picture", "page", "[1] What the note says"]);

    // Cut short or without its text, a document is no reason to stop.
    for data in [docx(), odt()] {
        for end in (0..data.len()).step_by(97) {
            let _ = open_bytes("x.docx", data[..end].to_vec());
        }
    }
    assert!(open_bytes("x.docx", testkit::zip_of(&[("word/document.xml", b"<w:document/>".to_vec())])).is_err());
}

#[test]
fn what_lies_within_itself_is_read_once() {
    let text = |book: &Book| book.sections.iter().flat_map(|section| &section.blocks).map(|block| format!("{} {}", block.marker, block.plain_text()).trim().to_owned())
        .collect::<Vec<_>>().join("|");
    let odt = |content: String| open_bytes("x.odt", testkit::zip_of(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text".to_vec()),
        ("content.xml", format!("<office:document-content xmlns:office=\"o\"><office:body><office:text>{content}</office:text></office:body></office:document-content>").into()),
    ])).unwrap();
    let nested = |deep: usize| format!("{}<text:p>core</text:p>{}", "<table:table><table:table-row><table:table-cell>".repeat(deep), "</table:table-cell></table:table-row></table:table>".repeat(deep));
    assert_eq!(text(&odt(nested(2))).matches("core").count(), 1);
    // With twice the work for each, this would never end.
    odt(nested(60));
    odt(format!("{}{}", "<text:p><text:note><text:note-body>".repeat(60), "</text:note-body></text:note></text:p>".repeat(60)));

    let docx = |body: &str, numbers: String, relations: &str| open_bytes("x.docx", testkit::zip_of(&[
        ("word/document.xml", format!("<w:document><w:body>{body}</w:body></w:document>").into()), ("word/numbering.xml", numbers.into()),
        ("word/_rels/document.xml.rels", relations.into()), ("word/media/1.png", testkit::plate(8, 8, [1, 2, 3])), ("word/media/2.png", testkit::plate(8, 8, [4, 2, 3])),
    ])).unwrap();
    docx(&format!("{}<w:p><w:r><w:t>x</w:t></w:r></w:p>{}", "<w:tbl><w:tr><w:sdt><w:tc>".repeat(45), "</w:tc></w:sdt></w:tr></w:tbl>".repeat(45)), String::new(), "");

    // Many lists that share many levels, and a list that begins anew right after another.
    let levels: String = (0..3000).map(|level| format!("<w:lvl w:ilvl=\"{level}\"><w:numFmt w:val=\"decimal\"/></w:lvl>")).collect();
    let lists: String = (0..3000).map(|list| format!("<w:num w:numId=\"{list}\"><w:abstractNumId w:val=\"1\"/></w:num>")).collect();
    let item = |list: usize, text: &str| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{list}\"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>");
    let book = docx(&[item(1, "a"), item(1, "b"), item(2, "c"), item(2, "d")].concat(), format!("<w:numbering><w:abstractNum w:abstractNumId=\"1\">{levels}</w:abstractNum>{lists}</w:numbering>"), "");
    assert_eq!(text(&book), "1. a|2. b|1. c|2. d");

    // A group of two pictures, and one in a text box.
    let relations = "<Relationships><Relationship Id=\"r1\" Target=\"media/1.png\"/><Relationship Id=\"r2\" Target=\"media/2.png\"/></Relationships>";
    let pictures = |body: &str| docx(body, String::new(), relations).sections.iter().flat_map(|section| &section.blocks)
        .map(|block| usize::from(matches!(block.kind, BlockKind::Picture(_))) + block.spans.iter().filter(|span| span.picture.is_some()).count()).sum::<usize>();
    assert_eq!(pictures("<w:p><w:r><w:drawing><a:blip r:embed=\"r1\"/><a:blip r:embed=\"r2\"/></w:drawing></w:r></w:p>"), 2);
    assert_eq!(pictures("<w:p><w:r><w:drawing><w:txbxContent><w:p><w:r><w:drawing><a:blip r:embed=\"r1\"/></w:drawing></w:r></w:p></w:txbxContent></w:drawing></w:r></w:p>"), 1);
}
