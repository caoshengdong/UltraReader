//! The voices of the system, through the program that talks with them.

use std::io::Write as _;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};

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
