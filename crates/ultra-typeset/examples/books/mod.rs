//! Books built in code: a sampler of everything the typesetter sets, and a novel of any
//! length. The example draws them and the tests lay them out.

use std::io::Cursor;
use std::sync::Arc;

use ultra_typeset::model::{Align, Block, BlockKind, Book, Kind, OutlineEntry, Pictures, Script, Section, Span, Target};

pub struct Memory(pub Vec<Vec<u8>>);

impl Pictures for Memory {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn bytes(&self, index: usize) -> Option<Vec<u8>> {
        self.0.get(index).cloned()
    }
    fn name(&self, index: usize) -> String {
        format!("picture-{index}.png")
    }
}

pub fn png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(width, height, |x, y| image::Rgba(pixel(x, y)));
    let mut bytes = Vec::new();
    picture.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png).expect("a PNG in memory");
    bytes
}

/// Hills under a sun: something with edges, gradients and a clear top and bottom.
pub fn landscape() -> Vec<u8> {
    png(720, 420, |x, y| {
        let (fx, fy) = (x as f32 / 720.0, y as f32 / 420.0);
        let sun = ((fx - 0.72).powi(2) * 2.9 + (fy - 0.3).powi(2)).sqrt();
        let far = 0.62 + 0.07 * (fx * 9.0).sin() + 0.03 * (fx * 23.0).cos();
        let near = 0.78 + 0.09 * (fx * 5.0 + 1.0).sin();
        if fy > near {
            [46, 74, 62, 255]
        } else if fy > far {
            [92, 128, 104, 255]
        } else if sun < 0.11 {
            [250, 214, 120, 255]
        } else {
            let t = fy / 0.7;
            [(214.0 - 60.0 * t) as u8, (228.0 - 40.0 * t) as u8, (240.0 - 10.0 * t) as u8, 255]
        }
    })
}

/// A small round sign with a clear ground around it.
pub fn sign() -> Vec<u8> {
    png(64, 64, |x, y| {
        let d = ((x as f32 - 31.5).powi(2) + (y as f32 - 31.5).powi(2)).sqrt();
        let cover = (30.0 - d).clamp(0.0, 1.0);
        let inner = d < 12.0 || ((x as i32 - 32).abs() < 4 && y > 12 && y < 52);
        let color = if inner { [250, 250, 245] } else { [196, 76, 54] };
        [color[0], color[1], color[2], (cover * 255.0) as u8]
    })
}

fn text(text: &str) -> Span {
    Span::text(text)
}

pub fn sample() -> Book {
    let paragraph = |spans: Vec<Span>| Block { spans, ..Block::default() };
    let italic = |t: &str| Span { italic: true, ..Span::text(t) };
    let bold = |t: &str| Span { bold: true, ..Span::text(t) };

    let title = Section {
        name: "title".into(),
        blocks: vec![
            Block { align: Align::Center, ..Block::heading(1, "A Sampler of Pages") },
            Block { align: Align::Center, spans: vec![italic("set by the typesetter of UltraReader")], ..Block::default() },
            Block { kind: BlockKind::Rule, ..Block::default() },
            Block {
                align: Align::Center,
                spans: vec![text("English and 中文, side by side, in the fonts of this system")],
                ..Block::default()
            },
        ],
    };

    let english = Section {
        name: "one".into(),
        blocks: vec![
            Block { anchors: vec!["one".into()], ..Block::heading(2, "I. The Measure of a Line") },
            paragraph(vec![
                text("A page is a quiet agreement between the person who made it and the person who reads it. The maker promises that nothing on it will call attention to itself: the lines will be of a length the eye can travel without losing its way back, the spaces between the words will be even, and the margins will give the hand somewhere to hold. The reader, in return, forgets that the page exists. "),
                italic("That forgetting is the whole craft."),
                text(" When it works, a paragraph is read as thought; when it fails, it is read as ink."),
            ]),
            paragraph(vec![
                text("The oldest rule is about the measure. A line of sixty to seventy characters is long enough to carry a clause and short enough that the return sweep finds the next line without help. Narrower, and the text breaks into stutters; wider, and the eye begins to doubt which line it left. Everything else follows from that one number: the size of the type, the "),
                bold("leading"),
                text(" between the lines, and the white around the block."),
                Span { script: Script::Superscript, link: Some(Target::Place { section: 3, anchor: "n1".into() }), ..Span::text("1") },
            ]),
            paragraph(vec![
                text("Justified setting asks more than it seems to. Each line must be stretched or squeezed until it ends exactly where the others do, and the only material there is to work with is the space between words. Spread too thin, the spaces open into rivers that run down the page; packed too tight, the words collide. A careful setter therefore looks at the whole paragraph before fixing any line of it, trading a slightly loose line here for a much better one two lines on. Where a line cannot be filled decently at all, it is better left a little short than torn open. For more on the subject see "),
                Span { link: Some(Target::Url("https://example.org/a/rather/long/address/that-must-wrap/when-it-reaches-the-end-of-the-line".into())), ..Span::text("https://example.org/a/rather/long/address/that-must-wrap/when-it-reaches-the-end-of-the-line") },
                text(", which is set here to show what happens to a word that is longer than the line."),
            ]),
            Block { kind: BlockKind::Picture(0), ..Block::default() },
            paragraph(vec![
                text("Pictures interrupt the text, and so the text is allowed to begin again after them, flush to the margin. A small sign "),
                Span { picture: Some(1), ..Span::text("[sign]") },
                text(" may also ride along inside a line, sized to the letters around it, and the line keeps its place among its neighbours. Water is H"),
                Span { script: Script::Subscript, ..Span::text("2") },
                text("O in any typeface, and a struck word is "),
                Span { strike: true, ..Span::text("crossed out") },
                text(" while an important one is "),
                Span { underline: true, ..Span::text("underlined") },
                text(". Inline code such as "),
                Span { code: true, ..Span::text("Typeset::new(book, settings)") },
                text(" is set in the typewriter face."),
            ]),
            Block { anchors: vec!["rules".into()], ..Block::heading(3, "What the setter keeps in mind") },
            Block { marker: "1.".into(), indent: 1, ..Block::paragraph("Words are never broken unless a single one is wider than the whole line; a soft hyphen in the text is honoured where it helps, as in typo\u{AD}graph\u{AD}i\u{AD}cal\u{AD}ly demand\u{AD}ing circum\u{AD}stances.") },
            Block { marker: "2.".into(), indent: 1, ..Block::paragraph("The last line of a paragraph is never stretched, and no line is opened wider than about two and a half spaces.") },
            Block { marker: "3.".into(), indent: 1, ..Block::paragraph("A heading is never the last thing on a page, and a single line of a paragraph is not left alone at the head or the foot of one.") },
            Block { marker: "•".into(), indent: 2, ..Block::paragraph("Nested items step in once more.") },
            Block {
                quote: true,
                indent: 1,
                spans: vec![text("Typography exists to honour content. The page that is noticed has already failed a little; the page that is remembered for its words has done all that was asked of it.")],
                ..Block::default()
            },
            Block {
                quote: true,
                indent: 1,
                spans: vec![text("A second paragraph of the same quotation follows the first, and the bar beside them runs on unbroken.")],
                ..Block::default()
            },
            paragraph(vec![text("After the quotation the text returns to its full measure. A short program shows the typewriter face, its spaces kept and its long lines wrapped:")]),
            Block {
                kind: BlockKind::Preformatted,
                spans: vec![text("fn main() {\n    let book = sample();\n    let pages = Typeset::new(Arc::new(book), Settings::default());\n    for page in 0..pages.page_count() {\n        let bitmap = pages.render(page, 840, 1190, &Colors::LIGHT); // a long comment that does not fit on one line of the block\n        save(page, &bitmap);\n    }\n}")],
                ..Block::default()
            },
            Block { kind: BlockKind::Rule, ..Block::default() },
            paragraph(vec![text("A rule marks a pause, and the paragraph after it starts without an indent, as one does after a heading. The next paragraphs are plain prose, to show the even grey of a full page.")]),
            paragraph(vec![text("The compositor of metal type worked with a stick held in the left hand, adding letters with the right and feeling, rather than seeing, when the line was nearly full. Thin slips of brass and lead went between the words until the line stood tight against the end of the stick. The whole art was in those slips: which spaces took them, and how many, and whether the line above had been set loose or tight, so that no two neighbours looked like strangers.")]),
            paragraph(vec![text("A machine can hold the whole paragraph in mind at once, which the compositor could not. It can try every reasonable way of breaking the lines and keep the one in which the spaces differ least. It still needs to be told what reasonable means, and that is where the old rules come back, unchanged: not too loose, not too tight, and never a gap that the eye falls into.")]),
            paragraph(vec![text("“Quotation marks,” she said, “hang at the edge of the sentence — and dashes, too — while an ellipsis… trails off.” Figures such as 1,234.56 and dates like 25 December 2026 stay in one piece, and a word with an apostrophe isn’t split at it. Ligatures join the letters of office, affluent and fjord where the face provides them.")]),
        ],
    };

    let chinese = Section {
        name: "two".into(),
        blocks: vec![
            Block { anchors: vec!["two".into()], ..Block::heading(2, "二　山中一日") },
            Block::paragraph("清晨五点，山里的雾还没有散。老周推开木门，门轴“吱呀”一声，惊起了檐下的两只麻雀。他在门槛上站了一会儿，看着雾从谷底一层一层地漫上来，把对面的山脊、半山的茶园、还有那条通往镇上的土路，都慢慢地吞了进去。屋里的炉子上坐着一壶水，水还没有开，只是轻轻地响。"),
            Block::paragraph("他今年六十七岁，在这座山上住了四十年。年轻的时候，他是镇上印刷厂的排字工，每天站在字架前，左手托着手盘，右手从几千个铅字里一个一个地拣。那时候讲究“齐、匀、正”：行要齐，字距要匀，版心要正。师傅常说：“字是给人看的，不是给人数的；排得好，读的人就忘了字，只记得话。”这句话他记了一辈子。"),
            Block::paragraph("后来厂里换了照排机，再后来换了电脑，铅字一车一车地拉去回炉。老周没有跟着进城，他带着一套三号宋体、半箱标点和那只磨得发亮的手盘，回到山上种茶。有人问他可惜不可惜，他想了想，说：“手艺没有丢，只是不用了。就像这山，你不看它，它也还在。”"),
            Block::paragraph("上午的活是采茶。谷雨前后的芽最嫩，一芽一叶，要在露水干了以后、太阳毒起来以前采完。他的手指在茶树上走得很快，像当年在字架上一样准：拇指和食指轻轻一提，不掐、不拽，叶子就落进腰间的竹篓里。一上午下来，能采两斤多鲜叶，炒干了不到半斤（按今年的行情，大约值 300 元）。"),
            Block::paragraph("午后落了一阵雨。他坐在廊下，把那只手盘拿出来擦了擦，又从箱子里拣出几个字，排了一行：“山中无历日，寒尽不知年。”排完了，左看右看，觉得“历”和“日”之间松了一点，便换了一片薄铅条进去。雨停的时候，这一行字已经端端正正地立在手盘里，每个字的间隔都一样，像一排站好了队的人。"),
            Block::paragraph("傍晚，镇上小学的陈老师带着几个孩子上山来，说是要看“活字”。孩子们围着那箱铅字叽叽喳喳：“这个字怎么是反的？”“为什么逗号也要占一格？”老周一个一个地答——字是反的，印出来才是正的；逗号占一格，行才齐。他让每个孩子排自己的名字，又教他们在行尾遇到句号时怎样“挤”一下，好让标点不落到下一行的开头……天黑下来的时候，孩子们举着印好的小纸片下山去了，手电筒的光在雾里一晃一晃，像几颗会走路的星星。"),
            Block {
                quote: true,
                indent: 1,
                spans: vec![text("排版这件事，说到底只有一条规矩：让读的人舒服。行长了眼睛累，行短了气不顺；字距不匀，纸面就花；标点站错了地方，句子就喘不过气来。")],
                ..Block::default()
            },
            Block::paragraph("夜里他又烧了一壶水，泡的是上午新炒的茶。茶叶在杯子里慢慢舒开，他忽然想起师傅的另一句话：“版面是有呼吸的。”四十年前他不太懂，现在他看着杯子里一上一下的叶子，觉得大概是懂了。"),
        ],
    };

    let notes = Section {
        name: "notes".into(),
        blocks: vec![
            Block { anchors: vec!["notes".into()], ..Block::heading(2, "Notes") },
            Block {
                anchors: vec!["n1".into()],
                marker: "1.".into(),
                indent: 1,
                spans: vec![
                    text("The figure is an old one and is given differently by different writers; what they agree on is that a measure of about "),
                    italic("two and a half alphabets"),
                    text(" reads most easily in a book held in the hands. Greek (τυπογραφία), Cyrillic (типографика), Japanese (組版は読者のためにある) and Korean (타이포그래피) are set from whatever fonts have them, and a letter no font has, such as \u{E000}, is shown as a small box."),
                ],
                ..Block::default()
            },
        ],
    };

    Book {
        title: "A Sampler of Pages".into(),
        author: "UltraReader".into(),
        language: String::new(),
        kind: Kind::Text,
        sections: vec![title, english, chinese, notes],
        outline: vec![
            OutlineEntry { title: "I. The Measure of a Line".into(), depth: 0, section: 1, anchor: "one".into() },
            OutlineEntry { title: "What the setter keeps in mind".into(), depth: 1, section: 1, anchor: "rules".into() },
            OutlineEntry { title: "二　山中一日".into(), depth: 0, section: 2, anchor: String::new() },
            OutlineEntry { title: "Notes".into(), depth: 0, section: 3, anchor: "notes".into() },
        ],
        pictures: Arc::new(Memory(vec![landscape(), sign()])),
        cover: None,
        right_to_left: false,
    }
}

/// A novel of about `characters` characters in chapters of plain paragraphs.
pub fn novel(characters: usize, chinese: bool) -> Book {
    let english = [
        "the", "morning", "came", "slowly", "over", "hills", "and", "river", "while", "she", "walked", "toward", "town", "with", "a", "letter",
        "in", "her", "pocket", "that", "nobody", "had", "asked", "to", "write", "but", "which", "seemed", "necessary", "now", "because",
        "everything", "else", "was", "already", "said", "between", "them", "years", "ago", "when", "house", "still", "stood", "by", "water",
        "understanding", "remembered", "afternoon", "conversation", "extraordinary", "of", "it", "he", "they", "light", "window", "quiet",
    ];
    let hanzi: Vec<char> = "的一是在不了有和人这中大为上个国我以要他时来用们生到作地于出就分对成会可主发年动同工也能下过子说产种面而方后多定行学法所民得经十三之进着等部度家电力里如水化高自二理起小物现实加量都两体制机当使点从业本去把性好应开它合还因由其些然前外天政四日那社义事平形相全表间样与关各重新线内数正心反你明看原又么利比或但质气第向道命此变条只没结解问意建月公无系军很情者最立代想已通并提直题党程展五果料象员革位入常文总次品式活设及管特件长求老头基资边流路级少图山统接知较将组见计别她手角期根论运农指几九区强放决西被干做必战先回则任取据处队南给色光门即保治北造百规热领七海口东导器压志世金增争济阶油思术极交受联什认六共权收证改清己美再采转更单风切打白教速花带安场身车例真务具万每目至达走积示议声报斗完类八离华名确才科张信马节话米整空元况今集温传土许步群广石记需段研界拉林律叫且究观越织装影算低持音众书布复容儿须际商非验连断深难近矿千周委素技备半办青省列习响约支般史感劳便团往酸历市克何除消构府称太准精值号率族维划选标写存候毛亲快效斯院查江型眼王按格养易置派层片始却专状育厂京识适属圆包火住调满县局照参红细引听该铁价严".chars().collect();
    let mut seed = 0x2545F4914F6CDD1Du64;
    let mut next = move |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % limit as u64) as usize
    };
    let mut sections = Vec::new();
    let mut written = 0;
    let mut chapter = 0;
    while written < characters {
        chapter += 1;
        let mut blocks = vec![Block::heading(2, if chinese { format!("第{chapter}章") } else { format!("Chapter {chapter}") })];
        let mut in_chapter = 0;
        while in_chapter < 6000 && written < characters {
            let mut paragraph = String::new();
            let sentences = 2 + next(7);
            for _ in 0..sentences {
                if chinese {
                    let clauses = 1 + next(4);
                    for clause in 0..clauses {
                        for _ in 0..4 + next(14) {
                            paragraph.push(hanzi[next(hanzi.len())]);
                        }
                        paragraph.push(if clause + 1 == clauses { '。' } else { '，' });
                    }
                } else {
                    let words = 6 + next(18);
                    for word in 0..words {
                        let w = english[next(english.len())];
                        if word == 0 {
                            paragraph.extend(w.chars().next().map(|c| c.to_ascii_uppercase()));
                            paragraph.push_str(&w[1..]);
                        } else {
                            paragraph.push_str(w);
                        }
                        paragraph.push_str(if word + 1 == words { ". " } else if next(9) == 0 { ", " } else { " " });
                    }
                }
            }
            let paragraph = paragraph.trim_end().to_string();
            let count = paragraph.chars().count();
            in_chapter += count;
            written += count;
            blocks.push(Block::paragraph(paragraph));
        }
        sections.push(Section { name: format!("chapter-{chapter}"), blocks });
    }
    let mut book = Book::of_text(if chinese { "小说" } else { "A Novel" }, sections);
    book.language = if chinese { "zh".into() } else { "en".into() };
    book
}
