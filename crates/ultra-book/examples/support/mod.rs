//! Writers of small books in every format the crate reads, for its tests and for the example
//! that writes the sample files. Nothing here reads a book, and nothing here is part of the
//! crate as others use it.
#![allow(dead_code)]

pub mod mobi;

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    !crc
}

/// A ZIP archive in the making.
#[derive(Default)]
pub struct Zip {
    data: Vec<u8>,
    directory: Vec<u8>,
    count: u16,
    wide: bool,
}

impl Zip {
    /// An archive that writes its sizes and places in 64 bits (zip64), as large ones must.
    pub fn wide() -> Self {
        Self { wide: true, ..Self::default() }
    }

    /// Adds a file, stored as it is.
    pub fn stored(mut self, name: &str, data: &[u8]) -> Self {
        self.entry(name, data, data, 0, 0x800);
        self
    }

    /// Adds a file, deflated.
    pub fn deflated(mut self, name: &str, data: &[u8]) -> Self {
        let packed = miniz_oxide::deflate::compress_to_vec(data, 6);
        self.entry(name, data, &packed, 8, 0x800);
        self
    }

    /// Adds a file whose header says it is encrypted.
    pub fn locked(mut self, name: &str, data: &[u8]) -> Self {
        self.entry(name, data, data, 0, 0x801);
        self
    }

    fn entry(&mut self, name: &str, data: &[u8], packed: &[u8], method: u16, flags: u16) {
        let offset = self.data.len() as u32;
        let mut fields = Vec::new();
        fields.extend_from_slice(&20u16.to_le_bytes());
        fields.extend_from_slice(&flags.to_le_bytes());
        fields.extend_from_slice(&method.to_le_bytes());
        fields.extend_from_slice(&[0, 0, 0x21, 0x5A]);
        fields.extend_from_slice(&crc32(data).to_le_bytes());
        fields.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        fields.extend_from_slice(&(data.len() as u32).to_le_bytes());
        fields.extend_from_slice(&(name.len() as u16).to_le_bytes());
        fields.extend_from_slice(&0u16.to_le_bytes());
        self.data.extend_from_slice(b"PK\x03\x04");
        self.data.extend_from_slice(&fields);
        self.data.extend_from_slice(name.as_bytes());
        self.data.extend_from_slice(packed);
        self.directory.extend_from_slice(b"PK\x01\x02");
        self.directory.extend_from_slice(&20u16.to_le_bytes());
        if self.wide {
            // The sizes and the place are in a field after the name.
            fields[14..22].copy_from_slice(&[0xFF; 8]);
            fields[24..26].copy_from_slice(&28u16.to_le_bytes());
        }
        self.directory.extend_from_slice(&fields);
        self.directory.extend_from_slice(&[0; 10]);
        self.directory.extend_from_slice(&if self.wide { u32::MAX } else { offset }.to_le_bytes());
        self.directory.extend_from_slice(name.as_bytes());
        if self.wide {
            self.directory.extend_from_slice(&1u16.to_le_bytes());
            self.directory.extend_from_slice(&24u16.to_le_bytes());
            self.directory.extend_from_slice(&(data.len() as u64).to_le_bytes());
            self.directory.extend_from_slice(&(packed.len() as u64).to_le_bytes());
            self.directory.extend_from_slice(&(offset as u64).to_le_bytes());
        }
        self.count += 1;
    }

    pub fn finish(mut self) -> Vec<u8> {
        let offset = self.data.len() as u32;
        self.data.extend_from_slice(&self.directory);
        if self.wide {
            let record = self.data.len() as u64;
            self.data.extend_from_slice(b"PK\x06\x06");
            self.data.extend_from_slice(&44u64.to_le_bytes());
            self.data.extend_from_slice(&[45, 0, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            self.data.extend_from_slice(&(self.count as u64).to_le_bytes());
            self.data.extend_from_slice(&(self.count as u64).to_le_bytes());
            self.data.extend_from_slice(&(self.directory.len() as u64).to_le_bytes());
            self.data.extend_from_slice(&(offset as u64).to_le_bytes());
            self.data.extend_from_slice(b"PK\x06\x07\0\0\0\0");
            self.data.extend_from_slice(&record.to_le_bytes());
            self.data.extend_from_slice(&1u32.to_le_bytes());
            self.data.extend_from_slice(b"PK\x05\x06\0\0\0\0");
            self.data.extend_from_slice(&[0xFF; 12]);
            self.data.extend_from_slice(&0u16.to_le_bytes());
            return self.data;
        }
        self.data.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        self.data.extend_from_slice(&self.count.to_le_bytes());
        self.data.extend_from_slice(&self.count.to_le_bytes());
        self.data.extend_from_slice(&(self.directory.len() as u32).to_le_bytes());
        self.data.extend_from_slice(&offset.to_le_bytes());
        self.data.extend_from_slice(&0u16.to_le_bytes());
        self.data
    }
}

/// A PNG picture of `width` by `height`, each pixel the colour `paint` gives it.
pub fn png(width: u32, height: u32, paint: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let mut rows = Vec::with_capacity((width as usize * 3 + 1) * height as usize);
    for y in 0..height {
        rows.push(0);
        for x in 0..width {
            rows.extend_from_slice(&paint(x, y));
        }
    }
    let mut out = b"\x89PNG\r\n\x1A\n".to_vec();
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut checked = kind.to_vec();
        checked.extend_from_slice(body);
        out.extend_from_slice(&checked);
        out.extend_from_slice(&crc32(&checked).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&rows, 8));
    chunk(b"IEND", &[]);
    out
}

/// A page of a picture book: a field of one colour with a darker frame and a band across it.
pub fn plate(width: u32, height: u32, colour: [u8; 3]) -> Vec<u8> {
    png(width, height, |x, y| {
        let frame = x < width / 16 || y < width / 16 || x >= width - width / 16 || y >= height - width / 16;
        let band = y > height * 3 / 5 && y < height * 7 / 10;
        if frame {
            colour.map(|part| part / 3)
        } else if band {
            [250, 244, 230]
        } else {
            let shade = (y * 40 / height) as u8;
            colour.map(|part| part.saturating_sub(shade))
        }
    })
}

pub fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for (index, chunk) in data.chunks(3).enumerate() {
        let bits = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for part in 0..4 {
            if part <= chunk.len() {
                out.push(ALPHABET[(bits >> (18 - part * 6) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
        if index % 19 == 18 {
            out.push('\n');
        }
    }
    out
}

pub const EPUB_CSS: &str = r#"@charset "utf-8";
body { text-align: justify; }
h1, h2 { text-align: center; }
p.opening { font-weight: bold; }
.aside { font-style: italic; }
.verse { text-align: center; font-style: italic; }
.gone { display: none; }
.struck { text-decoration: line-through; }
span.term { font-family: "Courier New", monospace; }
div.newpage { page-break-before: always; }
.note sup, sup.ref { vertical-align: super; }
"#;

fn page(title: &str, language: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"{language}\">\n<head>\n<title>{title}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"../style/book.css\"/>\n</head>\n<body>\n{body}\n</body>\n</html>\n"
    )
}

pub fn epub_chapter_one() -> String {
    page(
        "The Lantern Keeper",
        "en",
        r##"<h1 id="one">Chapter One<br/>The Lantern Keeper</h1>
<p class="opening">Every evening, a little before the tide turned, Maren climbed the ninety steps of the harbour light.</p>
<p>She carried <em>one</em> match, <strong>one</strong> rag and a tin of oil &#8212; never more, because her grandmother had taught her that a keeper who carries two matches has already decided to fail once. The lamp took the flame at the first touch, as it had for sixty years&#160;running.</p>
<p>From the gallery she could see <a href="ch3.xhtml#harbor">the whole harbour</a>, and beyond it the dark line where the charts stopped. The charts were printed by the <a href="https://example.org/hydrographic-office">Hydrographic Office</a>, which had never sent anyone to look.</p>
<blockquote>
<p>&#8220;A light is a promise,&#8221; the old keepers said, &#8220;and a promise is kept one night at a time.&#8221;</p>
</blockquote>
<p>Before she went down she checked, as always:</p>
<ul>
<li>the wick, trimmed square;</li>
<li>the oil, enough for twelve hours:
<ol>
<li>the day tank,</li>
<li>the reserve under the stairs;</li>
</ol>
</li>
<li>the shutters, latched against the west wind.</li>
</ul>
<p class="gone">This paragraph is hidden by the style sheet and must not be read.</p>
<p class="aside">Nobody had asked her to keep a list. She kept it anyway.<sup class="ref"><a href="notes.xhtml#n1">1</a></sup></p>"##,
    )
}

pub fn epub_chapter_two() -> String {
    page(
        "第二章 潮信",
        "zh",
        r##"<h1 id="two">第二章　潮信</h1>
<p>　　第二天清晨，海面平得像一块没有写字的石板。玛伦在灯塔脚下的石阶上发现了一只铁皮盒子，盒盖上刻着一行小字：<span class="term">LAT 54.1 N</span>。</p>
<p>盒子里只有一张纸条<img src="../images/mark.png" alt="[印记]"/>和一小截蜡烛。纸条上写着：</p>
<pre><code>潮高  3.2 米
风向  西南
灯    不灭</code></pre>
<p>她把纸条读了三遍。字迹很旧，墨水却是新的。<span class="struck">她决定把它扔回海里。</span>她决定把它留下来。</p>
<table>
<tr><th>时刻</th><th>潮位</th></tr>
<tr><td>子时</td><td>涨</td></tr>
<tr><td>午时</td><td>落</td></tr>
</table>
<p class="verse">潮来有信，灯在人在。</p>"##,
    )
}

pub fn epub_chapter_three() -> String {
    page(
        "Chapter Three",
        "en",
        r##"<h1>Chapter Three</h1>
<h2 id="harbor">The Harbour · 港口</h2>
<p>The harbour had three names. The fishermen called it <i>the Pan</i>; the charts called it Saint Orm&#8217;s Road; and Maren&#x2019;s grandmother had called it 归处, the place one returns to.</p>
<figure>
<img src="../images/lamp.png" alt="The lamp room"/>
<figcaption>The lamp room, drawn from memory.</figcaption>
</figure>
<hr/>
<dl>
<dt>Wick</dt>
<dd>The woven cotton that carries oil to the flame.</dd>
<dt>灯芯</dt>
<dd>把油引向火焰的棉线。</dd>
</dl>
<div class="newpage">
<p>When the first boat came in that night it carried no fish at all, only a passenger with a tin box under one arm, who looked up at the light for a long time before stepping ashore. <a href="ch1.xhtml#one">Back to the beginning</a>.</p>
</div>"##,
    )
}

/// The parts of the sample EPUB, by their names in the archive.
pub fn epub_files() -> Vec<(&'static str, Vec<u8>)> {
    let container = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#;
    let package = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <dc:identifier id="id">urn:uuid:5f0c7a52-7d7b-4d5e-9d2f-ultra-sample-1</dc:identifier>
    <dc:title>The Lantern Keeper &amp; 守灯人</dc:title>
    <dc:creator opf:role="aut">Ultra Reader Samples</dc:creator>
    <dc:language>en</dc:language>
    <meta name="cover" content="cover-image"/>
    <meta property="dcterms:modified">2026-01-01T00:00:00Z</meta>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="css" href="style/book.css" media-type="text/css"/>
    <item id="cover" href="text/cover.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch2" href="text/ch2.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch3" href="text/ch%33.xhtml" media-type="application/xhtml+xml"/>
    <item id="notes" href="text/notes.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover-image" href="images/cover.png" media-type="image/png" properties="cover-image"/>
    <item id="lamp" href="images/lamp.png" media-type="image/png"/>
    <item id="mark" href="images/mark.png" media-type="image/png"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="cover"/>
    <itemref idref="notes" linear="no"/>
    <itemref idref="ch1"/>
    <itemref idref="ch2"/>
    <itemref idref="ch3"/>
  </spine>
</package>
"#;
    let nav = r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<head><title>Contents</title></head>
<body>
<nav epub:type="landmarks"><ol><li><a epub:type="cover" href="text/cover.xhtml">Cover</a></li></ol></nav>
<nav epub:type="toc" id="toc">
<h1>Contents</h1>
<ol>
<li><a href="text/ch1.xhtml">Chapter One: The Lantern Keeper</a></li>
<li><a href="text/ch2.xhtml#two">第二章 潮信</a></li>
<li><a href="text/ch3.xhtml">Chapter Three</a>
<ol><li><a href="text/ch3.xhtml#harbor">The Harbour · 港口</a></li></ol>
</li>
<li><a href="text/notes.xhtml">Notes</a></li>
</ol>
</nav>
</body>
</html>
"#;
    let ncx = r#"<?xml version="1.0" encoding="utf-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
<head><meta name="dtb:uid" content="urn:uuid:5f0c7a52-7d7b-4d5e-9d2f-ultra-sample-1"/></head>
<docTitle><text>The Lantern Keeper</text></docTitle>
<navMap>
<navPoint id="n1" playOrder="1"><navLabel><text>Chapter One: The Lantern Keeper</text></navLabel><content src="text/ch1.xhtml"/></navPoint>
<navPoint id="n2" playOrder="2"><navLabel><text>第二章 潮信</text></navLabel><content src="text/ch2.xhtml#two"/></navPoint>
<navPoint id="n3" playOrder="3"><navLabel><text>Chapter Three</text></navLabel><content src="text/ch3.xhtml"/>
<navPoint id="n4" playOrder="4"><navLabel><text>The Harbour · 港口</text></navLabel><content src="text/ch3.xhtml#harbor"/></navPoint>
</navPoint>
<navPoint id="n5" playOrder="5"><navLabel><text>Notes</text></navLabel><content src="text/notes.xhtml"/></navPoint>
</navMap>
</ncx>
"#;
    let cover_page = page(
        "Cover",
        "en",
        r#"<div style="text-align: center"><svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" version="1.1" viewBox="0 0 240 360" width="100%" height="100%"><image width="240" height="360" xlink:href="../images/cover.png"/></svg></div>"#,
    );
    let notes = page(
        "Notes",
        "en",
        r#"<h2>Notes</h2>
<p id="n1" class="note">1. The list is still pinned inside the lamp-room door. <a href="ch1.xhtml">Return to the text</a>.</p>"#,
    );
    vec![
        ("mimetype", b"application/epub+zip".to_vec()),
        ("META-INF/container.xml", container.as_bytes().to_vec()),
        ("OEBPS/content.opf", package.as_bytes().to_vec()),
        ("OEBPS/nav.xhtml", nav.as_bytes().to_vec()),
        ("OEBPS/toc.ncx", ncx.as_bytes().to_vec()),
        ("OEBPS/style/book.css", EPUB_CSS.as_bytes().to_vec()),
        ("OEBPS/text/cover.xhtml", cover_page.into_bytes()),
        ("OEBPS/text/ch1.xhtml", epub_chapter_one().into_bytes()),
        ("OEBPS/text/ch2.xhtml", epub_chapter_two().into_bytes()),
        ("OEBPS/text/ch3.xhtml", epub_chapter_three().into_bytes()),
        ("OEBPS/text/notes.xhtml", notes.into_bytes()),
        ("OEBPS/images/cover.png", cover_picture()),
        ("OEBPS/images/lamp.png", plate(160, 120, [222, 170, 60])),
        ("OEBPS/images/mark.png", plate(24, 24, [150, 40, 40])),
    ]
}

pub fn cover_picture() -> Vec<u8> {
    plate(240, 360, [38, 70, 110])
}

/// An archive of these files: the first stored, as EPUB wants its `mimetype`, the rest deflated.
pub fn zip_of(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zip = Zip::default();
    for (index, (name, data)) in files.iter().enumerate() {
        zip = if index == 0 || name.ends_with(".png") { zip.stored(name, data) } else { zip.deflated(name, data) };
    }
    zip.finish()
}

pub fn sample_epub() -> Vec<u8> {
    zip_of(&epub_files())
}

/// The sample FictionBook, as text; `encoding` is the name its first line gives.
pub fn fb2_text(encoding: &str) -> String {
    let cover = base64(&plate(120, 180, [60, 110, 80]));
    let seal = base64(&plate(20, 20, [150, 40, 40]));
    format!(
        r##"<?xml version="1.0" encoding="{encoding}"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
<description>
<title-info>
<genre>prose</genre>
<author><first-name>Вера</first-name><middle-name>Н.</middle-name><last-name>Орлова</last-name></author>
<author><nickname>second hand</nickname></author>
<book-title>Письма с маяка</book-title>
<annotation><p>Короткая повесть для проверки чтения.</p></annotation>
<coverpage><image l:href="#cover.png"/></coverpage>
<lang>ru</lang>
</title-info>
<document-info><author><nickname>ultra</nickname></author><id>ultra-sample-fb2</id><version>1.0</version></document-info>
</description>
<body>
<title><p>Письма с маяка</p></title>
<epigraph><p>Свет не спрашивает, кто плывёт.</p><text-author>Старая смотрительница</text-author></epigraph>
<section id="part1">
<title><p>Часть первая</p><p>Осень</p></title>
<section id="letter1">
<title><p>Письмо первое</p></title>
<p>Дорогая Лида! Здесь всё по-прежнему: ветер <emphasis>западный</emphasis>, лампа <strong>горит</strong>, а чайки воруют хлеб<a l:href="#note1" type="note">[1]</a>.</p>
<p>Вчера я пересчитала ступени: их <strikethrough>девяносто одна</strikethrough> девяносто. H<sub>2</sub>O здесь солёная, а E = mc<sup>2</sup> никого не волнует. Запись в журнале: <code>ветер 7 м/с</code>.</p>
<empty-line/>
<subtitle>* * *</subtitle>
<cite><p>«Маяк — это обещание».</p><text-author>Из журнала</text-author></cite>
<poem><title><p>Прилив</p></title>
<stanza><v>Вода приходит в свой черёд,</v><v>и свет её у камня ждёт.</v></stanza>
<text-author>Неизвестный автор</text-author></poem>
<image l:href="#seal.png"/>
</section>
<section>
<title><p>Письмо второе</p></title>
<p>Сегодня пришла лодка без рыбы <image l:href="#seal.png"/> и с одним пассажиром. Подробности на <a l:href="https://example.org/lighthouse">сайте</a>, а начало — <a l:href="#letter1">в первом письме</a>.</p>
<table><tr><th>Час</th><th>Вода</th></tr><tr><td>полночь</td><td>прилив</td></tr></table>
</section>
</section>
<section>
<title><p>Часть вторая</p></title>
<p>Зима наступила за одну ночь.</p>
</section>
</body>
<body name="notes">
<title><p>Примечания</p></title>
<section id="note1"><title><p>1</p></title><p>Особенно ржаной.</p></section>
</body>
<binary id="cover.png" content-type="image/png">{cover}</binary>
<binary id="seal.png" content-type="image/png">
{seal}
</binary>
</FictionBook>
"##
    )
}

pub fn sample_fb2() -> Vec<u8> {
    fb2_text("utf-8").into_bytes()
}

/// A short Chinese novel as plain text: chapters under two volumes, one paragraph a line.
pub fn chinese_novel() -> String {
    let mut text = String::from("《灯塔来信》\n作者：样本\n\n楔子\n\n　　很多年以后，她仍然记得那个没有月亮的晚上。\n\n第一卷 潮起\n\n");
    let lines = [
        "　　海风从西边吹来，带着盐和铁锈的味道。她把灯芯剪齐，又添了半壶油。",
        "　　“今晚有船吗？”孩子问。",
        "　　“每天晚上都有船，”她说，“只是我们不一定看得见。”",
        "　　石阶一共九十级，她数过很多遍，从来没有数错。",
    ];
    for chapter in 1..=4 {
        if chapter == 3 {
            text.push_str("第二卷 潮落\n\n");
        }
        let number = ["一", "二", "三", "四"][chapter - 1];
        let name = ["守灯的人", "铁皮盒子", "没有鱼的船", "归处"][chapter - 1];
        text.push_str(&format!("第{number}章 {name}\n\n"));
        for (index, line) in lines.iter().enumerate() {
            text.push_str(line);
            text.push_str(&format!("这是第{chapter}章的第{}段。\n", index + 1));
        }
        text.push('\n');
    }
    text.push_str("后记\n\n　　灯还亮着。\n");
    text
}

pub fn sample_gbk_txt() -> Vec<u8> {
    encoding_rs::GBK.encode(&chinese_novel()).0.into_owned()
}

pub fn sample_cbz() -> Vec<u8> {
    let info = r#"<?xml version="1.0" encoding="utf-8"?>
<ComicInfo><Title>The Tin Box</Title><Series>Harbour Light</Series><Number>1</Number><Writer>Ultra Reader Samples</Writer><LanguageISO>en</LanguageISO><PageCount>3</PageCount></ComicInfo>
"#;
    Zip::default()
        .stored("pages/page10.png", &plate(90, 135, [60, 110, 80]))
        .stored("pages/page2.png", &plate(90, 135, [222, 170, 60]))
        .deflated("ComicInfo.xml", info.as_bytes())
        .stored("pages/page1.png", &plate(90, 135, [38, 70, 110]))
        .stored("__MACOSX/pages/._page1.png", b"not a picture")
        .stored("pages/.hidden.png", b"not a picture")
        .stored("pages/notes.txt", b"not a picture either")
        .finish()
}
