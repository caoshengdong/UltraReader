//! Plain text: which encoding it is in, where its paragraphs end, and which lines are the
//! headings of chapters.

use std::collections::HashSet;
use std::sync::OnceLock;

use encoding_rs::{BIG5, DecoderResult, EUC_KR, Encoding, GB18030, SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1251, WINDOWS_1252};

use crate::Error;
use crate::model::{Block, BlockKind, Book, OutlineEntry, Section};

pub(crate) fn open(data: &[u8], title: &str) -> Result<Book, Error> {
    let text = decode(data)?;
    book_of(&text, title)
}

/// The text of a file, in whatever encoding it is.
pub(crate) fn decode(data: &[u8]) -> Result<String, Error> {
    let encoding = detect(data)?;
    let skip = if data.starts_with(b"\xEF\xBB\xBF") {
        3
    } else if data.starts_with(b"\xFF\xFE") || data.starts_with(b"\xFE\xFF") {
        2
    } else {
        0
    };
    Ok(crate::encoding::decode(&data[skip..], encoding))
}

/// Which encoding a text is in: by its mark at the start, as UTF-8 where it reads as UTF-8,
/// else the one of the usual older encodings in which it reads most like a text.
pub(crate) fn detect(data: &[u8]) -> Result<&'static Encoding, Error> {
    if data.starts_with(b"\xEF\xBB\xBF") {
        return Ok(UTF_8);
    }
    if data.starts_with(b"\xFF\xFE") {
        return Ok(UTF_16LE);
    }
    if data.starts_with(b"\xFE\xFF") {
        return Ok(UTF_16BE);
    }
    // UTF-16 without its mark: every other byte of Latin text is zero.
    let head = &data[..data.len().min(4096) & !1];
    if head.len() >= 16 && head.contains(&0) {
        let zeros = |offset: usize| head.iter().skip(offset).step_by(2).filter(|byte| **byte == 0).count();
        let half = head.len() / 2;
        if zeros(1) * 10 >= half * 6 && zeros(0) * 10 <= half {
            return Ok(UTF_16LE);
        }
        if zeros(0) * 10 >= half * 6 && zeros(1) * 10 <= half {
            return Ok(UTF_16BE);
        }
    }
    if data[..data.len().min(1 << 16)].contains(&0) {
        return Err(Error::Unsupported("this is not a text file".into()));
    }
    if std::str::from_utf8(data).is_ok() {
        return Ok(UTF_8);
    }
    // UTF-8 with a few bytes gone wrong is still UTF-8.
    let sample = &data[..data.len().min(1 << 20)];
    let mut good = 0usize;
    let mut bad = 0usize;
    for chunk in sample.utf8_chunks() {
        good += chunk.valid().chars().filter(|c| !c.is_ascii()).count();
        bad += usize::from(!chunk.invalid().is_empty());
    }
    if good > 0 && bad * 50 <= good {
        return Ok(UTF_8);
    }
    Ok(guess(data))
}

const CANDIDATES: [&Encoding; 6] = [GB18030, BIG5, SHIFT_JIS, EUC_KR, WINDOWS_1251, WINDOWS_1252];

/// The older encoding in which the text reads best.
fn guess(data: &[u8]) -> &'static Encoding {
    // What is judged starts at the first byte that is not ASCII: the start of a character.
    let start = data.iter().position(|byte| *byte >= 0x80).unwrap_or(0);
    let sample = &data[start..data.len().min(start + (256 << 10))];
    let mut best = (f32::MIN, WINDOWS_1252);
    let mut clean_gb = false;
    for encoding in CANDIDATES {
        let (text, errors) = decode_sample(sample, encoding);
        // What decodes as Korean also takes in pairs of bytes Korean text hardly ever uses.
        let usual = if encoding == EUC_KR { usual_korean(sample) } else { 1.0 };
        let score = plausibility(&text, encoding, errors, usual);
        if encoding == GB18030 {
            clean_gb = errors == 0;
        }
        if score > best.0 {
            best = (score, encoding);
        }
    }
    if best.0 <= 0.05 {
        return if clean_gb { GB18030 } else { WINDOWS_1252 };
    }
    best.1
}

/// How much of a text, read as Korean, is made of the syllables and signs of the standard set
/// (KS X 1001) and not of those added for completeness: from nought to one.
fn usual_korean(sample: &[u8]) -> f32 {
    let (mut usual, mut other) = (0f32, 0f32);
    let mut at = 0;
    while at + 1 < sample.len() {
        let (lead, trail) = (sample[at], sample[at + 1]);
        if lead < 0x80 {
            at += 1;
            continue;
        }
        if (0xA1..=0xC8).contains(&lead) && (0xA1..=0xFE).contains(&trail) { usual += 1.0 } else { other += 1.0 }
        at += 2;
    }
    usual / (usual + other).max(1.0)
}

/// The start of a text in an encoding, and how many times its bytes made no character.
fn decode_sample(sample: &[u8], encoding: &'static Encoding) -> (String, usize) {
    let mut decoder = encoding.new_decoder_without_bom_handling();
    let mut text = String::with_capacity(decoder.max_utf8_buffer_length_without_replacement(sample.len()).unwrap_or(sample.len() * 3) + 16);
    let mut errors = 0usize;
    let mut at = 0usize;
    while at < sample.len() {
        let (result, read) = decoder.decode_to_string_without_replacement(&sample[at..], &mut text, false);
        at += read;
        match result {
            DecoderResult::InputEmpty => break,
            DecoderResult::Malformed(_, _) => {
                errors += 1;
                text.push('\u{FFFD}');
            }
            DecoderResult::OutputFull => text.reserve(4096),
        }
    }
    (text, errors)
}

fn common_han() -> &'static HashSet<char> {
    static SET: OnceLock<HashSet<char>> = OnceLock::new();
    SET.get_or_init(|| COMMON_HAN.chars().filter(|c| !c.is_whitespace()).collect())
}

/// The characters Chinese text is mostly made of, as they are written on the mainland and as
/// they are written in Taiwan and Hong Kong.
const COMMON_HAN: &str = "的一是了我不人在他有这个上们来到时大地为子中你说生国年着就那和要她出也得里后自以会家可下而过天去能对小多然于心学么之都好看起发当没成只如事把还用第样道想作种开美总从无情己面最女但现前些所同日手又行意动方期它头经长儿回位分爱老因很给名法间斯知世什两次使身者被高已亲其进此话常与活正感见明问力理尔点文几定本公特做外孩相西果走将月十实向声车全信重三机工物气每并别真打太新比才便夫再书部水像眼等体却加电主界门利海受听表德少克代员许先口由死安写性马光白或住难望教命花结乐色更拉东神记处让母父应直字场平报友关放至张认接告入笑内英军候民岁往何度山觉路带万男边风解叫任金快原吃妈变通师立象数四失满战远格士音轻目条呢病始达深完今提求清王化空业思切怎非找片罗钱吗语元喜曾离飞科言干流欢约各即指合反题必该论交终林请医晚制球决传画保读运及则房早院量苦火布品近坐产答星精视五连司巴奇管类未朋且婚台夜青北队久乎越观落尽形影红爸百令周吧识步希亚术留市半热送兴造谈容极随演收首根讲整式取照办强石古华拿计您装似足双妻尼转诉米称丽客南领节衣站黑刻统断福城故历惊脸选包紧争另建维绝树系伤示愿持千史谁准联妇纪基买志静阿诗独复痛消社算\
這個們來時為說國著後會過對麼學發當沒樣種開總從無現頭經長兒愛給間兩親進話與見問爾點幾實聲車機氣別書體電門聽員許寫馬難結樂東記處讓應場報關張認內軍歲覺帶萬邊風師數滿戰遠輕條達業羅錢嗎語離飛歡約論終請醫決傳畫讀運則產視連類隊盡紅識術熱興談隨講辦強華計裝雙轉訴稱麗領節統斷歷驚臉選緊爭維絕樹傷願誰準聯婦紀買靜詩獨復";

/// How much a text reads like one, from below nought (it does not) to about one (it does).
fn plausibility(text: &str, encoding: &'static Encoding, errors: usize, usual: f32) -> f32 {
    let common = common_han();
    let (mut han_common, mut han_other, mut rare, mut kana, mut hangul, mut punct, mut half_kana) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
    let (mut lower, mut upper_ok, mut upper_bad, mut typographic, mut other, mut ascii_letters, mut high) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
    let cyrillic = encoding == WINDOWS_1251;
    let mut after_lower = false;
    for c in text.chars() {
        if c.is_ascii() {
            ascii_letters += f32::from(u8::from(c.is_ascii_alphabetic()));
            after_lower = c.is_ascii_lowercase();
            continue;
        }
        high += 1.0;
        let was_after_lower = after_lower;
        after_lower = false;
        match c {
            '\u{4E00}'..='\u{9FFF}' => {
                if common.contains(&c) {
                    han_common += 1.0
                } else {
                    han_other += 1.0
                }
            }
            '\u{3040}'..='\u{30FF}' => kana += 1.0,
            '\u{AC00}'..='\u{D7A3}' => hangul += 1.0,
            '\u{3000}'..='\u{303F}' | '\u{FF00}'..='\u{FF60}' | '\u{FFE0}'..='\u{FFE6}' => punct += 1.0,
            '\u{FF61}'..='\u{FF9F}' => half_kana += 1.0,
            '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{203B}' | '«' | '»' | '©' | '®' | '°' | '·' | '№' | '\u{A0}' | '§' => typographic += 1.0,
            'а'..='я' | 'ё' if cyrillic => {
                lower += 1.0;
                after_lower = true;
            }
            'А'..='Я' | 'Ё' if cyrillic => {
                if was_after_lower {
                    upper_bad += 1.0
                } else {
                    upper_ok += 1.0
                }
            }
            'ß'..='ö' | 'ø'..='ÿ' | 'œ' | 'š' | 'ž' if !cyrillic => {
                lower += 1.0;
                after_lower = true;
            }
            'À'..='Ö' | 'Ø'..='Þ' | 'Œ' | 'Š' | 'Ž' | 'Ÿ' if !cyrillic => {
                if was_after_lower {
                    upper_bad += 1.0
                } else {
                    upper_ok += 1.0
                }
            }
            '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}' | '\u{E000}'..='\u{F8FF}' | '\u{20000}'..='\u{3FFFF}' | '\u{FFFD}' | '\u{80}'..='\u{9F}' => rare += 1.0,
            _ => other += 1.0,
        }
    }
    if high == 0.0 {
        return 0.0;
    }
    let han = han_common + han_other;
    let letters = lower + upper_ok + upper_bad;
    let sum = if encoding == GB18030 || encoding == BIG5 {
        han_common + 0.5 * punct + 0.3 * typographic + 0.1 * han_other + 0.2 * kana - rare - hangul - half_kana - 0.5 * other
    } else if encoding == SHIFT_JIS {
        let sum = kana + 0.4 * han + 0.5 * punct - half_kana - rare - hangul - other;
        if kana * 10.0 < high { sum * 0.3 } else { sum }
    } else if encoding == EUC_KR {
        (hangul + 0.5 * punct - 0.5 * han - rare - kana - other) * usual
    } else {
        // Letters of an alphabet: small ones, and capitals where a word may start.
        let sum = lower + 0.3 * upper_ok + 0.5 * typographic - upper_bad - rare - other - han - kana - hangul - punct - half_kana;
        let share = letters / (letters + ascii_letters).max(1.0);
        // Russian is written in its own letters; the languages of the West add a few to ASCII.
        let fits = if cyrillic { (share / 0.3).min(1.0) } else { ((1.0 - share) / 0.5).min(1.0) };
        sum * fits
    };
    sum / high - 20.0 * errors as f32 / high
}

/// The widths of a character in a text of fixed width: two for those of East Asia.
fn is_wide(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{115F}' | '\u{2E80}'..='\u{A4CF}' | '\u{AC00}'..='\u{D7A3}' | '\u{F900}'..='\u{FAFF}' | '\u{FE30}'..='\u{FE4F}' | '\u{FF00}'..='\u{FF60}' | '\u{FFE0}'..='\u{FFE6}' | '\u{20000}'..='\u{3FFFF}')
}

fn width(line: &str) -> usize {
    line.chars().map(|c| if is_wide(c) { 2 } else { 1 }).sum()
}

fn is_blank(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{FEFF}' | '\u{200B}')
}

/// The width the lines of a text were broken at, where they were: most lines are then nearly as
/// long as the longest.
fn wrap_width(text: &str) -> Option<usize> {
    let mut widths: Vec<usize> = text.lines().map(|line| line.trim_end_matches(is_blank)).filter(|line| !line.is_empty()).take(4000).map(width).collect();
    if widths.len() < 8 {
        return None;
    }
    widths.sort_unstable();
    let full = widths[widths.len() * 95 / 100];
    if !(24..=132).contains(&full) {
        return None;
    }
    let near = widths.iter().filter(|width| **width * 10 >= full * 8 && **width <= full + 4).count();
    (near * 100 >= widths.len() * 45).then_some(full)
}

const NUMERALS: &str = "0123456789０１２３４５６７８９零〇一二两兩三四五六七八九十百千万萬壹贰貳叁參肆伍陆陸柒捌玖拾佰仟廿卅";

/// Words that stand alone as the heading of a part of a Chinese book.
const WORDS: [&str; 30] = [
    "序章", "序言", "序幕", "楔子", "引子", "前言", "后记", "後記", "尾声", "尾聲", "番外", "终章", "終章", "自序", "引言", "附录", "附錄", "结语", "結語", "后序", "後序", "题记",
    "題記", "简介", "簡介", "内容简介", "內容簡介", "作品相关", "完本感言", "序",
];

fn chinese_heading(body: &str) -> Option<u8> {
    let mut chars = body.chars();
    let first = chars.next()?;
    if first == '第' {
        let mut digits = 0;
        let mut unit = None;
        for c in chars.by_ref() {
            if NUMERALS.contains(c) && digits < 12 {
                digits += 1;
            } else {
                unit = Some(c);
                break;
            }
        }
        if digits == 0 {
            return None;
        }
        return match unit? {
            '卷' | '部' | '篇' | '集' | '册' | '冊' | '季' => Some(1),
            '章' | '回' | '话' | '話' | '幕' | '折' => Some(2),
            '节' | '節' => Some(3),
            _ => None,
        };
    }
    let separates = |c: char| is_blank(c) || "：:、.．—-·（(【[".contains(c);
    if first == '卷' {
        let rest = chars.as_str();
        let digits = rest.chars().take_while(|c| NUMERALS.contains(*c)).count();
        let after = rest.chars().nth(digits);
        return (digits > 0 && after.is_none_or(separates)).then_some(1);
    }
    if body.chars().take(21).count() > 20 {
        return None;
    }
    for word in WORDS {
        if let Some(rest) = body.strip_prefix(word) {
            let next = rest.chars().next();
            if next.is_none_or(|c| separates(c) || NUMERALS.contains(c)) {
                return Some(2);
            }
        }
    }
    None
}

fn is_number_word(word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    if word.bytes().all(|byte| byte.is_ascii_digit()) {
        return word.len() <= 5;
    }
    if word.len() <= 8 && word.bytes().all(|byte| b"ivxlcdm".contains(&byte)) {
        return true;
    }
    const NAMES: [&str; 36] = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen",
        "nineteen", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety", "hundred", "first", "second", "third", "fourth", "fifth", "sixth", "seventh",
        "last",
    ];
    word.split('-').all(|part| NAMES.contains(&part))
}

fn english_heading(line: &str) -> Option<u8> {
    let lower = line.to_ascii_lowercase();
    let word_end = lower.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(lower.len());
    let (word, rest) = lower.split_at(word_end);
    let closing = |c: char| ".:—–-".contains(c);
    match word {
        "chapter" | "part" | "book" | "volume" | "act" | "canto" => {
            let rest = rest.strip_prefix([' ', '\t'])?.trim_start();
            let number_end = rest.find(|c: char| c.is_whitespace() || closing(c) && c != '-').unwrap_or(rest.len());
            if !is_number_word(&rest[..number_end]) {
                return None;
            }
            let title = rest[number_end..].trim_start_matches(|c: char| c.is_whitespace() || closing(c));
            if title.ends_with(['.', ',', ';']) {
                return None;
            }
            Some(if matches!(word, "part" | "book" | "volume") { 1 } else { 2 })
        }
        "prologue" | "epilogue" | "preface" | "introduction" | "foreword" | "afterword" | "contents" | "acknowledgments" | "acknowledgements" | "appendix" | "interlude"
        | "postscript" => {
            let rest = rest.trim();
            let short = rest.is_empty() || rest.starts_with(closing) && !rest.ends_with(['.', ',', ';']) || word == "appendix" && rest.len() <= 3;
            short.then_some(2)
        }
        _ => None,
    }
}

/// Whether a line is the heading of a part of the book, and of which rank: 1 for volumes and
/// parts, 2 for chapters, 3 for what chapters are made of. `alone` tells that the line stands
/// by itself, not in the middle of a paragraph.
pub(crate) fn heading_of(line: &str, alone: bool) -> Option<(u8, String)> {
    let count = line.chars().take(61).count();
    if count > 60 {
        return None;
    }
    if line.starts_with('#') {
        let rank = line.bytes().take_while(|byte| *byte == b'#').count();
        let rest = &line[rank..];
        let title = rest.trim_matches(is_blank).trim_end_matches('#').trim_end_matches(is_blank);
        if rank <= 6 && rest.starts_with([' ', '\t']) && !title.is_empty() {
            return Some((rank as u8, title.to_string()));
        }
        return None;
    }
    let first = line.chars().next()?;
    if first.is_ascii() {
        return if alone && first.is_ascii_alphabetic() { english_heading(line).map(|rank| (rank, line.to_string())) } else { None };
    }
    if count > 40 || line.ends_with(['。', '，', '；', '、', '：', ',', ';', '”', '」']) {
        return None;
    }
    let body = line.trim_start_matches(|c: char| "☆★◆◇■□●○※＊【〖「『《〈".contains(c) || is_blank(c));
    let body = body.strip_prefix("正文").map_or(body, |rest| rest.trim_start_matches(is_blank));
    chinese_heading(body).map(|rank| (rank, line.to_string()))
}

/// The language a text is mostly in, where its script tells.
fn language_of(text: &str) -> &'static str {
    let (mut han, mut kana, mut hangul, mut cyrillic, mut other) = (0usize, 0usize, 0usize, 0usize, 0usize);
    for c in text.chars().filter(|c| !c.is_ascii()).take(20_000) {
        match c {
            '\u{4E00}'..='\u{9FFF}' => han += 1,
            '\u{3040}'..='\u{30FF}' => kana += 1,
            '\u{AC00}'..='\u{D7A3}' => hangul += 1,
            '\u{400}'..='\u{4FF}' => cyrillic += 1,
            _ => other += 1,
        }
    }
    let all = han + kana + hangul + cyrillic + other;
    if all < 20 {
        ""
    } else if kana * 20 > all {
        "ja"
    } else if hangul * 2 > all {
        "ko"
    } else if han * 2 > all {
        "zh"
    } else if cyrillic * 2 > all {
        "ru"
    } else {
        ""
    }
}

/// A book out of plain text.
pub(crate) fn book_of(text: &str, title: &str) -> Result<Book, Error> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let replaced;
    let text = if !text.contains('\n') && text.contains('\r') {
        replaced = text.replace('\r', "\n");
        replaced.as_str()
    } else {
        text
    };
    let wrap = wrap_width(text);

    // The blocks in their order; the headings with their rank.
    let mut blocks: Vec<(Block, u8)> = Vec::new();
    let mut paragraph = String::new();
    let mut before_blank = true;
    let mut before_width = 0usize;
    for raw in text.lines() {
        let line = raw.trim_matches(is_blank);
        if line.is_empty() {
            if !paragraph.is_empty() {
                blocks.push((Block::paragraph(std::mem::take(&mut paragraph)), 0));
            }
            before_blank = true;
            continue;
        }
        if let Some((rank, title)) = heading_of(line, wrap.is_none() || before_blank) {
            if !paragraph.is_empty() {
                blocks.push((Block::paragraph(std::mem::take(&mut paragraph)), 0));
            }
            blocks.push((Block::heading(rank, title), rank));
            before_blank = true;
            continue;
        }
        before_blank = false;
        let Some(full) = wrap else {
            blocks.push((Block::paragraph(line), 0));
            continue;
        };
        // In a text of broken lines a paragraph ends at an empty line, at a line that is set
        // in, and where the line before left room for the first word of this one.
        let first = line.chars().next().unwrap_or(' ');
        let first_word = if is_wide(first) { 2 } else { width(line.split(is_blank).next().unwrap_or("")) };
        let set_in = raw.starts_with(['\t', '\u{3000}']) || raw.starts_with("  ");
        if !paragraph.is_empty() && (set_in || before_width + 1 + first_word + 2 <= full) {
            blocks.push((Block::paragraph(std::mem::take(&mut paragraph)), 0));
        }
        if let Some(last) = paragraph.chars().next_back() {
            let hyphen = last == '-' && paragraph.chars().rev().nth(1).is_some_and(char::is_alphabetic);
            if !(is_wide(last) || is_wide(first)) && !hyphen {
                paragraph.push(' ');
            }
        }
        paragraph.push_str(line);
        before_width = width(raw.trim_end_matches(is_blank));
    }
    if !paragraph.is_empty() {
        blocks.push((Block::paragraph(paragraph), 0));
    }
    if blocks.is_empty() {
        return Err(Error::Damaged("the text file is empty".into()));
    }

    // The highest rank there is becomes the first: chapters without volumes are the top.
    let top = blocks.iter().map(|(_, rank)| *rank).filter(|rank| *rank > 0).min().unwrap_or(1);
    let mut sections: Vec<Section> = Vec::new();
    let mut outline = Vec::new();
    let mut current: Vec<Block> = Vec::new();
    let mut only_headings = true;
    let mut numbered = 0usize;
    for (mut block, rank) in blocks {
        if rank == 0 {
            only_headings = false;
            current.push(block);
            continue;
        }
        let level = (rank - top + 1).min(6);
        block.kind = BlockKind::Heading(level);
        // A chapter starts a section, unless only headings came before it in this one.
        if level <= 2 && !current.is_empty() && !only_headings {
            sections.push(Section { name: String::new(), blocks: std::mem::take(&mut current) });
        }
        if current.is_empty() {
            only_headings = true;
        }
        let anchor = if current.is_empty() {
            String::new()
        } else {
            numbered += 1;
            format!("heading-{numbered}")
        };
        if !anchor.is_empty() {
            block.anchors.push(anchor.clone());
        }
        outline.push(OutlineEntry { title: block.plain_text(), depth: level - 1, section: sections.len(), anchor });
        current.push(block);
    }
    if !current.is_empty() {
        sections.push(Section { name: String::new(), blocks: current });
    }
    let mut book = Book::of_text(title, sections);
    book.outline = outline;
    book.language = language_of(text).to_string();
    Ok(book)
}
