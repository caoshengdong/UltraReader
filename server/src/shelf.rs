//! What was given, one file each, and what becomes of it once it was looked at.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ultra_ontology::Kind;
use ultra_ontology::share::{self, Contribution, SharedBook};
use ultra_ontology::text::folded;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Nobody has looked at it yet.
    Pending,
    Accepted,
    /// Not wanted. What it said is gone: only that it was refused is known, so that it need not be looked at again.
    Rejected,
    /// Its giver took it back. Nothing is left of it.
    Withdrawn,
}

/// What a file holds.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Kept<C> {
    state: State,
    /// Seconds since 1970.
    given: u64,
    /// Of the secret that takes it back. The secret itself is with the giver alone.
    secret: String,
    contribution: C,
}

/// What is told of something that was given.
#[derive(Clone, Debug, Serialize)]
pub struct About {
    pub id: String,
    pub state: State,
    pub given: u64,
    pub book: SharedBook,
    pub key: String,
    pub model: String,
    pub entities: usize,
    pub relations: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct BookEntry {
    pub key: String,
    pub title: String,
    pub author: String,
    pub contributions: usize,
    pub entities: usize,
    pub relations: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Found {
    pub kind: Kind,
    pub name: String,
    pub about: String,
    pub key: String,
    pub title: String,
}

pub enum Given {
    /// The secret is told where the giver did not bring the hash of one.
    New { id: String, secret: Option<String>, state: State },
    /// The very same was given before. It is `yours` where the same secret takes it back.
    Known { id: String, state: State, yours: bool },
    /// There is no room for more.
    Full,
    /// There is no room for more of this giver.
    Enough,
}

/// Who gives something.
#[derive(Clone, Debug, Default)]
pub struct Giver {
    /// Stands for their address, and is held in memory only.
    pub from: Option<u64>,
    /// The hash of a secret they made themselves. They still have it when the answer gets lost.
    pub hash: Option<String>,
}

/// How much is kept at most.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    /// Bytes of all files together.
    pub bytes: u64,
    /// Contributions nobody has looked at yet.
    pub pending: usize,
}

impl Default for Room {
    fn default() -> Self {
        Self { bytes: 1024 * 1024 * 1024, pending: 500 }
    }
}

/// One giver has at most this part of the room.
const SHARE: u64 = 8;
/// Of one book at most so many are joined: the most complete ones.
const MOST_JOINED: usize = 24;
/// So many joined books are held ready.
const MOST_READY: usize = 48;

struct Entry {
    about: About,
    secret: String,
    bytes: u64,
    from: Option<u64>,
    /// Of an accepted one. What waits is only on the disk: it may never be wanted.
    content: Option<Arc<Contribution>>,
}

/// A book under its key, and the file its places are of: empty where nobody gave any of that file.
type Wanted = (String, String);

pub struct Shelf {
    folder: PathBuf,
    room: Room,
    bytes: u64,
    entries: BTreeMap<String, Entry>,
    ready: VecDeque<(Wanted, Arc<Contribution>)>,
    /// Counts for every book the changes of what is handed out.
    changes: HashMap<String, u64>,
}

/// A joined book, or what it is to be joined from. That takes a while and is done without the shelf.
pub enum Book {
    Ready(Arc<Contribution>),
    Join(Joining),
}

pub struct Joining {
    wanted: Wanted,
    given: Vec<Arc<Contribution>>,
    changes: u64,
}

impl Joining {
    pub fn join(&self) -> Option<Arc<Contribution>> {
        share::together(&self.given, &self.wanted.1).map(Arc::new)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|since| since.as_secs()).unwrap_or_default()
}

fn about(id: &str, state: State, given: u64, one: &Contribution) -> About {
    About {
        id: id.to_owned(), state, given, book: one.book.clone(), key: share::book_key(&one.book.title, &one.book.author), model: one.model.clone(),
        entities: one.findings.claims.len(), relations: one.findings.links.len(),
    }
}

impl Shelf {
    pub fn open(folder: &Path, room: Room) -> std::io::Result<Self> {
        std::fs::create_dir_all(folder)?;
        let mut shelf = Self { folder: folder.to_owned(), room, bytes: 0, entries: BTreeMap::new(), ready: VecDeque::new(), changes: HashMap::new() };
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            let (Some(id), true) = (path.file_stem().and_then(|name| name.to_str()), path.extension().is_some_and(|kind| kind == "json")) else { continue };
            let bytes = std::fs::read(&path)?;
            match serde_json::from_slice::<Kept<Contribution>>(&bytes) {
                Ok(one) => {
                    let content = (one.state == State::Accepted).then(|| Arc::new(one.contribution.clone()));
                    let about = about(id, one.state, one.given, &one.contribution);
                    shelf.bytes += bytes.len() as u64;
                    shelf.entries.insert(id.to_owned(), Entry { about, secret: one.secret, bytes: bytes.len() as u64, from: None, content });
                }
                // One that is damaged must not keep the others from being had.
                Err(error) => eprintln!("left out {}: {error}", path.display()),
            }
        }
        Ok(shelf)
    }

    fn file(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{id}.json"))
    }

    /// Writes it whole or not at all, and has it on the shelf then.
    fn keep(&mut self, id: &str, state: State, given: u64, secret: String, contribution: Contribution) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(&Kept { state, given, secret: secret.clone(), contribution: &contribution })?;
        let partial = self.folder.join(format!("{id}.partial"));
        let mut file = std::fs::File::create(&partial)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        std::fs::rename(partial, self.file(id))?;
        let from = self.gone(id);
        let about = about(id, state, given, &contribution);
        self.bytes += bytes.len() as u64;
        if state == State::Accepted {
            self.changed(&about.key);
        }
        self.entries.insert(id.to_owned(), Entry { about, secret, bytes: bytes.len() as u64, from, content: (state == State::Accepted).then(|| Arc::new(contribution)) });
        Ok(())
    }

    /// Takes it off the shelf, and tells who gave it.
    fn gone(&mut self, id: &str) -> Option<u64> {
        let entry = self.entries.remove(id)?;
        self.bytes -= entry.bytes;
        if entry.content.is_some() {
            self.changed(&entry.about.key);
        }
        entry.from
    }

    /// What is handed out of a book is another now.
    fn changed(&mut self, key: &str) {
        *self.changes.entry(key.to_owned()).or_default() += 1;
        self.ready.retain(|((other, _), _)| other != key);
    }

    fn changes(&self, key: &str) -> u64 {
        self.changes.get(key).copied().unwrap_or_default()
    }

    /// How many wait to be looked at, and what they take. Where nobody looks, all count.
    fn waiting<'a>(&'a self, open: bool, whose: impl Fn(&Entry) -> bool + 'a) -> (usize, u64) {
        self.entries.values().filter(|entry| whose(entry) && (entry.about.state == State::Pending || (open && entry.about.state == State::Accepted)))
            .fold((0, 0), |(count, bytes), entry| (count + 1, bytes + entry.bytes))
    }

    /// Takes what was checked before. `open` has it handed out at once.
    pub fn take(&mut self, contribution: Contribution, open: bool, giver: Giver) -> std::io::Result<Given> {
        let bytes = serde_json::to_vec(&contribution)?;
        let id = digest(&bytes)[..32].to_owned();
        if let Some(known) = self.entries.get(&id) {
            return Ok(Given::Known { id, state: known.about.state, yours: giver.hash.is_some_and(|hash| hash == known.secret) });
        }
        let size = bytes.len() as u64;
        if self.bytes + size > self.room.bytes || (!open && self.waiting(false, |_| true).0 >= self.room.pending) {
            return Ok(Given::Full);
        }
        if giver.from.is_some() {
            let (count, bytes) = self.waiting(open, |entry| entry.from == giver.from);
            // One may always be given: a small room is not cut into parts nothing fits in.
            if count > 0 && (bytes + size > self.room.bytes / SHARE || (!open && count >= (self.room.pending / SHARE as usize).max(2))) {
                return Ok(Given::Enough);
            }
        }
        let (secret, hash) = match giver.hash {
            Some(hash) => (None, hash),
            None => {
                let mut random = [0u8; 24];
                getrandom::fill(&mut random).map_err(std::io::Error::other)?;
                let secret = hex(&random);
                let hash = digest(secret.as_bytes());
                (Some(secret), hash)
            }
        };
        let state = if open { State::Accepted } else { State::Pending };
        self.keep(&id, state, now(), hash, contribution)?;
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.from = giver.from;
        }
        Ok(Given::New { id, secret, state })
    }

    /// Takes something back. The answer does not tell whether the id or the secret was wrong.
    pub fn withdraw(&mut self, id: &str, secret: &str) -> std::io::Result<bool> {
        let Some(one) = self.entries.get(id).filter(|one| one.secret == digest(secret.as_bytes())) else { return Ok(false) };
        if one.about.state == State::Rejected {
            // That it was refused stays known, or it could be given again and again. Which book it was of does not.
            self.keep(id, State::Rejected, one.about.given, String::new(), Contribution::default())?;
            return Ok(true);
        }
        std::fs::remove_file(self.file(id))?;
        self.gone(id);
        Ok(true)
    }

    /// Has something handed out, or refuses it.
    pub fn judge(&mut self, id: &str, state: State) -> std::io::Result<bool> {
        let Some(mut one) = self.read(id)? else { return Ok(false) };
        if state == State::Rejected {
            one.contribution = Contribution { book: SharedBook { file: String::new(), ..one.contribution.book }, ..Contribution::default() };
        } else if one.state == State::Rejected {
            return Ok(false);
        }
        self.keep(id, state, one.given, one.secret, one.contribution)?;
        Ok(true)
    }

    fn read(&self, id: &str) -> std::io::Result<Option<Kept<Contribution>>> {
        // Only what is on the shelf is looked for on the disk: an id is from outside.
        if self.entries.contains_key(id) { Ok(Some(serde_json::from_slice(&std::fs::read(self.file(id))?)?)) } else { Ok(None) }
    }

    pub fn one(&self, id: &str) -> std::io::Result<Option<Contribution>> {
        Ok(self.read(id)?.map(|one| one.contribution))
    }

    /// Those in a state, for whoever looks at them.
    pub fn those(&self, state: State) -> Vec<About> {
        self.entries.values().filter(|one| one.about.state == state).map(|one| one.about.clone()).collect()
    }

    /// Everything that is handed out.
    fn accepted(&self) -> impl Iterator<Item = (&About, &Arc<Contribution>)> {
        self.entries.values().filter_map(|one| Some((&one.about, one.content.as_ref()?)))
    }

    pub fn books(&self, query: &str, most: usize) -> Vec<BookEntry> {
        let query = folded(query);
        let mut books: BTreeMap<&str, (bool, BookEntry)> = BTreeMap::new();
        for (about, _) in self.accepted() {
            let (wanted, book) = books.entry(&about.key).or_insert_with(|| (query.is_empty(), BookEntry {
                key: about.key.clone(), title: about.book.title.clone(), author: about.book.author.clone(), contributions: 0, entities: 0, relations: 0,
            }));
            *wanted |= folded(&about.book.title).contains(&query) || folded(&about.book.author).contains(&query);
            book.contributions += 1;
            book.entities = book.entities.max(about.entities);
            book.relations = book.relations.max(about.relations);
        }
        books.into_values().filter(|(wanted, _)| *wanted).take(most).map(|(_, book)| book).collect()
    }

    /// What all gave of a book. With `file` the places are those of this very file.
    pub fn book(&self, key: &str, file: &str) -> Option<Book> {
        let mut given: Vec<Arc<Contribution>> = self.accepted().filter(|(about, _)| about.key == key).map(|(_, one)| one.clone()).collect();
        if given.is_empty() {
            return None;
        }
        // Of a file nobody gave anything of, there are no places: it is the same for all such files.
        let file = if given.iter().any(|one| one.book.file == file) { file } else { "" };
        let wanted = (key.to_owned(), file.to_owned());
        if let Some((_, book)) = self.ready.iter().find(|(ready, _)| *ready == wanted) {
            return Some(Book::Ready(book.clone()));
        }
        given.sort_by_key(|one| (one.book.file != file, std::cmp::Reverse(one.findings.claims.len())));
        given.truncate(MOST_JOINED);
        Some(Book::Join(Joining { given, changes: self.changes(key), wanted }))
    }

    /// Holds a joined book ready, unless something was given or taken back meanwhile.
    pub fn joined(&mut self, joining: Joining, book: &Arc<Contribution>) {
        if joining.changes != self.changes(&joining.wanted.0) || self.ready.iter().any(|(ready, _)| *ready == joining.wanted) {
            return;
        }
        self.ready.push_back((joining.wanted, book.clone()));
        if self.ready.len() > MOST_READY {
            self.ready.pop_front();
        }
    }

    /// All that can be searched, for doing it without the shelf.
    pub fn all(&self) -> Vec<(String, Arc<Contribution>)> {
        self.accepted().map(|(about, one)| (about.key.clone(), one.clone())).collect()
    }
}

/// Where else someone or something is told of: each once for every book.
pub fn entities(all: &[(String, Arc<Contribution>)], query: &str, most: usize) -> Vec<Found> {
    let query = folded(query);
    if query.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(bool, Found)> = Vec::new();
    let mut known: HashMap<(&str, Kind, String), usize> = HashMap::new();
    for (key, given) in all {
        for claim in &given.findings.claims {
            let mut names = std::iter::once(&claim.name).chain(&claim.aliases).map(|name| folded(name)).filter(|name| name.contains(&query)).peekable();
            if names.peek().is_none() {
                continue;
            }
            let exact = names.any(|name| name == query);
            match known.get(&(key.as_str(), claim.kind, folded(&claim.name))) {
                Some(index) => {
                    let (part, one) = &mut found[*index];
                    *part &= !exact;
                    if claim.about.chars().count() > one.about.chars().count() {
                        one.about.clone_from(&claim.about);
                    }
                }
                None => {
                    known.insert((key, claim.kind, folded(&claim.name)), found.len());
                    found.push((!exact, Found { kind: claim.kind, name: claim.name.clone(), about: claim.about.clone(), key: key.clone(), title: given.book.title.clone() }));
                }
            }
        }
    }
    found.sort_by_key(|(part, _)| *part);
    found.into_iter().take(most).map(|(_, one)| one).collect()
}
