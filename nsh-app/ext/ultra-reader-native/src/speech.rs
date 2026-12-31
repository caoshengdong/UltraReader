//! Reading aloud: the sentences of a text, and the voices of the system that say them.

use std::io::Write as _;
use std::ops::Range;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};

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

/// The voice that is talking, and how many were started: a stopped one must not stop the next.
static TALKING: Mutex<(u64, Option<Child>)> = Mutex::new((0, None));

struct Wanted<'a> {
    voice: &'a str,
    /// As `zh`, or an empty text.
    language: &'a str,
    /// 1 is the voice's own pace.
    rate: f64,
}

/// The program that talks, with what it is told. The text comes last or through its input.
fn command(wanted: &Wanted, text: &str) -> (&'static str, Vec<String>) {
    let rate = if wanted.rate.is_finite() { wanted.rate.clamp(0.4, 3.0) } else { 1.0 };
    let mut arguments = Vec::new();
    if cfg!(target_os = "macos") {
        arguments.extend(["-r".to_owned(), format!("{}", (180.0 * rate).round())]);
        if !wanted.voice.is_empty() {
            arguments.extend(["-v".to_owned(), wanted.voice.to_owned()]);
        }
        arguments.extend(["-f".to_owned(), "-".to_owned()]);
        return ("say", arguments);
    }
    // Speech Dispatcher counts from -100 to 100.
    let pace = if rate >= 1.0 { (rate - 1.0) * 60.0 } else { (rate - 1.0) * 120.0 };
    arguments.extend(["--wait".to_owned(), "--rate".to_owned(), format!("{}", pace.round().clamp(-100.0, 100.0))]);
    if !wanted.language.is_empty() {
        arguments.extend(["--language".to_owned(), wanted.language.to_owned()]);
    }
    if !wanted.voice.is_empty() {
        arguments.extend(["--synthesis-voice".to_owned(), wanted.voice.to_owned()]);
    }
    arguments.extend(["--".to_owned(), text.to_owned()]);
    ("spd-say", arguments)
}

/// Says a text and returns when it is said or stopped: whether it was said to its end.
pub fn speak(text: &str, voice: &str, language: &str, rate: f64) -> Result<bool, String> {
    let (program, arguments) = command(&Wanted { voice, language, rate }, text);
    let mine = {
        let mut talking = TALKING.lock().map_err(|error| error.to_string())?;
        end(&mut talking.1);
        let mut child = Command::new(program).args(arguments)
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null())
            .spawn().map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => format!("missing: {program}"),
                _ => error.to_string(),
            })?;
        if let Some(mut input) = child.stdin.take() && program == "say" {
            // A voice that is gone already is noticed below.
            let _ = input.write_all(text.as_bytes());
        }
        talking.0 += 1;
        talking.1 = Some(child);
        talking.0
    };
    loop {
        {
            let mut talking = TALKING.lock().map_err(|error| error.to_string())?;
            if talking.0 != mine {
                return Ok(false);
            }
            let Some(child) = talking.1.as_mut() else { return Ok(false) };
            if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                talking.1 = None;
                return if status.success() { Ok(true) } else { Err(format!("{program}: {status}")) };
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn end(child: &mut Option<Child>) {
    let Some(mut child) = child.take() else { return };
    let _ = child.kill();
    let _ = child.wait();
    if cfg!(target_os = "linux") {
        // The program only asked for the speech; the service goes on until it is told.
        let _ = Command::new("spd-say").arg("--stop").stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

pub fn stop() {
    if let Ok(mut talking) = TALKING.lock() {
        talking.0 += 1;
        end(&mut talking.1);
    }
}

/// The lines of `say -v ?`: `Name   en_US    # Hello!`.
fn voices_of_say(list: &str) -> Vec<(String, String)> {
    list.lines().filter_map(|line| {
        let head = line.split(" #").next()?.trim_end();
        let at = head.rfind(char::is_whitespace)?;
        let (name, language) = (head[..at].trim_end(), &head[at + 1..]);
        (!name.is_empty() && language.len() >= 2).then(|| (name.to_owned(), language.replace('_', "-")))
    }).collect()
}

/// The lines of `spd-say -L`: a heading, then a name, a language and a variant.
fn voices_of_dispatcher(list: &str) -> Vec<(String, String)> {
    list.lines().skip(1).filter_map(|line| {
        let mut words = line.split_whitespace().rev();
        let (_, language) = (words.next()?, words.next()?);
        let name = line[..line.rfind(language)?].trim();
        (!name.is_empty()).then(|| (name.to_owned(), language.to_owned()))
    }).collect()
}

/// `[{"name", "language"}]`: the voices of the system.
pub fn voices() -> String {
    let (program, argument) = if cfg!(target_os = "macos") { ("say", ["-v", "?"].as_slice()) } else { ("spd-say", ["-L"].as_slice()) };
    let list = Command::new(program).args(argument).stdin(Stdio::null()).output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned()).unwrap_or_default();
    let mut found = if cfg!(target_os = "macos") { voices_of_say(&list) } else { voices_of_dispatcher(&list) };
    found.dedup();
    Value::from(found.into_iter().map(|(name, language)| json!({"name": name, "language": language})).collect::<Vec<_>>()).to_string()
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

    #[test]
    fn the_lists_of_voices_are_read() {
        assert_eq!(voices_of_say("Bad News            en_US    # Hello! My name is Bad News.\nEddy (Chinese (Taiwan)) zh_TW    # 你好\n"),
            [("Bad News".to_owned(), "en-US".to_owned()), ("Eddy (Chinese (Taiwan))".to_owned(), "zh-TW".to_owned())]);
        assert_eq!(voices_of_dispatcher("                NAME        LANGUAGE         VARIANT\n   English (America)          en-US            none\n   Chinese            cmn            none\n"),
            [("English (America)".to_owned(), "en-US".to_owned()), ("Chinese".to_owned(), "cmn".to_owned())]);
    }

    #[test]
    fn a_text_is_never_taken_for_an_option() {
        let (program, arguments) = command(&Wanted { voice: "", language: "en", rate: f64::NAN }, "--version");
        match program {
            "say" => assert!(!arguments.contains(&"--version".to_owned())),
            _ => assert_eq!(arguments[arguments.len() - 2..], ["--", "--version"]),
        }
    }
}
