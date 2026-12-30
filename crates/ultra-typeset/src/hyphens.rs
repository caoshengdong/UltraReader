//! Where a word may be parted at the end of a line, by the patterns that are installed on this system:
//! those of the `hyphen-*` packages, of LibreOffice and of macOS, which all are in the same form.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The patterns of a language after Liang: letters with the weights between them.
pub(crate) struct Patterns {
    weights: HashMap<Box<str>, Box<[u8]>>,
    longest: usize,
    /// The fewest letters before and after a hyphen.
    left: usize,
    right: usize,
}

/// The upper half of the second Latin table, from 0xA0.
const LATIN_2: &str = "\u{A0}Ą˘Ł¤ĽŚ§¨ŠŞŤŹ\u{AD}ŽŻ°ą˛ł´ľśˇ¸šşťź˝žżŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢßŕáâăäĺćçčéęëěíîďđńňóôőö÷řůúűüýţ˙";

fn decoded(data: &[u8]) -> Option<String> {
    let first = data.split(|byte| *byte == b'\n').next()?;
    let name = String::from_utf8_lossy(first).trim().trim_start_matches('\u{FEFF}').trim_start_matches("charset").trim().to_uppercase().replace('_', "-");
    match name.replace("ISO-8859", "ISO8859").as_str() {
        "ISO8859-1" | "ISO8859-15" => Some(data.iter().map(|byte| char::from(*byte)).collect()),
        "ISO8859-2" => {
            let table: Vec<char> = LATIN_2.chars().collect();
            Some(data.iter().map(|byte| if *byte < 0xA0 { char::from(*byte) } else { table[usize::from(*byte - 0xA0)] }).collect())
        }
        "UTF-8" => Some(String::from_utf8_lossy(data).into_owned()),
        _ => None,
    }
}

impl Patterns {
    fn read(data: &[u8]) -> Option<Self> {
        let text = decoded(data)?;
        let mut patterns = Self { weights: HashMap::new(), longest: 0, left: 2, right: 3 };
        for line in text.lines().skip(1).map(str::trim) {
            let number = |name: &str| line.strip_prefix(name).and_then(|rest| rest.trim().parse::<usize>().ok());
            if let Some(count) = number("LEFTHYPHENMIN") {
                patterns.left = count.clamp(2, 9);
            } else if let Some(count) = number("RIGHTHYPHENMIN") {
                patterns.right = count.clamp(2, 9);
            } else if line == "NEXTLEVEL" {
                // What came before parts compounds; what follows parts words.
                patterns.weights.clear();
                patterns.longest = 0;
            }
            // A pattern with a slash would change the letters around the hyphen.
            if line.is_empty() || line.starts_with(['%', '#']) || line.contains(['/', ' ', '=', '\'']) || line.bytes().any(|byte| byte.is_ascii_uppercase()) {
                continue;
            }
            let mut letters = String::new();
            let mut weights = vec![0u8];
            for c in line.chars() {
                if let Some(weight) = c.to_digit(10) {
                    *weights.last_mut()? = weight as u8;
                } else {
                    letters.push(c);
                    weights.push(0);
                }
            }
            patterns.longest = patterns.longest.max(weights.len() - 1);
            patterns.weights.insert(letters.into(), weights.into());
        }
        (!patterns.weights.is_empty()).then_some(patterns)
    }

    /// The places in a word, in letters from its start, where it may be parted.
    pub(crate) fn parts(&self, word: &str) -> Vec<usize> {
        let count = word.chars().count();
        if count < self.left + self.right || !(5..=60).contains(&count) {
            return Vec::new();
        }
        let mut letters = vec!['.'];
        // A letter that is two in lower case would move the places.
        letters.extend(word.chars().map(|c| c.to_lowercase().next().unwrap_or(c)));
        letters.push('.');
        let mut weights = vec![0u8; letters.len() + 1];
        let mut key = String::new();
        for from in 0..letters.len() {
            key.clear();
            for c in letters[from..].iter().take(self.longest) {
                key.push(*c);
                if let Some(found) = self.weights.get(key.as_str()) {
                    for (at, weight) in found.iter().enumerate() {
                        weights[from + at] = weights[from + at].max(*weight);
                    }
                }
            }
        }
        (self.left..=count - self.right).filter(|at| weights[at + 1] % 2 == 1).collect()
    }
}

fn folders() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/share/hyphen")).into_iter().collect();
    found.extend(["/usr/share/hyphen", "/usr/local/share/hyphen", "/opt/homebrew/share/hyphen"].map(PathBuf::from));
    for office in ["/usr/lib/libreoffice/share/extensions", "/usr/lib64/libreoffice/share/extensions", "/opt/libreoffice/share/extensions", "/Applications/LibreOffice.app/Contents/Resources/extensions"] {
        let mut inside: Vec<PathBuf> = std::fs::read_dir(office).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        inside.sort();
        found.extend(inside);
    }
    found.push("/System/Library/ScreenReader/BrailleTables/LiblouisBrailleTranslator.brailletable/Contents/Resources/liblouis/tables".into());
    found
}

/// The languages there are patterns for, as `en_US`, with the file of each. The first folder wins.
fn installed() -> &'static Vec<(String, PathBuf)> {
    static INSTALLED: OnceLock<Vec<(String, PathBuf)>> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        for folder in folders() {
            let mut here: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
            here.sort();
            for path in here {
                let name = path.file_name().and_then(|name| name.to_str()).and_then(|name| name.strip_prefix("hyph_")?.strip_suffix(".dic"));
                if let Some(name) = name.filter(|name| !name.starts_with("brl")).map(|name| name.replace('-', "_"))
                    && !found.iter().any(|(known, _)| *known == name) {
                    found.push((name, path));
                }
            }
        }
        found
    })
}

/// Which of the `names` goes with a language such as `en`, `en-GB` or `pt_BR`.
fn choose<'a>(language: &str, names: impl Iterator<Item = &'a str> + Clone) -> Option<&'a str> {
    let tag = language.trim().replace('-', "_").to_lowercase();
    let mut parts = tag.split('_');
    let main = match parts.next()? {
        "" => return None,
        "eng" => "en",
        "ger" | "deu" => "de",
        "fre" | "fra" => "fr",
        "spa" => "es",
        "ita" => "it",
        "por" => "pt",
        "rus" => "ru",
        "dut" | "nld" => "nl",
        "pol" => "pl",
        "no" => "nb",
        main => main,
    };
    let region = parts.next_back().unwrap_or(if main == "en" { "us" } else { main });
    let exact = format!("{main}_{region}");
    let mut of_language = names.filter(|name| name.to_lowercase().split('_').next() == Some(main));
    of_language.clone().find(|name| name.to_lowercase() == exact).or_else(|| of_language.next())
}

/// The patterns for a language, if there are any on this system. They are read once.
pub(crate) fn patterns(language: &str) -> Option<Arc<Patterns>> {
    type Known = HashMap<String, Option<Arc<Patterns>>>;
    static KNOWN: OnceLock<Mutex<Known>> = OnceLock::new();
    let installed = installed();
    let name = choose(language, installed.iter().map(|(name, _)| name.as_str()))?;
    let mut known = KNOWN.get_or_init(Mutex::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    known.entry(name.to_owned()).or_insert_with(|| {
        let path = &installed.iter().find(|(known, _)| known == name)?.1;
        Patterns::read(&std::fs::read(path).ok()?).map(Arc::new)
    }).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(patterns: &Patterns, word: &str) -> String {
        let parts = patterns.parts(word);
        word.chars().enumerate().flat_map(|(at, c)| parts.contains(&at).then_some('-').into_iter().chain([c])).collect()
    }

    #[test]
    fn words_are_parted_by_the_patterns_of_a_file() {
        // The patterns that part this word in the paper of Liang.
        let patterns = Patterns::read(b"ISO8859-1\nLEFTHYPHENMIN 2\n% a remark\nhy3ph\nhe2n\nhena4\nhen5at\n1na\nn2at\n1tio\n2io\no2n\n").unwrap();
        assert_eq!(shown(&patterns, "hyphenation"), "hy-phen-ation");
        assert_eq!(shown(&patterns, "Hyphenation"), "Hy-phen-ation");
        assert_eq!(shown(&patterns, "hyph"), "hyph");
        assert_eq!(shown(&patterns, ""), "");
        let polish = Patterns::read(b"ISO8859-2\n\xB3\xF31d\xBC\n").unwrap();
        assert_eq!(shown(&polish, "xałódźxx"), "xałó-dźxx");
        assert!(Patterns::read(b"KOI8-R\na1b\n").is_none());
        assert!(Patterns::read(b"").is_none());
        let levels = Patterns::read("UTF-8\na1b\nNEXTLEVEL\nc1d\n".as_bytes()).unwrap();
        assert_eq!(shown(&levels, "xxabxcdxx"), "xxabxc-dxx");
    }

    #[test]
    fn a_language_gets_the_patterns_of_its_country_or_of_another() {
        let names = ["de_AT", "de_DE", "en_AU", "en_US", "nb_NO", "pt_PT"];
        let choose = |language| choose(language, names.iter().copied());
        assert_eq!(choose("en"), Some("en_US"));
        assert_eq!(choose("en-GB"), Some("en_AU"));
        assert_eq!(choose("de"), Some("de_DE"));
        assert_eq!(choose("de-at"), Some("de_AT"));
        assert_eq!(choose("deu"), Some("de_DE"));
        assert_eq!(choose("pt-BR"), Some("pt_PT"));
        assert_eq!(choose("no"), Some("nb_NO"));
        assert_eq!(choose("zh-CN"), None);
        assert_eq!(choose(""), None);
    }
}
