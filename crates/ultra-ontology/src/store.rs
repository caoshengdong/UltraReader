//! The graphs of all books in one database, for what a single book cannot tell: which other books
//! tell of someone too. It holds nothing that cannot be made again from the records of the books.
//! And what is asked of a single graph, which is at hand: who is around someone, and how two are
//! connected.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use grafeo::{GrafeoDB, NodeId, Value};

use crate::{Entity, Kind, Ontology, Relation};

pub struct Store {
    db: GrafeoDB,
    path: Option<PathBuf>,
}

/// A book that tells of someone too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elsewhere {
    pub book: String,
    pub title: String,
    pub entity: String,
    pub name: String,
    pub about: String,
}

fn failed(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.to_string(),
        _ => String::new(),
    }
}

fn given(items: &[(&str, &str)]) -> HashMap<String, Value> {
    items.iter().map(|(name, value)| ((*name).to_owned(), Value::from(*value))).collect()
}

impl Store {
    /// Opens the database, or makes it. One that cannot be read is put aside: the caller makes the
    /// graphs again.
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        let db = match GrafeoDB::open(path) {
            Ok(db) => db,
            // Someone else has it open: that is no damage.
            Err(error) if error.to_string().contains("ocked") => return Err(failed(error)),
            Err(_) => {
                let aside = path.with_extension("damaged");
                std::fs::rename(path, aside).map_err(failed)?;
                GrafeoDB::open(path).map_err(failed)?
            }
        };
        Self::ready(db, Some(path.to_owned()))
    }

    pub fn in_memory() -> Result<Self, String> {
        Self::ready(GrafeoDB::new_in_memory(), None)
    }

    fn ready(db: GrafeoDB, path: Option<PathBuf>) -> Result<Self, String> {
        for property in ["book", "id"] {
            db.session().create_property_index(property).map_err(failed)?;
        }
        Ok(Self { db, path })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn rows(&self, query: &str, values: &[(&str, &str)]) -> Result<Vec<Vec<Value>>, String> {
        self.db.execute_cypher_with_params(query, given(values)).map(|found| found.into_rows()).map_err(failed)
    }

    /// Puts the graph of a book in the place of the one before, all or nothing.
    pub fn put(&self, book: &str, title: &str, graph: &Ontology) -> Result<(), String> {
        let mut session = self.db.session();
        session.begin_transaction().map_err(failed)?;
        let done = (|| -> Result<(), String> {
            session.execute_cypher_with_params("MATCH (n {book: $book}) DETACH DELETE n", given(&[("book", book)])).map_err(failed)?;
            session.create_node_with_props(&["Book"], [("book", Value::from(book)), ("title", Value::from(title))]).map_err(failed)?;
            let mut nodes: HashMap<&str, NodeId> = HashMap::new();
            for entity in &graph.entities {
                let node = session.create_node_with_props(&["Entity"], [
                    ("book", Value::from(book)), ("id", Value::from(entity.id.as_str())), ("kind", Value::from(entity.kind.name())), ("name", Value::from(entity.name.as_str())),
                    ("about", Value::from(entity.about.as_str())), ("weight", Value::from(i64::from(entity.weight))),
                ]).map_err(failed)?;
                nodes.insert(&entity.id, node);
            }
            for (index, relation) in graph.relations.iter().enumerate() {
                if let (Some(from), Some(to)) = (nodes.get(relation.from.as_str()), nodes.get(relation.to.as_str())) {
                    session.create_edge_with_props(*from, *to, "TIED", [
                        ("tie", Value::from(relation.tie.name())), ("label", Value::from(relation.label.as_str())), ("index", Value::from(index as i64)),
                    ]).map_err(failed)?;
                }
            }
            Ok(())
        })();
        match done {
            Ok(()) => session.commit().map_err(failed),
            Err(error) => {
                let _ = session.rollback();
                Err(error)
            }
        }
    }

    pub fn remove(&self, book: &str) -> Result<(), String> {
        self.rows("MATCH (n {book: $book}) DETACH DELETE n", &[("book", book)]).map(|_| ())
    }

    /// The books there are, and how much each tells of.
    pub fn books(&self) -> Result<Vec<(String, String, usize)>, String> {
        let rows = self.rows("MATCH (b:Book) OPTIONAL MATCH (e:Entity {book: b.book}) RETURN b.book, b.title, count(e) ORDER BY b.title", &[])?;
        Ok(rows.iter().map(|row| (text(&row[0]), text(&row[1]), if let Value::Int64(count) = row[2] { count as usize } else { 0 })).collect())
    }

    /// The other books that tell of the same: of the same kind and name.
    pub fn elsewhere(&self, book: &str, entity: &Entity) -> Result<Vec<Elsewhere>, String> {
        // What happens in one book does not happen in another, only because it is called the same.
        if entity.kind == Kind::Event {
            return Ok(Vec::new());
        }
        let rows = self.rows(
            "MATCH (e:Entity {id: $id}), (b:Book) WHERE e.book <> $book AND b.book = e.book RETURN e.book, b.title, e.id, e.name, e.about ORDER BY b.title",
            &[("id", &entity.id), ("book", book)],
        )?;
        Ok(rows.iter().map(|row| Elsewhere { book: text(&row[0]), title: text(&row[1]), entity: text(&row[2]), name: text(&row[3]), about: text(&row[4]) }).collect())
    }

    /// Everything on disk, so that the next start has nothing to make up for.
    pub fn close(self) -> Result<(), String> {
        self.db.close().map_err(failed)
    }
}

/// Who each one of a graph is tied to, by their places in it. They stand there in the order of their weight.
fn neighbours(graph: &Ontology) -> (HashMap<&str, usize>, HashMap<usize, Vec<usize>>) {
    let at: HashMap<&str, usize> = graph.entities.iter().enumerate().map(|(index, entity)| (entity.id.as_str(), index)).collect();
    let mut near: HashMap<usize, Vec<usize>> = HashMap::new();
    for relation in &graph.relations {
        if let (Some(from), Some(to)) = (at.get(relation.from.as_str()), at.get(relation.to.as_str())) {
            near.entry(*from).or_default().push(*to);
            near.entry(*to).or_default().push(*from);
        }
    }
    near.values_mut().for_each(|others| others.sort_unstable());
    (at, near)
}

/// The shortest way from one to another over at most so many relations, both ends included, or
/// nothing. A graph database would try every way there is, which takes long where all know all.
pub fn way<'a>(graph: &'a Ontology, from: &str, to: &str, steps: usize) -> Vec<&'a Entity> {
    let (at, near) = neighbours(graph);
    let (Some(from), Some(to)) = (at.get(from), at.get(to)) else { return Vec::new() };
    let mut before = HashMap::from([(*from, *from)]);
    let mut next = VecDeque::from([(*from, 0)]);
    while let Some((index, step)) = next.pop_front() {
        if index == *to {
            let mut found = vec![index];
            while found[found.len() - 1] != *from {
                found.push(before[&found[found.len() - 1]]);
            }
            return found.into_iter().rev().map(|index| &graph.entities[index]).collect();
        }
        if step == steps {
            continue;
        }
        for other in near.get(&index).into_iter().flatten() {
            if !before.contains_key(other) {
                before.insert(*other, index);
                next.push_back((*other, step + 1));
            }
        }
    }
    Vec::new()
}

/// Those around one of a graph, up to some steps away and at most so many, the nearest and
/// weightiest first, and what ties them. The one itself is the first.
pub fn around<'a>(graph: &'a Ontology, id: &str, steps: usize, most: usize) -> (Vec<&'a Entity>, Vec<&'a Relation>) {
    let (at, near) = neighbours(graph);
    let Some(start) = at.get(id) else { return Default::default() };
    let mut seen = HashSet::from([*start]);
    let mut found = vec![*start];
    let mut next = VecDeque::from([(*start, 0)]);
    while let Some((index, step)) = next.pop_front() {
        if step == steps {
            continue;
        }
        for other in near.get(&index).into_iter().flatten() {
            if found.len() < most && seen.insert(*other) {
                found.push(*other);
                next.push_back((*other, step + 1));
            }
        }
    }
    let ids: HashSet<&str> = found.iter().map(|index| graph.entities[*index].id.as_str()).collect();
    let relations = graph.relations.iter().filter(|relation| ids.contains(relation.from.as_str()) && ids.contains(relation.to.as_str())).collect();
    (found.into_iter().map(|index| &graph.entities[index]).collect(), relations)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Claim, Findings, Link, Tie, join};

    fn graph(names: &[&str], links: &[(usize, usize)]) -> Ontology {
        let findings = Findings {
            claims: names.iter().map(|name| Claim { kind: Kind::Person, name: (*name).into(), about: format!("{name}。"), ..Claim::default() }).collect(),
            links: links.iter().map(|(from, to)| Link { from: *from, to: *to, tie: Tie::Social, ..Link::default() }).collect(),
        };
        join::join(&[&findings], &[], 0, &[])
    }

    fn id(name: &str) -> String {
        join::id_of(Kind::Person, name)
    }

    /// A folder of its own for each test, gone afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("ultra-ontology-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn graphs_are_kept_and_asked() {
        let folder = Folder::new("kept");
        let path = folder.0.join("ontology.grafeo");
        let store = Store::open(&path).unwrap();
        let first = graph(&["刘邦", "张良", "韩信", "项羽", "虞姬"], &[(0, 1), (0, 2), (2, 3)]);
        store.put("one", "史记", &first).unwrap();
        store.put("two", "汉书", &graph(&["刘邦", "班超"], &[(0, 1)])).unwrap();
        // Written once more it is not there twice.
        store.put("one", "史记", &first).unwrap();
        assert_eq!(store.books().unwrap().iter().map(|(book, _, count)| (book.as_str(), *count)).collect::<Vec<_>>(), [("one", 5), ("two", 2)]);
        store.close().unwrap();

        let store = Store::open(&path).unwrap();
        let elsewhere = store.elsewhere("one", first.entity(&id("刘邦")).unwrap()).unwrap();
        assert_eq!((elsewhere.len(), elsewhere[0].title.as_str()), (1, "汉书"));
        store.remove("two").unwrap();
        assert!(store.elsewhere("one", first.entity(&id("刘邦")).unwrap()).unwrap().is_empty());
        store.close().unwrap();
    }

    #[test]
    fn a_damaged_database_is_put_aside() {
        let folder = Folder::new("damaged");
        let path = folder.0.join("ontology.grafeo");
        std::fs::write(&path, vec![7u8; 9000]).unwrap();
        let store = Store::open(&path).unwrap();
        assert!(store.books().unwrap().is_empty());
        assert!(path.with_extension("damaged").exists());
        store.close().unwrap();
    }

    #[test]
    fn the_nearest_are_shown_first() {
        let graph = graph(&["甲乙", "丙丁", "戊己", "庚辛"], &[(0, 1), (1, 2), (2, 3)]);
        let names = |steps, most| around(&graph, &id("甲乙"), steps, most).0.iter().map(|entity| entity.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(1, 10), ["甲乙", "丙丁"]);
        assert_eq!(names(2, 10), ["甲乙", "丙丁", "戊己"]);
        assert_eq!(names(9, 2), ["甲乙", "丙丁"]);
        assert_eq!(around(&graph, &id("甲乙"), 2, 10).1.len(), 2);
        assert!(around(&graph, "nobody", 2, 10).0.is_empty());
        let by = |from, to, steps| way(&graph, &id(from), &id(to), steps).iter().map(|entity| entity.name.clone()).collect::<Vec<_>>();
        assert_eq!(by("甲乙", "庚辛", 6), ["甲乙", "丙丁", "戊己", "庚辛"]);
        assert_eq!(by("庚辛", "丙丁", 2), ["庚辛", "戊己", "丙丁"]);
        assert!(by("甲乙", "庚辛", 2).is_empty());
        assert_eq!(by("甲乙", "甲乙", 6), ["甲乙"]);
        assert!(by("甲乙", "nobody", 6).is_empty());
    }
}
