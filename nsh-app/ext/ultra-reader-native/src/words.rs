//! The reader's dictionaries. Each is opened when a word is first looked for in it, and stays open.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use serde_json::{Value, json};
use ultra_book::dictionary::{Dictionary, dictionaries_in};

struct Open {
    path: PathBuf,
    changed: Option<SystemTime>,
    /// None for one that is broken, so that it is not tried again for every word.
    dictionary: Option<Arc<Dictionary>>,
}

static OPEN: Mutex<Vec<Open>> = Mutex::new(Vec::new());

fn opened(path: &Path) -> Option<Arc<Dictionary>> {
    let changed = std::fs::metadata(path).and_then(|data| data.modified()).ok();
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = open.iter().find(|known| known.path == path && known.changed == changed) {
        return known.dictionary.clone();
    }
    open.retain(|known| known.path != path);
    let dictionary = Dictionary::open(path).map(Arc::new);
    open.push(Open { path: path.to_owned(), changed, dictionary: dictionary.clone() });
    dictionary
}

/// `[{"path", "name", "words"}]` of the dictionaries in a folder.
pub fn list(folder: &str) -> Value {
    let found: Vec<Value> = dictionaries_in(Path::new(folder)).iter().filter_map(|path| {
        let dictionary = opened(path)?;
        Some(json!({"path": path.to_str()?, "name": dictionary.name(), "words": dictionary.word_count()}))
    }).collect();
    json!(found)
}

/// `[{"dictionary", "word", "text"}]`, by the order of the dictionaries.
pub fn look_up(paths: &[String], text: &str) -> Value {
    let mut found = Vec::new();
    for path in paths {
        let Some(dictionary) = opened(Path::new(path)) else { continue };
        for article in dictionary.look_up(text) {
            found.push(json!({"dictionary": dictionary.name(), "word": article.word, "text": article.text}));
        }
    }
    // What was taken away is let go of.
    OPEN.lock().unwrap_or_else(PoisonError::into_inner).retain(|known| paths.iter().any(|path| Path::new(path) == known.path));
    json!(found)
}
