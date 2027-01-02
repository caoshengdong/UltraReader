//! What the open document tells of: its text in parts to ask a model about, what was found in it,
//! and where that stands on the pages as they are now.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use ultra_book::model::{Book, Kind as BookKind};
use ultra_ontology::record::{Named, Record};
use ultra_ontology::share::{self, Contribution};
use ultra_ontology::store::{Store, around};
use ultra_ontology::text::{Part, Passage, find_quote, parts, size};
use ultra_ontology::{Entity, Evidence, Kind, Mention, Ontology, Relation, Spot, ask, check, layout};
use ultra_typeset::Place;

use crate::{SHOWN, books, data_home, pdf, speech, voices, write_whole};

struct Known {
    record: Record,
    parts: Arc<Vec<Part>>,
    graph: Arc<Ontology>,
    /// The graph the model was asked about as a whole. Its answer names the entities by their places in it.
    asked: Option<Arc<Ontology>>,
    /// When something was last asked or answered: it is being read.
    busy: Option<Instant>,
    /// The database has this graph.
    stored: bool,
}

/// The documents looked at last: reading one goes on while another is shown.
static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());
const MOST_KNOWN: usize = 4;
/// So long an answer may take before the document is no longer taken for one that is being read.
const READING: Duration = Duration::from_secs(1800);
static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn folder() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("ultrareader-knowledge-{}", std::process::id()));
    }
    data_home().join("ultrareader/knowledge")
}

fn file_of(id: &str) -> Result<PathBuf, String> {
    // The name is from outside: it must not lead anywhere else.
    if voices::is_plain(id) { Ok(folder().join(format!("{id}.json"))) } else { Err("name".to_owned()) }
}

fn save(record: &Record) -> Result<(), String> {
    let file = file_of(&record.book)?;
    std::fs::create_dir_all(folder()).map_err(|error| error.to_string())?;
    write_whole(&file, serde_json::to_string(record).map_err(|error| error.to_string())?.as_bytes())
}

/// The chapters a text is cut at: of a table of contents with several levels the highest whose
/// chapters are not all far too long for one question.
fn chapters(entries: Vec<(u32, usize, String)>, whole: usize) -> Vec<(usize, String)> {
    let deepest = entries.iter().map(|(depth, ..)| *depth).max().unwrap_or(0);
    let wanted = (whole / (3 * ask::PART_SIZE)).max(2);
    let level = (0..=deepest).find(|level| entries.iter().filter(|(depth, ..)| depth <= level).count() >= wanted).unwrap_or(deepest);
    let mut starts: Vec<(usize, String)> = entries.into_iter().filter(|(depth, ..)| *depth <= level).map(|(_, at, title)| (at, title)).collect();
    starts.sort_by_key(|(at, _)| *at);
    starts
}

fn cut(passages: Vec<Passage>, entries: Vec<(u32, usize, String)>) -> Vec<Part> {
    let whole = passages.iter().map(|passage| size(&passage.text)).sum();
    parts(passages, &chapters(entries, whole), ask::PART_SIZE)
}

fn parts_of_book(book: &Book) -> Vec<Part> {
    if book.kind == BookKind::Pictures {
        return Vec::new();
    }
    let mut passages = Vec::new();
    let mut starts = Vec::with_capacity(book.sections.len());
    for (section, content) in book.sections.iter().enumerate() {
        starts.push(passages.len());
        passages.extend(content.blocks.iter().enumerate().map(|(block, content)| Passage { spot: Spot(section as u32, block as u32), text: content.plain_text(), ..Passage::default() }));
    }
    let mut entries: Vec<(u32, usize, String)> = book.outline.iter().filter_map(|entry| {
        let blocks = &book.sections.get(entry.section)?.blocks;
        let block = if entry.anchor.is_empty() { 0 } else { blocks.iter().position(|block| block.anchors.contains(&entry.anchor)).unwrap_or(0) };
        Some((u32::from(entry.depth), starts[entry.section] + block, entry.title.trim().to_owned()))
    }).collect();
    if entries.is_empty() {
        entries = starts.into_iter().map(|at| (0, at, String::new())).collect();
    }
    cut(passages, entries)
}

/// Sentences are put together up to about this many characters: a line for the model to name.
const PASSAGE: usize = 400;

fn parts_of_pdf(document: &ultra_pdf::Document) -> Vec<Part> {
    let mut passages: Vec<Passage> = Vec::new();
    let mut starts = Vec::new();
    for page in 0..document.page_count() {
        starts.push(passages.len());
        let mut on_page = 0;
        let mut text = String::new();
        for sentence in document.parts(page, speech::sentences) {
            let sentence = sentence.text.trim().replace(['\r', '\n'], " ");
            if !text.is_empty() && text.chars().count() + sentence.chars().count() > PASSAGE {
                passages.push(Passage { spot: Spot(page as u32, on_page), text: std::mem::take(&mut text), ..Passage::default() });
                on_page += 1;
            }
            if text.ends_with(|c: char| c.is_ascii()) {
                text.push(' ');
            }
            text.push_str(&sentence);
        }
        if !text.is_empty() {
            passages.push(Passage { spot: Spot(page as u32, on_page), text, ..Passage::default() });
        }
    }
    let entries = document.outline().into_iter()
        .filter_map(|entry| Some((entry.depth.max(0) as u32, *starts.get(usize::try_from(entry.page).ok()?)?, entry.title.trim().to_owned()))).collect();
    cut(passages, entries)
}

/// The text of the open document in parts. A PDF that is shown as a book is still that PDF.
fn read_parts() -> Vec<Part> {
    match books::current().filter(|book| !book.is_reflowed()) {
        Some(book) => parts_of_book(book.source()),
        None => pdf::document().map(|document| parts_of_pdf(&document)).unwrap_or_default(),
    }
}

/// Does something with what is known of a document, which has been opened before.
fn with<T>(id: &str, act: impl FnOnce(&mut Known) -> Result<T, String>) -> Result<T, String> {
    let mut known = KNOWN.lock().unwrap();
    let at = known.iter().position(|known| known.record.book == id).ok_or("这本书的知识还没有打开")?;
    // The one looked at last is let go of last.
    let one = known.remove(at);
    known.push(one);
    act(known.last_mut().expect("it was just put there"))
}

impl Known {
    /// After the record changed.
    fn changed(&mut self) -> Result<(), String> {
        self.graph = Arc::new(self.record.ontology(&self.parts));
        self.stored = false;
        save(&self.record)
    }

    fn about(&self) -> Value {
        let parts: Vec<Value> = self.record.parts.iter().enumerate().map(|(number, part)| json!({
            "title": part.title, "piece": part.piece.0, "pieces": part.piece.1, "size": part.size, "read": self.record.found.contains_key(&(number as u32)),
        })).collect();
        json!({
            "parts": parts, "model": self.record.model, "author": self.record.author, "across": self.record.across.is_some(), "given": self.record.given.is_some(),
            "entities": self.graph.entities.len(), "relations": self.graph.relations.len(),
        })
    }
}

/// Who the open document says wrote it.
fn author() -> String {
    match books::current().filter(|book| !book.is_reflowed()) {
        Some(book) => book.source().author.trim().to_owned(),
        None => pdf::document().map(|document| document.meta(c"Author").trim().to_owned()).unwrap_or_default(),
    }
}

/// The part that has this place of the text, or the one before it. A PDF is counted by its pages.
pub fn part(id: &str, spot: Spot, offset: u32) -> Result<Value, String> {
    with(id, |known| {
        let starts = known.parts.iter().map(|part| part.passages.first().map(|passage| (passage.spot, passage.start.0)));
        Ok(starts.enumerate().take_while(|(_, start)| start.is_none_or(|start| start <= (spot, offset))).last().map_or(0, |(number, _)| number).into())
    })
}

/// Whether anything was ever found in a document. It costs nothing to ask.
pub fn is_known(id: &str) -> bool {
    file_of(id).is_ok_and(|file| file.is_file())
}

/// Opens what is known of the open document and tells of it.
pub fn open(id: &str, title: &str) -> Result<Value, String> {
    let file = file_of(id)?;
    // One whose text could not be read is looked at again.
    let is_whole = |known: &Known| !known.parts.is_empty() || known.record.parts.is_empty();
    if let Ok(Some(about)) = with(id, |known| Ok(is_whole(known).then(|| known.about()))) {
        return Ok(about);
    }
    // Another document may be open by now. Its text must not be taken for that of this one.
    let is_shown = || *SHOWN.lock().unwrap() == id;
    if !is_shown() {
        return Ok(Value::Null);
    }
    let parts = read_parts();
    let author = author();
    if !is_shown() {
        return Ok(Value::Null);
    }
    let kept = std::fs::read_to_string(&file).ok();
    let known = kept.as_deref().and_then(Record::read);
    if kept.is_some() && known.is_none() {
        // It is damaged, or of a newer version: it is put aside and not written over.
        std::fs::rename(&file, file.with_extension("unread")).map_err(|error| error.to_string())?;
    }
    let mut record = known.unwrap_or_else(|| Record::new(id, title, &author, &parts));
    record.suit(&parts);
    let graph = Arc::new(record.ontology(&parts));
    let known = Known { record, parts: Arc::new(parts), graph, asked: None, busy: None, stored: false };
    let about = known.about();
    let mut all = KNOWN.lock().unwrap();
    all.retain(|other| other.record.book != id);
    all.push(known);
    if all.len() > MOST_KNOWN {
        // One that is being read is needed for the answers to come, and the one just opened is what was asked for.
        let at = all[..all.len() - 1].iter().position(|known| known.busy.is_none_or(|since| since.elapsed() > READING)).unwrap_or(0);
        all.remove(at);
    }
    Ok(about)
}

/// How many names of other parts a question tells of.
const NAMES: usize = 80;

/// What to ask a model: about a part, or about what goes across them for -1.
pub fn question(id: &str, part: i32) -> Result<Value, String> {
    with(id, |known| {
        known.busy = Some(Instant::now());
        let about = ask::AboutBook { title: known.record.title.clone(), author: known.record.author.clone() };
        let question = match usize::try_from(part) {
            Ok(number) => ask::read(&about, known.parts.get(number).ok_or("没有这一章")?, &known.record.names(NAMES)),
            Err(_) => {
                let titles: Vec<String> = known.record.parts.iter().map(|part| part.title.clone()).collect();
                known.asked = Some(known.graph.clone());
                ask::join(&about, &known.graph, &titles)
            }
        };
        Ok(json!({"system": question.system, "text": question.text, "schema": question.schema}))
    })
}

/// Takes the answer to a question. An empty text means that it was not in the form asked for.
pub fn answer(id: &str, part: i32, text: &str, model: &str) -> Result<Value, String> {
    with(id, |known| {
        known.busy = Some(Instant::now());
        let report = match u32::try_from(part) {
            Ok(number) => {
                let Ok((findings, report)) = check::read(number, known.parts.get(number as usize).ok_or("没有这一章")?, text) else { return Ok(Value::Null) };
                known.record.take(number, findings);
                report
            }
            Err(_) => {
                let Ok(across) = check::join(known.asked.as_ref().unwrap_or(&known.graph), text) else { return Ok(Value::Null) };
                known.record.across = Some(across);
                check::Report::default()
            }
        };
        known.record.model = model.to_owned();
        known.changed()?;
        Ok(json!({"kept": report.kept, "dropped": report.dropped, "about": known.about()}))
    })
}

fn entity(entity: &Entity) -> Value {
    json!({
        "id": entity.id, "kind": entity.kind, "name": entity.name, "sort": entity.sort, "aliases": entity.aliases, "about": entity.about, "time": entity.time,
        "weight": entity.weight, "part": first_part(entity), "at": first_place(entity).map(|(_, spot, from)| (spot.0, spot.1, from)),
    })
}

/// Where something is told of first.
fn first_place(entity: &Entity) -> Option<(u32, Spot, u32)> {
    let told = entity.evidence.first().map(|evidence| (evidence.part, evidence.spot, evidence.from));
    told.into_iter().chain(entity.mentions.first().map(|mention| (mention.part, mention.spot, mention.from))).min()
}

/// The part something is told of first.
fn first_part(entity: &Entity) -> Option<u32> {
    first_place(entity).map(|(part, ..)| part)
}

fn relation(relation: &Relation) -> Value {
    json!({
        "from": relation.from, "to": relation.to, "tie": relation.tie, "label": relation.label, "about": relation.about, "concluded": relation.concluded,
        "places": relation.evidence.iter().map(place_of_evidence).collect::<Vec<_>>(),
    })
}

fn place_of_evidence(evidence: &Evidence) -> Value {
    json!({"part": evidence.part, "spot": evidence.spot, "from": evidence.from, "to": evidence.to, "quote": evidence.quote})
}

fn place_of_mention(mention: &Mention) -> Value {
    json!({"part": mention.part, "spot": mention.spot, "from": mention.from, "to": mention.to, "count": mention.count})
}

/// Everyone and everything, the weightiest first.
pub fn entities(id: &str) -> Result<Value, String> {
    with(id, |known| Ok(known.graph.entities.iter().map(entity).collect()))
}

/// Everything about one of them: where it is named, what ties it to others, and which other books tell of it.
pub fn details(id: &str, of: &str) -> Result<Value, String> {
    let graph = with(id, |known| Ok(known.graph.clone()))?;
    let Some(one) = graph.entity(of) else { return Ok(Value::Null) };
    let relations: Vec<Value> = graph.relations.iter().filter(|relation| relation.from == of || relation.to == of).filter_map(|tie| {
        let other = graph.entity(if tie.from == of { &tie.to } else { &tie.from })?;
        let mut told = relation(tie);
        told["other"] = json!({"id": other.id, "kind": other.kind, "name": other.name, "part": first_part(other)});
        Some(told)
    }).collect();
    // Without the database this one book is still known.
    let elsewhere = stored(id, |store| store.elsewhere(id, one)).unwrap_or_default();
    let mut told = entity(one);
    told["relations"] = relations.into();
    told["evidence"] = one.evidence.iter().map(place_of_evidence).collect();
    told["mentions"] = one.mentions.iter().map(place_of_mention).collect();
    told["elsewhere"] = elsewhere.iter().map(|other| json!({"book": other.book, "title": other.title, "about": other.about})).collect();
    Ok(told)
}

fn drawn(entities: &[&Entity], relations: &[&Relation]) -> Value {
    let placed: Vec<Value> = entities.iter().zip(layout::places(entities, relations)).map(|(one, (x, y))| {
        let mut told = entity(one);
        told["x"] = x.into();
        told["y"] = y.into();
        told
    }).collect();
    json!({"entities": placed, "relations": relations.iter().map(|one| relation(one)).collect::<Vec<_>>()})
}

/// A part of the graph for drawing: those around one, or for an empty text the weightiest of some kinds.
pub fn graph(id: &str, of: &str, steps: usize, most: usize, kinds: &str) -> Result<Value, String> {
    let graph = with(id, |known| Ok(known.graph.clone()))?;
    if !of.is_empty() {
        let (entities, relations) = around(&graph, of, steps, most);
        return Ok(drawn(&entities, &relations));
    }
    let kinds: Vec<Kind> = kinds.split(',').filter_map(Kind::from_name).collect();
    let entities: Vec<&Entity> = graph.entities.iter().filter(|entity| kinds.is_empty() || kinds.contains(&entity.kind)).take(most).collect();
    let ids: std::collections::HashSet<&str> = entities.iter().map(|entity| entity.id.as_str()).collect();
    let relations: Vec<&Relation> = graph.relations.iter().filter(|relation| ids.contains(relation.from.as_str()) && ids.contains(relation.to.as_str())).collect();
    Ok(drawn(&entities, &relations))
}

/// How two of them are connected: the entities on the shortest way, and what ties them.
pub fn way(id: &str, from: &str, to: &str) -> Result<Value, String> {
    let graph = with(id, |known| Ok(known.graph.clone()))?;
    let entities = ultra_ontology::store::way(&graph, from, to, 6);
    let relations: Vec<&Relation> = entities.windows(2).filter_map(|pair| {
        let ends = (&pair[0].id, &pair[1].id);
        graph.relations.iter().find(|relation| (&relation.from, &relation.to) == ends || (&relation.to, &relation.from) == ends)
    }).collect();
    Ok(drawn(&entities, &relations))
}

/// The records of all books, for making the database anew.
fn records() -> Vec<Record> {
    std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
        .filter_map(|path| Record::read(&std::fs::read_to_string(path).ok()?)).collect()
}

fn opened(folder: &Path) -> Result<Store, String> {
    // Another window of the reader may have it: this one then does with one in memory.
    let store = Store::open(&folder.join("graphs.grafeo")).or_else(|_| Store::in_memory())?;
    if store.books()?.is_empty() {
        for record in records().into_iter().filter(|record| !record.is_empty()) {
            store.put(&record.book, &record.title, &record.ontology(&[]))?;
        }
    }
    Ok(store)
}

/// Asks the database, once it has the graph of this book as it is now.
fn stored<T>(id: &str, ask: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
    let mut store = STORE.lock().unwrap();
    if store.is_none() {
        *store = Some(opened(&folder())?);
    }
    let store = store.as_ref().expect("it was just opened");
    let new = with(id, |known| Ok((!known.stored).then(|| (known.record.title.clone(), known.graph.clone()))))?;
    if let Some((title, graph)) = new {
        if graph.entities.is_empty() { store.remove(id)? } else { store.put(id, &title, &graph)? }
        with(id, |known| {
            // It may have changed again meanwhile.
            known.stored = Arc::ptr_eq(&known.graph, &graph);
            Ok(())
        })?;
    }
    ask(store)
}

/// Where a place of the text is on the pages now: `{"page", "rects"}`, or `null`.
pub fn place(id: &str, part: u32, spot: Spot, from: u32, to: u32) -> Result<Value, String> {
    let parts = with(id, |known| Ok(known.parts.clone()))?;
    let Some((passage, words)) = parts.get(part as usize).and_then(|part| part.words(spot, from, to)) else { return Ok(Value::Null) };
    match books::current() {
        Some(book) if !book.is_reflowed() => {
            // The book may be shown in other characters than it is kept in. There are as many of them.
            let shown = book.book().sections.get(spot.0 as usize).and_then(|section| section.blocks.get(spot.1 as usize)).map(|block| block.plain_text()).unwrap_or_default();
            let moved = |at: u32| {
                let count = passage.start.1 as usize + passage.text[..(at - passage.start.0) as usize].chars().count();
                shown.char_indices().nth(count).map_or(shown.len(), |(at, _)| at) as u32
            };
            let place = |at: u32| Place { section: spot.0, block: spot.1, offset: moved(at) };
            Ok(book.shown(place(from), place(to)))
        }
        Some(book) => Ok(book.on_origin(spot.0 as i32, |text| find_quote(text, words))),
        None => {
            let page = spot.0 as i32;
            let rects: Vec<Value> = pdf::document().map(|document| document.search(page, words)).unwrap_or_default().iter().flat_map(|found| &found.rects)
                .map(|rect| json!({"x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height})).collect();
            Ok(json!({"page": page, "rects": rects}))
        }
    }
}

fn named(graph: &Ontology, id: &str) -> Result<Named, String> {
    graph.entity(id).map(|entity| Named { kind: entity.kind, name: entity.name.clone() }).ok_or_else(|| "没有这一项".to_owned())
}

/// The reader does not want this one.
pub fn hide(id: &str, of: &str) -> Result<Value, String> {
    with(id, |known| {
        let named = named(&known.graph, of)?;
        known.record.hidden.push(named);
        known.changed()?;
        Ok(known.about())
    })
}

/// The reader says that two are one and the same. Answers with the one there is now.
pub fn unite(id: &str, one: &str, other: &str) -> Result<Value, String> {
    with(id, |known| {
        let (one, other) = (named(&known.graph, one)?, named(&known.graph, other)?);
        if one.kind != other.kind {
            return Err("只能合并同一类的两项".to_owned());
        }
        known.record.joined.same.push(vec![one.clone(), other]);
        known.changed()?;
        let folded = ultra_ontology::text::folded(&one.name);
        let now = known.graph.entities.iter()
            .find(|entity| entity.kind == one.kind && std::iter::once(&entity.name).chain(&entity.aliases).any(|name| ultra_ontology::text::folded(name) == folded));
        Ok(now.map_or(Value::Null, |entity| entity.id.clone().into()))
    })
}

/// Lets go of everything known of a document.
pub fn forget(id: &str) -> Result<(), String> {
    let file = file_of(id)?;
    KNOWN.lock().unwrap().retain(|known| known.record.book != id);
    for file in [file.with_extension("unread"), file] {
        match std::fs::remove_file(file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.to_string()),
            _ => {}
        }
    }
    // Other books tell of this one through the database, which may not have been needed yet.
    let mut store = STORE.lock().unwrap();
    if store.is_none() {
        *store = Some(opened(&folder())?);
    }
    store.as_ref().expect("it was just opened").remove(id)
}

/// What the reader would give to others of this book, as it would be sent.
pub fn gift(id: &str) -> Result<Value, String> {
    with(id, |known| {
        // What came from others is theirs: given again it would count twice.
        let gift = if known.record.given.is_some() {
            let own = Record { given: None, ..known.record.clone() };
            share::contribution(&own, &own.ontology(&known.parts), &known.parts)
        } else {
            share::contribution(&known.record, &known.graph, &known.parts)
        };
        gift.check().map_err(|refused| refused.name().to_owned())?;
        serde_json::to_value(&gift).map_err(|error| error.to_string())
    })
}

/// Takes what others gave of this book. An empty text takes it away again.
pub fn take(id: &str, text: &str) -> Result<Value, String> {
    let given = if text.is_empty() { None } else {
        let given: Contribution = serde_json::from_str(text).map_err(|_| "format".to_owned())?;
        given.check().map_err(|refused| refused.name().to_owned())?;
        Some(given.findings)
    };
    with(id, |known| {
        known.record.given = given;
        if let Some(given) = &mut known.record.given {
            share::suits(given, &known.parts);
        }
        known.changed()?;
        Ok(known.about())
    })
}

/// Under what the book is known to the server of all readers.
pub fn key(title: &str, author: &str) -> String {
    share::book_key(title, author)
}

/// Writes the graph to a file: everything as JSON, or for `.md` a list to read.
pub fn export(id: &str, path: &str) -> Result<(), String> {
    let (record, graph) = with(id, |known| Ok((known.record.clone(), known.graph.clone())))?;
    let content = if path.to_ascii_lowercase().ends_with(".md") {
        as_list(&record, &graph)
    } else {
        serde_json::to_string_pretty(&json!({
            "title": record.title, "author": record.author, "model": record.model, "chapters": record.parts.iter().map(|part| &part.title).collect::<Vec<_>>(),
            "entities": graph.entities, "relations": graph.relations,
        })).map_err(|error| error.to_string())?
    };
    write_whole(Path::new(path), content.as_bytes())
}

/// A list for notebooks that link pages by `[[names]]`.
fn as_list(record: &Record, graph: &Ontology) -> String {
    use std::fmt::Write;
    let mut text = format!("# {}\n", record.title);
    for kind in Kind::ALL {
        for (index, entity) in graph.entities.iter().filter(|entity| entity.kind == kind).enumerate() {
            if index == 0 {
                let _ = writeln!(text, "\n## {}", kind.name());
            }
            let aliases = if entity.aliases.is_empty() { String::new() } else { format!(" ({})", entity.aliases.join(", ")) };
            let _ = writeln!(text, "\n### {}{aliases}\n\n{}", entity.name, entity.about);
            for relation in graph.relations.iter().filter(|relation| relation.from == entity.id) {
                if let Some(other) = graph.entity(&relation.to) {
                    let label = if relation.label.is_empty() { relation.tie.name() } else { &relation.label };
                    let _ = writeln!(text, "- {label}: [[{}]]", other.name);
                }
            }
            for evidence in entity.evidence.iter().take(3).filter(|evidence| !evidence.quote.is_empty()) {
                let title = record.parts.get(evidence.part as usize).map(|part| part.title.as_str()).unwrap_or_default();
                let _ = writeln!(text, "> {} — {title}", evidence.quote);
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> String {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tests/data").join(name).to_string_lossy().into_owned()
    }

    /// Two that the text names, with words of it that name them.
    fn first_words(id: &str) -> (usize, Vec<String>) {
        with(id, |known| {
            let (number, part) = known.parts.iter().enumerate().max_by_key(|(_, part)| part.passages.iter().map(|passage| passage.text.len()).sum::<usize>()).ok_or("nothing")?;
            let text = &part.passages.iter().max_by_key(|passage| passage.text.len()).ok_or("nothing")?.text;
            Ok((number, text.split_whitespace().filter(|word| word.chars().count() > 5 && word.chars().all(char::is_alphabetic)).map(str::to_owned).take(3).collect()))
        }).unwrap()
    }

    fn said(words: &[String]) -> String {
        let one = |word: &String| json!({"kind": "person", "name": word, "sort": "", "aliases": [], "about": "Told of.", "quote": word});
        json!({
            "entities": [one(&words[0]), one(&words[1])], "events": [],
            "relations": [{"from": words[0], "to": words[1], "tie": "social", "label": "friends", "about": "", "quote": words[0]}],
        }).to_string()
    }

    /// The open document is shared by all, so the whole way is gone in one test.
    #[test]
    fn a_book_is_read_kept_and_asked() {
        let _alone = books::tests::ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = std::fs::remove_dir_all(folder());
        for (id, file) in [("a-book", "books/sample.epub"), ("a-pdf", "references.pdf")] {
            if file.ends_with(".pdf") {
                books::close();
                assert!(pdf::open(sample(file), "").is_ok());
            } else {
                books::typeset(&json!({}));
                books::open(&sample(file)).unwrap();
            }
            // While another one is shown, its text is not taken for this one's.
            "another".clone_into(&mut SHOWN.lock().unwrap());
            assert_eq!(open(id, file).unwrap(), Value::Null);
            id.clone_into(&mut SHOWN.lock().unwrap());
            let about = open(id, file).unwrap();
            let parts = about["parts"].as_array().unwrap().len();
            assert!(parts > 0, "{file}: {about}");
            let (part, words) = first_words(id);
            let asked = question(id, part as i32).unwrap();
            assert!(asked["text"].as_str().unwrap().contains(&words[0]), "{file}");

            assert_eq!(answer(id, part as i32, "I am sorry", "model").unwrap(), Value::Null);
            let taken = answer(id, part as i32, &said(&words), "model").unwrap();
            assert_eq!((taken["about"]["entities"].as_u64(), taken["about"]["relations"].as_u64()), (Some(2), Some(1)), "{file} {words:?}: {taken}");
            assert_eq!(taken["about"]["parts"][part]["read"], true);

            // Every place that is told of is found on a page.
            let all = entities(id).unwrap();
            let of = all[0]["id"].as_str().unwrap();
            let told = details(id, of).unwrap();
            assert_eq!(told["relations"].as_array().unwrap().len(), 1);
            let quoted = &told["evidence"][0];
            let number = |value: &Value| value.as_u64().unwrap() as u32;
            let found = place(id, number(&quoted["part"]), Spot(number(&quoted["spot"][0]), number(&quoted["spot"][1])), number(&quoted["from"]), number(&quoted["to"])).unwrap();
            assert!(!found["rects"].as_array().unwrap().is_empty(), "{file}: {quoted} is at {found}");
            assert!(!told["mentions"].as_array().unwrap().is_empty());

            let other = all[1]["id"].as_str().unwrap();
            assert_eq!(way(id, of, other).unwrap()["entities"].as_array().unwrap().len(), 2);
            assert_eq!(graph(id, of, 1, 20, "").unwrap()["entities"].as_array().unwrap().len(), 2);
            assert_eq!(graph(id, "", 1, 20, "place").unwrap()["entities"].as_array().unwrap().len(), 0);

            // As if the reader was started again.
            KNOWN.lock().unwrap().clear();
            assert_eq!(open(id, file).unwrap(), taken["about"]);
            // One that is being read stays, however many others are opened meanwhile.
            question(id, 0).unwrap();
            for number in 0..6 {
                let other = format!("other-{number}");
                other.clone_into(&mut SHOWN.lock().unwrap());
                open(&other, "").unwrap();
            }
            id.clone_into(&mut SHOWN.lock().unwrap());
            assert!(question(id, 0).is_ok() && question("other-0", 0).is_err());
            // The one opened last is there also when all others are being read.
            for number in 0..5 {
                let other = format!("busy-{number}");
                other.clone_into(&mut SHOWN.lock().unwrap());
                open(&other, "").unwrap();
                assert!(question(&other, 0).is_ok(), "{other}");
            }
            // One whose text was not there for a moment has it again when it is opened again.
            id.clone_into(&mut SHOWN.lock().unwrap());
            open(id, file).unwrap();
            with(id, |known| {
                known.parts = Arc::default();
                Ok(())
            }).unwrap();
            assert!(question(id, 0).is_err());
            open(id, file).unwrap();
            assert!(question(id, 0).is_ok());
            // The answer about the whole book is about those the question told of, whoever is hidden since.
            question(id, -1).unwrap();
            let before = with(id, |known| Ok(known.record.clone())).unwrap();
            let (first, second) = (all[0]["name"].clone(), all[1]["name"].clone());
            hide(id, of).unwrap();
            answer(id, -1, &json!({"same": [[1, 2]], "relations": []}).to_string(), "model").unwrap();
            let same = with(id, |known| Ok(known.record.across.clone().unwrap().same)).unwrap();
            assert_eq!(same.iter().flatten().map(|named| json!(named.name)).collect::<Vec<_>>(), [first, second]);
            with(id, |known| {
                known.record = before;
                known.changed()
            }).unwrap();
            // What is given and taken again adds nothing.
            let gift = gift(id).unwrap().to_string();
            assert_eq!(take(id, &gift).unwrap()["entities"], 2);
            assert_eq!(take(id, "{}").unwrap_err(), "format");
            assert_eq!(take(id, "").unwrap()["given"], false);
            for name in ["list.md", "all.json"] {
                let path = folder().join("out").join(name);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                export(id, &path.to_string_lossy()).unwrap();
                assert!(std::fs::read_to_string(path).unwrap().contains(&words[0]));
            }
            assert_eq!(hide(id, other).unwrap()["entities"], 1);
        }
        // A PDF is told of in the same words when it is set as a book.
        let (_, words) = first_words("a-pdf");
        let told = details("a-pdf", entities("a-pdf").unwrap()[0]["id"].as_str().unwrap()).unwrap();
        let before = &told["evidence"][0];
        let number = |value: &Value| value.as_u64().unwrap() as u32;
        books::open_text(&sample("references.pdf")).unwrap();
        let found = place("a-pdf", number(&before["part"]), Spot(number(&before["spot"][0]), number(&before["spot"][1])), number(&before["from"]), number(&before["to"])).unwrap();
        assert!(!found["rects"].as_array().unwrap().is_empty(), "{words:?} {before} is at {found}");
        books::close();

        // One that cannot be read is put aside, not written over.
        let file = folder().join("a-pdf.json");
        KNOWN.lock().unwrap().clear();
        std::fs::write(&file, "{\"format\": 99}").unwrap();
        assert_eq!(open("a-pdf", "").unwrap()["entities"], 0);
        assert!(std::fs::read_to_string(file.with_extension("unread")).unwrap().contains("99"));

        // A book that is forgotten is told of nowhere, even if the database was not needed before.
        assert_eq!(stored("a-pdf", |store| store.books()).unwrap().len(), 1);
        *STORE.lock().unwrap() = None;
        forget("a-book").unwrap();
        assert!(stored("a-pdf", |store| store.books()).unwrap().is_empty());

        forget("a-pdf").unwrap();
        assert!(entities("a-pdf").is_err() && !folder().join("a-pdf.json").exists());
        assert!(open("../away", "").is_err());
        *STORE.lock().unwrap() = None;
        std::fs::remove_dir_all(folder()).unwrap();
    }

    #[test]
    fn chapters_are_taken_from_the_level_that_suits() {
        let entries = || vec![(0, 0, "I".to_owned()), (1, 1, "I.1".to_owned()), (1, 5, "I.2".to_owned()), (0, 9, "II".to_owned())];
        assert_eq!(chapters(entries(), 1000).len(), 2);
        assert_eq!(chapters(entries(), 90 * ask::PART_SIZE).len(), 4);
        assert!(chapters(Vec::new(), 1000).is_empty());
    }
}
