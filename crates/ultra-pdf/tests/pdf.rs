//! What `tests/ultrareader_tests.cpp` asks of the PDF reader, asked of this one.

use std::path::PathBuf;

use ultra_pdf::{
    Document, Engine, Image, MAXIMUM_IMAGE_PIXELS, MAXIMUM_IMAGE_SIDE, OpenFailure, PageColors, PagePoint, PixelOrder,
    apply_page_colors, shared, unicode, warm_up_renderer,
};

#[cfg(feature = "pdfium")]
use ultra_pdf::{Mark, MarkKind};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/data").join(name)
}

fn point(x: f32, y: f32) -> PagePoint {
    PagePoint::new(x, y)
}

#[test]
fn a_pdf_is_opened_and_drawn() {
    let document = Document::open(fixture("two-pages.pdf"), "").unwrap();
    assert_eq!(document.page_count(), 2, "PDF should contain two pages");
    assert_eq!(document.page_sizes().len(), 2, "PDF should expose both page sizes");
    let portrait = document.render(0, 400, 700, 0, 1.0, 1.0, PixelOrder::Bgra).unwrap();
    assert!(!portrait.pixels.is_empty());
    assert!(portrait.height > portrait.width, "Portrait page should be taller than wide");
    let landscape = document.render(0, 400, 700, 90, 1.0, 1.0, PixelOrder::Bgra).unwrap();
    assert!(!landscape.pixels.is_empty());
    assert!(landscape.width > landscape.height, "Rotated page should be wider than tall");
    // Warming up draws a page of its own and leaves the open document as it was.
    warm_up_renderer();
    assert!(document.render(0, 400, 700, 0, 1.0, 1.0, PixelOrder::Bgra).unwrap().pixels == portrait.pixels,
            "A page is drawn the same after the renderer was warmed up");

    // The same page with red first: the same picture, and opaque in both.
    let red_first = document.render(0, 400, 700, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap();
    assert!(red_first.pixels.len() == portrait.pixels.len() && red_first.order == PixelOrder::Rgba,
            "A page is drawn in the order of bytes asked for");
    assert_eq!(portrait.order, PixelOrder::Bgra);
    assert_eq!(portrait.pixels.len(), portrait.width as usize * portrait.height as usize * 4);
    for (blue, red) in portrait.pixels.as_chunks::<4>().0.iter().zip(red_first.pixels.as_chunks::<4>().0) {
        assert!(blue[0] == red[2] && blue[1] == red[1] && blue[2] == red[0] && blue[3] == 255 && red[3] == 255,
                "Both orders show the same opaque page");
    }

    let second = document.render(1, 400, 700, 0, 1.0, 1.0, PixelOrder::Bgra).unwrap();
    assert!(!second.pixels.is_empty(), "Second page should render");
    assert!(second.pixels != portrait.pixels, "Pages should have different content");

    // What is printed on a page is found inside its margins.
    let content = document.content_box(0).expect("a printed page has content");
    assert!(content.x > 0.02 && content.y > 0.02 && content.width < 0.96 && content.height < 0.96
                && content.x + content.width <= 1.0 && content.y + content.height <= 1.0,
            "The content of a page lies inside its margins");
    assert!(document.content_box(99).is_none(), "A page that does not exist has no content");

    // The fields of a form are drawn with the page.
    let form = Document::open(fixture("form.pdf"), "").unwrap();
    let filled = form.render(0, 400, 300, 0, 1.0, 1.0, PixelOrder::Bgra).unwrap();
    let (width, height) = (filled.width as usize, filled.height as usize);
    let at = ((height * 175 / 300) * width + width * 280 / 400) * 4;
    let field = &filled.pixels[at..at + 4];
    // pdfium-rs does not draw the fields of a form.
    assert!(cfg!(not(feature = "pdfium")) || field[0] > 180 && field[2] < 120, "A form field should be drawn in its own color");
    let red_first_form = form.render(0, 400, 300, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap();
    let red_first_field = &red_first_form.pixels[at..at + 4];
    assert!(red_first_field[2] == field[0] && red_first_field[0] == field[2] && red_first_field[3] == 255,
            "A form field keeps its color when red comes first");
    assert_eq!(filled.pixels[(10 * width + 10) * 4 + 2], 255, "The paper beside the field stays white");

    // A full screen of a large display, and a page enlarged four times.
    for (width, height) in [(2512, 3553), (3600, 5000), (30000, 200)] {
        let large = document.render(0, width, height, 0, 1.0, 2.0, PixelOrder::Bgra)
            .expect("A page too large to draw in full is drawn with fewer pixels");
        assert!(!large.pixels.is_empty());
        assert!(large.width as i32 <= MAXIMUM_IMAGE_SIDE && large.height as i32 <= MAXIMUM_IMAGE_SIDE
                    && large.width as usize * large.height as usize <= MAXIMUM_IMAGE_PIXELS * 101 / 100,
                "A drawn page stays within the limits");
        assert!((large.width as f32 / large.height as f32 - portrait.width as f32 / portrait.height as f32).abs() < 0.01,
                "A page with fewer pixels keeps its shape");
    }
    let missing = Document::open(fixture("missing.pdf"), "").expect_err("Missing PDF should fail");
    assert!(!missing.message.is_empty(), "Missing PDF should explain the error");
    assert_eq!(missing.to_string(), "找不到文件，或文件无法读取");
    assert_eq!(document.page_count(), 2, "A failed open should keep the open document");

    // A page that is not there, and the errors as the interface knows them.
    assert_eq!(document.render(2, 400, 700, 0, 1.0, 1.0, PixelOrder::Bgra).unwrap_err(), "没有可渲染的 PDF 页面");
    assert_eq!(document.render(-1, 400, 700, 0, 1.0, 1.0, PixelOrder::Bgra).unwrap_err(), "没有可渲染的 PDF 页面");
    let broken = Document::open(fixture("hand.rgb"), "").expect_err("pixels are no PDF");
    assert_eq!((broken.failure, broken.message.as_str()), (OpenFailure::Failed, "文件不是有效的 PDF，或 PDF 已损坏"));
    let empty = Document::open(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/no-pages.pdf"), "")
        .expect_err("a PDF without a page shows nothing");
    assert_eq!((empty.failure, empty.message.as_str()), (OpenFailure::Failed, "PDF 没有可以显示的页面"));
}

#[test]
fn the_content_of_a_pdf_is_read() {
    let document = Document::open(fixture("book.pdf"), "").unwrap();
    assert_eq!(document.title(), "Geometry 几何", "the title should be read as UTF-8");
    assert_eq!(document.path(), fixture("book.pdf"));
    let sizes = document.page_sizes();
    assert!(sizes.len() == 6 && sizes[4].width > sizes[4].height, "each page has its own size");

    let outline = document.outline();
    assert!(outline.len() == 6 && outline[2].title == "Spirals" && outline[2].depth == 1 && outline[2].page == 2,
            "the outline should keep its order, levels and pages");
    assert!(outline[3].title == "几何" && outline[3].depth == 0, "the outline should return to the upper level");

    assert!(document.search(0, "golden").is_empty() && document.search(1, "").is_empty(), "no match, no result");
    let matches = document.search(1, "GOLDEN");
    assert!(matches.len() == 1 && matches[0].text == "golden", "search should ignore the case");
    assert!(matches[0].before.ends_with("The ") && matches[0].after.starts_with(" ratio"),
            "a match should show its surroundings");
    assert_eq!(matches[0].rects.len(), 1, "one word is one rectangle");
    let word = matches[0].rects[0];
    // Drawn at 60 + "The " of 400 points across, 450 of 600 points up.
    assert!(word.x > 0.2 && word.x < 0.27 && word.y > 0.21 && word.y < 0.26 && word.width > 0.08,
            "a match should lie where the word is");
    assert_eq!(document.search(3, "五边形").len(), 1, "Chinese text can be found");
    assert!(document.search(99, "a").is_empty() && document.search(-1, "a").is_empty(), "a missing page has no text");

    let middle = point(word.x + word.width / 2.0, word.y + word.height / 2.0);
    assert_eq!(document.select(1, middle, middle, true).text, "golden", "a double click selects a word");
    let line = document.select(1, point(0.0, middle.y), point(1.0, middle.y), false);
    assert_eq!(line.text, "The golden ratio appears here", "a drag past both ends selects the line");
    assert_eq!(document.select(1, point(0.9, 0.5), point(0.0, middle.y), false).text, line.text,
               "a drag from below a line selects up to its end");
    assert_eq!(document.select(1, point(1.0, middle.y), point(0.0, middle.y), false).text, line.text,
               "a drag can go backwards");

    let rest = document.select(1, middle, point(2.0, 0.0), false);
    let whole = document.select(1, point(-1.0, 0.0), point(2.0, 0.0), false);
    assert!(rest.text.starts_with("den") || rest.text.starts_with("golden") || rest.text.contains("ratio"),
            "a selection can go on to the end of the page");
    assert!(whole.text.len() > rest.text.len() && whole.text.ends_with(&rest.text)
                && whole.text.contains("The golden ratio appears here"),
            "a whole page is selected from its start to its end");

    let inside = document.link_at(0, point(0.25, 0.49)).expect("a link can lead to a page");
    assert!(inside.page == 5 && inside.address.is_empty(), "a link can lead to a page");
    let outside = document.link_at(0, point(0.2, 0.575)).expect("a link can lead to a website");
    assert!(outside.page == -1 && outside.address == "https://example.com/book", "a link can lead to a website");
    assert!(document.link_at(0, point(0.9, 0.9)).is_none(), "an empty place is no link");
    assert!((0.0..=1.0).contains(&inside.y), "a link tells how far down its page it leads");
    let links = document.links(0);
    assert_eq!(links.iter().map(|placed| (placed.link.page, placed.link.address.as_str())).collect::<Vec<_>>(),
               [(5, ""), (-1, "https://example.com/book")], "the links of a page are listed");
    for placed in &links {
        let rect = &placed.rects[0];
        let there = document.link_at(0, point(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)).expect("a listed link is there");
        assert_eq!((there.page, there.address), (placed.link.page, placed.link.address.clone()), "a listed link is there");
    }
    assert!(document.links(99).is_empty(), "a page that is not there has no links");

    let locked = Document::open(fixture("locked.pdf"), "").expect_err("a locked PDF should ask for its password");
    assert!(locked.password_needed() && locked.failure == OpenFailure::PasswordMissing && locked.code() == 2);
    assert_eq!(locked.message, "需要密码才能打开这个 PDF");
    let wrong = Document::open(fixture("locked.pdf"), "wrong").expect_err("a wrong password should be named");
    assert!(wrong.password_needed() && wrong.failure == OpenFailure::PasswordWrong && wrong.code() == 3);
    assert_eq!(wrong.message, "密码不正确，请重新输入");
    let missing = Document::open(fixture("missing.pdf"), "").expect_err("a missing file cannot be opened");
    assert!(!missing.password_needed() && missing.code() == 1, "a missing file needs no password");
    let opened = Document::open(fixture("locked.pdf"), "open sesame").unwrap();
    assert_eq!(opened.page_count(), 6, "the password should open the PDF");
    // The document from before is still the one it was.
    assert_eq!(document.page_count(), 6);
}

/// The one document of the process, as `ultra_pdf_open` and its companions kept it. Every use of
/// it is in this one test: the tests of a file run side by side.
#[test]
fn one_document_is_shared_by_the_process() {
    let parsed = |json: String| serde_json::from_str::<serde_json::Value>(&json).unwrap();
    // One call searches for a limited time. On a busy computer that is a page, so go on to the end.
    let search_all = |query: &str| {
        let (mut matches, mut page) = (Vec::new(), 0);
        while page < shared::page_count() {
            let found = parsed(shared::search_json(query, page));
            matches.extend(found["matches"].as_array().unwrap().iter().cloned());
            let next = found["next"].as_i64().unwrap() as i32;
            assert!(next > page);
            page = next;
        }
        matches
    };

    // Nothing is open yet.
    assert!(shared::document().is_none());
    assert_eq!(shared::outline_json(), "[]");
    assert_eq!(shared::search_json("a", 0), r#"{"matches":[],"next":1}"#);
    assert_eq!(shared::search_json("a", -7), r#"{"matches":[],"next":1}"#);
    assert_eq!(shared::search_json("a", 41), r#"{"matches":[],"next":42}"#);
    assert_eq!(shared::select_json(0, 0.1, 0.1, 0.9, 0.9, false), r#"{"text":"","rects":[]}"#);
    assert_eq!(shared::link_json(0, 0.5, 0.5), "null");
    assert_eq!(shared::content_box_json(0), "null");
    assert_eq!((shared::page_count(), shared::title(), shared::page_size(0)), (0, String::new(), None));
    assert_eq!(shared::render(0, 400, 700, 0, 1.0, 0).unwrap_err(), "没有可渲染的 PDF 页面");

    shared::warm();
    shared::open(fixture("two-pages.pdf"), "").unwrap();
    assert_eq!(shared::page_count(), 2);
    assert_eq!(shared::title(), "two-pages.pdf", "a document without a title is known by its file");
    assert!(shared::page_size(1).is_some() && shared::page_size(2).is_none() && shared::page_size(-1).is_none());
    assert_eq!(shared::page_sizes().len(), 2);
    let page = shared::render(0, 400, 700, 90, 1.0, 0).unwrap();
    assert!(page.width > page.height && page.order == PixelOrder::Rgba);
    assert_eq!(page.len(), page.width as usize * page.height as usize * 4);
    // A page of a large screen is drawn with fewer pixels, not refused.
    assert!(shared::render(0, 2512, 3553, 0, 2.0, 2).unwrap().len() <= 33_000_000 * 4);

    // A failed open keeps the open document, and says what failed by its number.
    let missing = shared::open(fixture("missing.pdf"), "").unwrap_err();
    assert_eq!((missing.code(), shared::page_count()), (1, 2));
    assert_eq!(shared::open(fixture("locked.pdf"), "").unwrap_err().code(), 2);
    assert_eq!(shared::open(fixture("locked.pdf"), "nope").unwrap_err().code(), 3);
    assert_eq!(shared::page_count(), 2);

    // A document that is in use stays alive when another one takes its place.
    let before = shared::document().unwrap();
    shared::open(fixture("book.pdf"), "").unwrap();
    assert_eq!((before.page_count(), shared::page_count()), (2, 6));
    assert_eq!(shared::title(), "Geometry 几何");
    assert_eq!(parsed(shared::outline_json())[3]["title"], "几何");
    let found = search_all("golden");
    assert_eq!(found[0]["page"], 1);
    assert_eq!(found[0]["text"], "golden");
    assert_eq!(parsed(shared::link_json(0, 0.25, 0.49))["page"], 5);
    assert_eq!(parsed(shared::link_json(0, 0.2, 0.575))["address"], "https://example.com/book");
    assert_eq!(shared::link_json(0, 0.9, 0.9), "null");
    let content = parsed(shared::content_box_json(1));
    assert!(content["x"].as_f64().unwrap() > 0.02 && content["width"].as_f64().unwrap() < 0.96);
    assert_eq!(shared::content_box_json(99), "null");
    assert_eq!((parsed(shared::reading_parts_json(1)).as_array().unwrap().len(), shared::reading_parts_json(99)), (1, "[]".to_owned()));
    let middle = &found[0]["rects"][0];
    let (x, y) = ((middle["x"].as_f64().unwrap() + 0.01) as f32, (middle["y"].as_f64().unwrap() + 0.01) as f32);
    assert_eq!(parsed(shared::select_json(1, x, y, x, y, true))["text"], "golden");

    // The engine is chosen for the open document and for those opened later.
    let answers = || (search_all("golden"), (shared::link_json(0, 0.25, 0.49), shared::links_json(0)), shared::content_box_json(1));
    let by_pdfium = answers();
    assert_eq!((shared::engine(), shared::document().unwrap().engine()), (Engine::Pdfium, if cfg!(feature = "pdfium") { Engine::Pdfium } else { Engine::PdfiumRs }));
    shared::set_engine(Engine::PdfiumRs);
    assert_eq!(shared::document().unwrap().engine_of_page(1), Engine::PdfiumRs);
    let by_the_other = answers();
    assert_eq!((&by_pdfium.0, &by_pdfium.1), (&by_the_other.0, &by_the_other.1));
    shared::open(fixture("locked.pdf"), "open sesame").unwrap();
    assert_eq!(shared::document().unwrap().engine_of_page(0), Engine::PdfiumRs);
    assert!(!shared::render(0, 400, 700, 0, 1.0, 0).unwrap().is_empty());
    shared::set_engine(Engine::Pdfium);
    let expected = if cfg!(feature = "pdfium") { Engine::Pdfium } else { Engine::PdfiumRs };
    assert_eq!(shared::document().unwrap().engine_of_page(0), expected);

    assert_eq!(shared::page_count(), 6);
    shared::close();
    assert!(shared::document().is_none() && shared::page_count() == 0 && shared::title().is_empty());
    assert_eq!(shared::outline_json(), "[]");
}

#[test]
fn pale_text_is_made_darker() {
    let darkened = |value: u8, step: u32| {
        // Enough pixels for more than one part.
        let mut pixels = [value, value, value, 7].repeat(1_100_000);
        ultra_pdf::darken(&mut pixels, step);
        assert!(pixels.as_chunks::<4>().0.iter().all(|pixel| *pixel == [pixels[0], pixels[0], pixels[0], 7]));
        pixels[0]
    };
    assert_eq!([0, 90, 255].map(|value| darkened(value, 0)), [0, 90, 255]);
    let mut before = 150;
    for step in 1..=3 {
        assert_eq!((darkened(0, step), darkened(255, step)), (0, 255), "black and white stay");
        assert!(darkened(150, step) < before, "step {step}");
        before = darkened(150, step);
    }
    assert_eq!((darkened(225, 2), darkened(150, 9)), (255, before), "grayish paper gets white, and there is no fourth step");
}

#[test]
fn pages_are_recolored() {
    let recolored = |color: [u8; 3], colors: PageColors| {
        let mut image = Image { width: 1, height: 1, pixels: vec![color[0], color[1], color[2], 255], order: PixelOrder::Bgra };
        apply_page_colors(&mut image, colors);
        assert_eq!(image.pixels[3], 255, "a page stays opaque");
        [i32::from(image.pixels[0]), i32::from(image.pixels[1]), i32::from(image.pixels[2])]
    };
    assert_eq!(recolored([1, 2, 3], PageColors::Original), [1, 2, 3], "original stays as it is");
    let night = recolored([255, 255, 255], PageColors::Dark);
    let text = recolored([0, 0, 0], PageColors::Dark);
    assert!(night[0] < 40 && text[0] > 200, "a dark page has light text");
    let red = recolored([0, 0, 200], PageColors::Dark);
    assert!(red[2] > red[1] + 80 && red[2] > red[0] + 80, "red stays red on a dark page");
    let paper = recolored([255, 255, 255], PageColors::Sepia);
    assert!(paper[2] > paper[0] && paper[0] > 200, "sepia paper is warm and light");
    assert_eq!([PageColors::from_index(-3), PageColors::from_index(0), PageColors::from_index(1),
                PageColors::from_index(2), PageColors::from_index(9)],
               [PageColors::Original, PageColors::Original, PageColors::Sepia, PageColors::Dark, PageColors::Dark]);

    // The other papers, and colors of the reader's own, dark ones too.
    let own = |paper, ink| PageColors::Own(ultra_pdf::Tone { paper, ink });
    assert_eq!(recolored([255, 255, 255], PageColors::from_index(3)), [214, 235, 221]);
    assert_eq!(recolored([255, 255, 255], PageColors::from_index(5)), [0, 0, 0]);
    assert_eq!(recolored([255, 255, 255], own([1, 2, 3], [250, 251, 252])), [3, 2, 1]);
    assert_eq!(recolored([0, 0, 0], own([1, 2, 3], [250, 251, 252])), [252, 251, 250]);
    assert_eq!(recolored([0, 0, 0], own([250, 251, 252], [1, 2, 3])), [3, 2, 1]);
    ultra_pdf::set_own_tone(ultra_pdf::Tone { paper: [9, 8, 7], ink: [200, 201, 202] });
    assert_eq!(PageColors::from_index(7), own([9, 8, 7], [200, 201, 202]));

    // A large page is recolored in parts and by runs of like pixels: every pixel still gets
    // what the plain rule gives it, whichever byte comes first, and keeps its fourth byte.
    let plain = |pixel: &[u8; 4], dark: bool, rgba: bool| -> [u8; 4] {
        let black: [i32; 3] = if dark { [30, 25, 24] } else { [42, 54, 67] };
        let white: [i32; 3] = if dark { [220, 216, 214] } else { [217, 236, 246] };
        let darkest = i32::from(pixel[0].min(pixel[1]).min(pixel[2]));
        let lightest = i32::from(pixel[0].max(pixel[1]).max(pixel[2]));
        let turn = if dark { 255 - darkest - lightest } else { 0 };
        let mut out = [0, 0, 0, pixel[3]];
        for stored in 0..3 {
            let channel = if rgba { 2 - stored } else { stored };
            let value = (i32::from(pixel[stored]) + turn).clamp(0, 255);
            out[stored] = (black[channel] + (white[channel] - black[channel]) * value / 255) as u8;
        }
        out
    };
    for order in [PixelOrder::Bgra, PixelOrder::Rgba] {
        for colors in [PageColors::Dark, PageColors::Sepia] {
            let mut page = Image { width: 1301, height: 997, pixels: vec![0; 1301 * 997 * 4], order };
            let mut seed = 12345u32;
            for (index, bytes) in page.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                // Paper, ink, runs of one color and noise, as a page with text and a photograph has.
                let row = index / 1301;
                let pixel: u32 = match row % 7 {
                    0..3 => 0xffff_ffff,
                    3 => 0xff00_0000,
                    4 => (seed >> 20).wrapping_mul(0x01_0101),
                    _ => seed,
                };
                *bytes = pixel.to_ne_bytes();
            }
            let before = page.pixels.clone();
            apply_page_colors(&mut page, colors);
            for (was, now) in before.as_chunks::<4>().0.iter().zip(page.pixels.as_chunks::<4>().0) {
                assert_eq!(plain(was, colors == PageColors::Dark, order == PixelOrder::Rgba), *now,
                           "every pixel of a large page is recolored by the same rule");
            }
        }
    }
}

#[test]
fn text_is_converted() {
    let text = "a é 几何 😀";
    assert_eq!(unicode::to_utf8(&unicode::to_utf16(text.as_bytes())), text, "text should survive both ways");
    assert_eq!(unicode::to_utf8(&[0xd83d, u16::from(b'!')]).as_bytes(), b"\xef\xbf\xbd!", "half a character is replaced");
    assert_eq!(unicode::to_utf16(b"\xe5\x87"), [0xfffd], "a cut character is replaced");
}

/// PDFium is used by one thread at a time, whoever asks: documents on several threads draw what
/// one thread draws.
#[test]
fn documents_are_used_from_several_threads() {
    fn shared_between_threads<T: Send + Sync>() {}
    shared_between_threads::<Document>();
    shared_between_threads::<Image>();

    let book = std::sync::Arc::new(Document::open(fixture("book.pdf"), "").unwrap());
    let expected: Vec<Image> = (0..6).map(|page| book.render_page(page, 300, 300, 0, 1.0, 2).unwrap()).collect();
    let expected = &expected;
    std::thread::scope(|scope| {
        for thread in 0..6 {
            let book = book.clone();
            scope.spawn(move || {
                // Half of the threads use the same document, the others one of their own.
                let own = Document::open(fixture("book.pdf"), "").unwrap();
                let document = if thread % 2 == 0 { &*book } else { &own };
                for round in 0..12 {
                    let page = (thread + round) % 6;
                    assert!(document.render_page(page, 300, 300, 0, 1.0, 2).unwrap() == expected[page as usize]);
                    assert_eq!(document.outline().len(), 6);
                    assert_eq!(document.search(1, "golden").len(), 1);
                    warm_up_renderer();
                }
            });
        }
    });
}

/// The second engine is chosen for the open document too, and PDFium takes over what it leaves out.
#[test]
#[cfg(feature = "pdfium")]
fn the_engine_can_be_changed() {
    let book = Document::open(fixture("book.pdf"), "").unwrap();
    assert_eq!((book.engine(), book.engine_of_page(0)), (Engine::Pdfium, Engine::Pdfium));
    book.set_engine(Engine::PdfiumRs);
    assert_eq!((book.engine_of_page(0), book.engine_of_page(5)), (Engine::PdfiumRs, Engine::PdfiumRs));
    assert_eq!((book.engine_of_page(-1), book.engine_of_page(6)), (Engine::Pdfium, Engine::Pdfium));
    assert_eq!(book.render(6, 400, 700, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap_err(), "没有可渲染的 PDF 页面");
    assert!(book.search(6, "a").is_empty() && book.content_box(6).is_none());
    let page = book.render_page(0, 400, 700, 0, 1.0, 2).unwrap();
    assert!(page.pixels.len() == page.width as usize * page.height as usize * 4 && page.pixels[3] == 255);

    // A form is drawn by PDFium, whichever engine is chosen: with its field.
    let form = Document::open(fixture("form.pdf"), "").unwrap();
    let expected = form.render(0, 400, 300, 0, 1.0, 1.0, PixelOrder::Bgra).unwrap();
    form.set_engine(Engine::PdfiumRs);
    assert_eq!(form.engine_of_page(0), Engine::Pdfium);
    assert!(form.render(0, 400, 300, 0, 1.0, 1.0, PixelOrder::Bgra).unwrap() == expected);

    let locked = [Engine::Pdfium, Engine::PdfiumRs].map(|engine| {
        let document = Document::open(fixture("locked.pdf"), "open sesame").unwrap();
        document.set_engine(engine);
        assert_eq!(document.engine_of_page(0), engine, "a locked document opens in both");
        document.search(0, "e")
    });
    assert_eq!(locked[0], locked[1]);
}

/// A document of five empty pages, called i, ii, 1, 2, A-7, that is read from right to left.
#[test]
fn what_a_document_says_of_itself() {
    let mut text = String::from("%PDF-1.6\n");
    let mut places = Vec::new();
    let pages: String = (0..5).map(|page| format!("{} 0 R ", page + 4)).collect();
    let mut objects = vec![
        "<</Type/Catalog/Pages 2 0 R/ViewerPreferences<</Direction/R2L>>/PageLabels<</Nums[0<</S/r>>2<</S/D>>4<</S/D/P(A-)/St 7>>]>>>>".to_owned(),
        format!("<</Type/Pages/Count 5/Kids[{pages}]>>"),
        "<</Title(Five)/Author(A. Writer)/CreationDate(D:20240102030405Z)>>".to_owned(),
    ];
    objects.extend((0..5).map(|_| "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>".to_owned()));
    for (number, object) in objects.iter().enumerate() {
        places.push(text.len());
        text.push_str(&format!("{} 0 obj{object}endobj\n", number + 1));
    }
    let start = text.len();
    text.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", places.len() + 1));
    for place in &places {
        text.push_str(&format!("{place:010} 00000 n \n"));
    }
    text.push_str(&format!("trailer<</Size {}/Root 1 0 R/Info 3 0 R>>\nstartxref\n{start}\n%%EOF", places.len() + 1));
    let file = std::env::temp_dir().join(format!("ultra-pdf-labels-{}.pdf", std::process::id()));
    std::fs::write(&file, text).unwrap();
    let document = Document::open(&file, "").unwrap();
    assert_eq!(document.labels(), ["i", "ii", "1", "2", "A-7"]);
    assert!(document.right_to_left());
    assert_eq!((document.meta(c"Author"), document.version()), ("A. Writer".to_owned(), cfg!(feature = "pdfium").then(|| "1.6".to_owned())));
    drop(document);
    std::fs::remove_file(file).unwrap();

    let plain = Document::open(fixture("book.pdf"), "").unwrap();
    assert!(plain.labels().is_empty() && !plain.right_to_left());
}

#[test]
#[cfg(feature = "pdfium")]
fn marks_are_written_into_a_copy() {
    let folder = std::env::temp_dir().join(format!("ultrareader-marks-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (source, target) = (fixture("book.pdf"), folder.join("带批注.pdf"));
    let document = Document::open(&source, "").unwrap();
    let line = document.select(1, point(0.1, 0.1), point(0.9, 0.2), false).rects;
    assert!(!line.is_empty());
    let mark = |kind, color, note: &str| Mark { page: 1, rects: line.clone(), kind, color, note: note.to_owned(), lines: Vec::new(), width: 0.0 };
    let before = document.render(1, 500, 700, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap();
    document.save_with_marks(&[mark(MarkKind::Highlight, [255, 214, 10], "重要 & true"), mark(MarkKind::Underline, [255, 0, 0], "")], &target).unwrap();
    assert!(document.render(1, 500, 700, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap().pixels == before.pixels, "the open document stays as it is");

    // The copy begins with the file as it was, so nothing of it is lost.
    let (old, new) = (std::fs::read(&source).unwrap(), std::fs::read(&target).unwrap());
    assert!(new.len() > old.len() && new.starts_with(&old));
    let copy = Document::open(&target, "").unwrap();
    assert_eq!(copy.page_count(), document.page_count());
    let after = copy.render(1, 500, 700, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap();
    let rect = &line[0];
    let (x, y) = (((rect.x + rect.width / 2.0) * after.width as f32) as usize, ((rect.y + rect.height / 2.0) * after.height as f32) as usize);
    let yellow = |image: &Image| (0..image.width as usize).filter(|column| {
        let at = (y * image.width as usize + column) * 4;
        image.pixels[at] > 200 && image.pixels[at + 1] > 180 && image.pixels[at + 2] < 170
    }).count();
    assert!(yellow(&before) == 0 && yellow(&after) > 20, "the line is yellow at {x}, {y}: {}", yellow(&after));
    let same = |page| document.render(page, 300, 400, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap().pixels == copy.render(page, 300, 400, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap().pixels;
    assert!(same(0) && same(2), "the other pages are the same");

    // A drawing and a note are where they were put, and what was drawn is as broad as it was.
    let drawn = folder.join("drawn.pdf");
    let ink = Mark { lines: vec![vec![point(0.2, 0.9), point(0.4, 0.9), point(0.6, 0.9)], vec![point(0.7, 0.9)]], width: 0.01, ..mark(MarkKind::Ink, [255, 0, 0], "") };
    let sticky = Mark { rects: vec![ultra_pdf::PageRect { x: 0.5, y: 0.8, width: 0.0, height: 0.0 }], ..mark(MarkKind::Note, [255, 214, 10], "想一想") };
    document.save_with_marks(&[ink, sticky], &drawn).unwrap();
    let with = Document::open(&drawn, "").unwrap().render(1, 500, 700, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap();
    let red = |share: f32| (600..660).filter(|row| {
        let at = (row * with.width as usize + (share * with.width as f32) as usize) * 4;
        with.pixels[at] > 200 && with.pixels[at + 1] < 190 && with.pixels[at + 2] < 190
    }).count();
    for (share, broad) in [(0.1, 0..=0), (0.3, 3..=8), (0.5, 3..=8), (0.65, 0..=0), (0.7, 3..=8), (0.9, 0..=0)] {
        assert!(broad.contains(&red(share)), "{share}: {}", red(share));
    }
    let file = std::fs::read(&drawn).unwrap();
    let has = |words: &[u8]| file.windows(words.len()).any(|part| part == words);
    assert!(has(b"/InkList") && has(b"/Subtype/Text"), "every reader finds them");
    std::fs::remove_file(&drawn).unwrap();

    // Never over the file itself, and not for a page there is none of.
    let onto = Document::open(&target, "").unwrap();
    assert!(onto.save_with_marks(&[mark(MarkKind::Strikeout, [0, 0, 255], "")], &target).is_err());
    assert_eq!(std::fs::read(&target).unwrap(), new);
    assert!(document.save_with_marks(&[Mark { page: 99, ..mark(MarkKind::Highlight, [0; 3], "") }], &folder.join("no.pdf")).is_err());
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "nothing is left over");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
#[cfg(feature = "pdfium")]
fn a_form_is_filled_in_and_saved_as_a_copy() {
    use ultra_pdf::{Answer, FieldKind};

    let source = fixture("fields.pdf");
    let folder = std::env::temp_dir().join(format!("ultrareader-form-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let document = Document::open(&source, "").unwrap();
    assert!(document.has_form());
    let fields = document.fields(0);
    let kinds: Vec<_> = fields.iter().map(|field| (field.kind, field.label.as_str())).collect();
    assert_eq!(kinds, [(FieldKind::Text, "Full name"), (FieldKind::Text, "remarks"), (FieldKind::Check, "member"), (FieldKind::Radio, "size"),
        (FieldKind::Radio, "size"), (FieldKind::Choice, "country"), (FieldKind::List, "days")], "the one that is not to change is left out");
    assert!(fields[1].multiline && !fields[0].multiline && fields[6].several && !fields[5].editable);
    assert_eq!((fields[0].most, fields[5].chosen.as_slice(), fields[5].options.len()), (12, &[0][..], 3));
    let name = fields[0].rect;
    assert!((name.x - 0.25).abs() < 0.01 && (name.y - 14.0 / 400.0).abs() < 0.01 && (name.width - 0.5).abs() < 0.01, "{name:?}");

    let look = |document: &Document| document.render(0, 400, 400, 0, 1.0, 1.0, PixelOrder::Rgba).unwrap().pixels;
    let empty = look(&document);
    let fill = |at: usize, answer: Answer| document.fill(0, fields[at].index, &answer).unwrap();
    fill(0, Answer::Text("Ada".to_owned()));
    fill(0, Answer::Text("Ada Löwe".to_owned()));
    fill(1, Answer::Text("First line\nsecond line".to_owned()));
    fill(2, Answer::Checked(true));
    fill(3, Answer::Checked(true));
    fill(4, Answer::Checked(true));
    fill(5, Answer::Chosen(vec![2]));
    fill(6, Answer::Chosen(vec![0, 2]));
    assert!(document.fill(0, 99, &Answer::Checked(true)).is_err() && document.fill(0, fields[0].index, &Answer::Checked(true)).is_err());
    assert_ne!(look(&document), empty);

    let filled = |document: &Document| {
        let fields = document.fields(0);
        assert_eq!((fields[0].value.as_str(), fields[1].value.as_str()), ("Ada Löwe", "First line\nsecond line"));
        assert_eq!([2, 3, 4].map(|at: usize| fields[at].checked), [true, false, true]);
        assert_eq!((fields[5].value.as_str(), fields[5].chosen.as_slice(), fields[6].chosen.as_slice()), ("Peru", &[2][..], &[0, 2][..]));
    };
    filled(&document);
    let target = folder.join("filled.pdf");
    document.save_with_marks(&[], &target).unwrap();
    filled(&Document::open(&target, "").unwrap());
    let bytes = std::fs::read(&target).unwrap();
    assert!(bytes.windows(4).any(|part| part == b"/XF_") && !bytes.windows(4).any(|part| part == b"/XFA"));
    // The file itself is as it was.
    assert_eq!(Document::open(&source, "").unwrap().fields(0)[0].value, "");
    fill(2, Answer::Checked(false));
    fill(0, Answer::Text(String::new()));
    assert!(!document.fields(0)[2].checked && document.fields(0)[0].value.is_empty());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_paper_is_read_column_by_column() {
    let paper = Document::open(fixture("columns.pdf"), "").unwrap();
    let left: Vec<bool> = paper.reading_parts(0).iter().map(|part| part.x < 0.2 && part.width < 0.5).collect();
    assert_eq!(left, [false, true, false], "the title, the left column and the right one");
    assert_eq!(paper.reading_parts(1).len(), 2);
    let link = paper.link_at(0, PagePoint::new(0.42, 0.095)).unwrap();
    assert!(link.page == 1 && (link.x - 325.0 / 612.0).abs() < 0.002 && (link.y - 532.0 / 792.0).abs() < 0.002, "{link:?}");
}

#[test]
#[cfg(feature = "pdfium")]
fn a_turned_and_cut_page_tells_where_a_word_was_set() {
    let folder = std::env::temp_dir().join(format!("ultrareader-sheet-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for (turn, cut) in [(0, ""), (90, ""), (270, "/CropBox [50 100 550 700]"), (180, "/CropBox [50 100 550 700]")] {
        let content = "BT /F1 20 Tf 200 500 Td (Landscape) Tj ET";
        let bodies = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(), "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {cut} /Rotate {turn} /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        ];
        let (mut pdf, mut table) = (String::from("%PDF-1.4\n"), String::from("xref\n0 6\n0000000000 65535 f \n"));
        for (at, body) in bodies.iter().enumerate() {
            table += &format!("{:010} 00000 n \n", pdf.len());
            pdf += &format!("{} 0 obj\n{body}\nendobj\n", at + 1);
        }
        let start = pdf.len();
        pdf += &format!("{table}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n");
        let path = folder.join(format!("{turn}.pdf"));
        std::fs::write(&path, pdf).unwrap();
        let document = Document::open(&path, "").unwrap();
        let rect = document.search(0, "Landscape")[0].rects[0];
        let (x, y) = document.on_sheet(0, point(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)).unwrap();
        assert!((x - 248.0).abs() < 8.0 && (y - (792.0 - 507.0)).abs() < 6.0, "{turn}: {x} {y}");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
