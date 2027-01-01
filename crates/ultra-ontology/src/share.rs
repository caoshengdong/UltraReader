//! What a reader gives to others: what the book tells of and how it belongs together, in the words
//! of the model. No sentence of the book goes along.

use std::borrow::Borrow;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::record::{Named, Record};
use crate::text::{Letters, Part, folded};
use crate::{Claim, Evidence, Findings, Kind, Link, Ontology, hash};

pub const FORMAT: u32 = 1;
/// What is given is free for everyone to use, without conditions.
pub const LICENCE: &str = "CC0-1.0";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedBook {
    pub title: String,
    #[serde(default)]
    pub author: String,
    /// Of the file, by its content. With the same one the places of the text are the same too.
    #[serde(default)]
    pub file: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Contribution {
    pub format: u32,
    pub licence: String,
    pub book: SharedBook,
    /// The model that read the book.
    #[serde(default)]
    pub model: String,
    /// How many of its parts were read, and how many there are.
    #[serde(default)]
    pub read: (u32, u32),
    pub findings: Findings,
}

/// The same book in other editions has the same key.
pub fn book_key(title: &str, author: &str) -> String {
    // What is in brackets is about the edition: `史记（全注全译）`, `Emma [Illustrated]`.
    let mut depth = 0usize;
    let plain: String = title.chars().filter(|c| match c {
        '(' | '（' | '[' | '【' => {
            depth += 1;
            false
        }
        ')' | '）' | ']' | '】' => {
            depth = depth.saturating_sub(1);
            false
        }
        _ => depth == 0,
    }).collect();
    let title = if folded(&plain).is_empty() { folded(title) } else { folded(&plain) };
    format!("{:016x}", hash(&format!("{title}\n{}", folded(author))))
}

/// A run of this many letters of the book in a row is a quotation.
const QUOTED: usize = 24;

/// Finds sentences a model copied where it should have used words of its own.
struct Copied(HashSet<u64>);

impl Copied {
    fn hash(letters: &[char]) -> u64 {
        letters.iter().fold(0xcbf2_9ce4_8422_2325, |hash, c| (hash ^ u64::from(u32::from(*c))).wrapping_mul(0x0100_0000_01b3))
    }

    fn of(parts: &[Part]) -> Self {
        Self(parts.iter().flat_map(|part| &part.passages).flat_map(|passage| {
            Letters::of(&passage.text).all.windows(QUOTED).map(Self::hash).collect::<Vec<_>>()
        }).collect())
    }

    fn own(&self, text: &str) -> String {
        let copied = Letters::of(text).all.windows(QUOTED).any(|letters| self.0.contains(&Self::hash(letters)));
        if copied { String::new() } else { text.to_owned() }
    }
}

/// What is given of a book.
pub fn contribution(record: &Record, book: &Ontology, parts: &[Part]) -> Contribution {
    let copied = Copied::of(parts);
    // Where it is said, without what is said there.
    let place = |evidence: &[Evidence]| evidence.iter().take(3).map(|one| Evidence { quote: String::new(), ..one.clone() }).collect::<Vec<_>>();
    // The weightiest are first: what is too much is of the least.
    let at: HashMap<&str, usize> = book.entities.iter().take(MOST_CLAIMS).enumerate().map(|(index, entity)| (entity.id.as_str(), index)).collect();
    let claims = book.entities.iter().take(MOST_CLAIMS).map(|entity| Claim {
        kind: entity.kind, name: entity.name.clone(), sort: entity.sort.clone(), aliases: entity.aliases.iter().take(MOST_ALIASES).cloned().collect(), about: copied.own(&entity.about),
        time: entity.time.clone(), evidence: place(&entity.evidence),
    }).collect();
    let links = book.relations.iter().filter_map(|relation| Some(Link {
        from: *at.get(relation.from.as_str())?, to: *at.get(relation.to.as_str())?, tie: relation.tie, label: relation.label.clone(),
        about: copied.own(&relation.about), evidence: place(&relation.evidence),
    })).take(MOST_LINKS).collect();
    Contribution {
        format: FORMAT, licence: LICENCE.to_owned(),
        book: SharedBook { title: record.title.clone(), author: record.author.clone(), file: record.book.clone() },
        model: record.model.clone(), read: (record.found.len() as u32, record.parts.len() as u32),
        findings: Findings { claims, links },
    }
}

/// The largest that is taken.
pub const MOST_CLAIMS: usize = 20_000;
pub const MOST_LINKS: usize = 60_000;
/// Of one.
const MOST_ALIASES: usize = 100;

/// Why something is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Format,
    Licence,
    /// Neither a title nor anything the book tells of.
    Empty,
    TooMuch,
    /// A text longer than a name or a note may be: it may be the book's.
    LongText,
    /// A sentence of the book.
    Quotation,
    /// A relation to nothing, or one that cannot be.
    Broken,
}

impl Refused {
    pub fn name(self) -> &'static str {
        match self {
            Refused::Format => "format",
            Refused::Licence => "licence",
            Refused::Empty => "empty",
            Refused::TooMuch => "too_much",
            Refused::LongText => "long_text",
            Refused::Quotation => "quotation",
            Refused::Broken => "broken",
        }
    }
}

impl Contribution {
    /// Whether it is what it should be. Asked by the server of everything it is sent, and by the
    /// reader of everything the server sends.
    pub fn check(&self) -> Result<(), Refused> {
        let long = |text: &str, most: usize| text.chars().count() > most;
        if self.format != FORMAT {
            return Err(Refused::Format);
        }
        if self.licence != LICENCE {
            return Err(Refused::Licence);
        }
        if folded(&self.book.title).is_empty() || self.findings.claims.is_empty() {
            return Err(Refused::Empty);
        }
        let Findings { claims, links } = &self.findings;
        if claims.len() > MOST_CLAIMS || links.len() > MOST_LINKS || claims.iter().any(|claim| claim.aliases.len() > MOST_ALIASES || claim.evidence.len() > 3)
            || links.iter().any(|link| link.evidence.len() > 3)
        {
            return Err(Refused::TooMuch);
        }
        if [&self.book.title, &self.book.author, &self.model].into_iter().any(|text| long(text, 300)) || long(&self.book.file, 80)
            || claims.iter().any(|claim| {
                [&claim.name, &claim.sort, &claim.time].into_iter().chain(&claim.aliases).any(|text| long(text, 60)) || long(&claim.about, 600)
            })
            || links.iter().any(|link| long(&link.label, 60) || long(&link.about, 600))
        {
            return Err(Refused::LongText);
        }
        if claims.iter().flat_map(|claim| &claim.evidence).chain(links.iter().flat_map(|link| &link.evidence)).any(|evidence| !evidence.quote.is_empty()) {
            return Err(Refused::Quotation);
        }
        let holds = |link: &Link| match (claims.get(link.from), claims.get(link.to)) {
            (Some(from), Some(to)) => link.from != link.to && link.tie.joins(from.kind, to.kind),
            _ => false,
        };
        // Each is there once: that is how they are given, and what makes them quick to join.
        let mut named = HashSet::new();
        let alone = claims.iter().all(|claim| {
            let name = folded(&claim.name);
            !name.is_empty() && named.insert((claim.kind, name))
        });
        if !alone || !links.iter().all(holds) {
            return Err(Refused::Broken);
        }
        Ok(())
    }
}

/// What several gave of one book, as one: what the most tell of comes first. The places are those
/// of `file`, as far as someone gave them.
pub fn together<C: Borrow<Contribution>>(contributions: &[C], file: &str) -> Option<Contribution> {
    let contributions: Vec<&Contribution> = contributions.iter().map(Borrow::borrow).collect();
    let first = *contributions.first()?;
    // The places in another edition mean nothing here.
    let suited: Vec<Findings> = contributions.iter().map(|given| {
        let mut findings = given.findings.clone();
        if file.is_empty() || given.book.file != file {
            findings.claims.iter_mut().for_each(|claim| claim.evidence.clear());
            findings.links.iter_mut().for_each(|link| link.evidence.clear());
        }
        findings
    }).collect();
    let mut book = crate::join::join(&suited.iter().collect::<Vec<_>>(), &[], 0, &[] as &[Named]);
    book.entities.sort_by_key(|entity| (std::cmp::Reverse(entity.support), std::cmp::Reverse(entity.weight)));
    let record = Record { title: first.book.title.clone(), author: first.book.author.clone(), book: file.to_owned(), ..Record::default() };
    let mut whole = contribution(&record, &book, &[]);
    whole.read = contributions.iter().map(|given| given.read).max().unwrap_or_default();
    let mut models: Vec<&str> = contributions.iter().map(|given| given.model.as_str()).filter(|model| !model.is_empty()).collect();
    models.sort_unstable();
    models.dedup();
    whole.model = models.join(", ").chars().take(300).collect();
    // A reader asks the same of it, and would refuse all of it.
    whole.check().is_ok().then_some(whole)
}

/// Whether what was given has the places of this very text.
pub fn suits(given: &mut Findings, parts: &[Part]) {
    let mend = |evidence: &mut Vec<Evidence>| {
        // The words are looked up here, where the book is.
        evidence.retain_mut(|one| match parts.get(one.part as usize).and_then(|part| part.words(one.spot, one.from, one.to)) {
            Some((_, quote)) if !quote.is_empty() => {
                quote.clone_into(&mut one.quote);
                true
            }
            _ => false,
        });
    };
    given.claims.iter_mut().for_each(|claim| mend(&mut claim.evidence));
    given.links.iter_mut().for_each(|link| mend(&mut link.evidence));
}

/// How many of each kind there are.
pub fn counts(findings: &Findings) -> HashMap<Kind, usize> {
    let mut counts = HashMap::new();
    for claim in &findings.claims {
        *counts.entry(claim.kind).or_default() += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Passage;
    use crate::{Spot, Tie};

    const LINE: &str = "项王军壁垓下，兵少食尽，汉军及诸侯兵围之数重。夜闻汉军四面皆楚歌，项王乃大惊曰。";

    fn parts() -> Vec<Part> {
        vec![Part { title: "本纪".into(), piece: (1, 1), passages: vec![Passage { spot: Spot(0, 0), text: LINE.into(), ..Passage::default() }] }]
    }

    fn given() -> Contribution {
        let mut record = Record::new("file", "史记（全本）", "司马迁", &parts());
        let evidence = |quote: &str| {
            let (from, to) = crate::text::find_quote(LINE, quote).unwrap();
            vec![Evidence { part: 0, spot: Spot(0, 0), from, to, quote: quote.into() }]
        };
        record.found.insert(0, Findings {
            claims: vec![
                Claim { kind: Kind::Person, name: "项羽".into(), aliases: vec!["项王".into()], about: LINE.into(), evidence: evidence("项王军壁垓下"), ..Claim::default() },
                Claim { kind: Kind::Place, name: "垓下".into(), about: "楚汉决战之地。".into(), evidence: evidence("垓下"), ..Claim::default() },
            ],
            links: vec![Link { from: 0, to: 1, tie: Tie::At, label: "驻军".into(), evidence: evidence("军壁垓下"), ..Link::default() }],
        });
        let book = record.ontology(&parts());
        contribution(&record, &book, &parts())
    }

    #[test]
    fn no_word_of_the_book_is_given() {
        let given = given();
        assert_eq!(given.check(), Ok(()));
        let sent = serde_json::to_string(&given).unwrap();
        assert!(!sent.contains("quote") && !sent.contains("军壁垓下") && !sent.contains("楚歌"), "{sent}");
        assert!(sent.contains("楚汉决战之地") && sent.contains("CC0-1.0"));
    }

    #[test]
    fn what_should_not_be_taken_is_told() {
        let mut quoted = given();
        quoted.findings.claims[0].evidence[0].quote = "项王军壁垓下".into();
        assert_eq!(quoted.check(), Err(Refused::Quotation));
        let mut long = given();
        long.findings.claims[1].about = "长".repeat(601);
        assert_eq!(long.check(), Err(Refused::LongText));
        let mut broken = given();
        broken.findings.links[0].to = 9;
        assert_eq!(broken.check(), Err(Refused::Broken));
        assert_eq!(Contribution { licence: "mine".into(), ..given() }.check(), Err(Refused::Licence));
        assert_eq!(Contribution { findings: Findings::default(), ..given() }.check(), Err(Refused::Empty));
    }

    #[test]
    fn a_reader_takes_what_was_made_of_the_most_that_is_taken() {
        let many = |from: usize| {
            let aliases = (from..from + MOST_ALIASES).map(|number| format!("别名{number}")).collect();
            Contribution { findings: Findings { claims: vec![Claim { kind: Kind::Person, name: "项羽".into(), aliases, ..Claim::default() }], links: vec![] }, ..given() }
        };
        assert_eq!((many(0).check(), many(90).check()), (Ok(()), Ok(())));
        let whole = together(&[many(0), many(90)], "").unwrap();
        assert_eq!((whole.check(), whole.findings.claims[0].aliases.len()), (Ok(()), MOST_ALIASES));

        // The same one again and again would take ages to join.
        let mut twice = many(0);
        twice.findings.claims.push(Claim { kind: Kind::Person, name: " 项羽".into(), ..Claim::default() });
        assert_eq!(twice.check(), Err(Refused::Broken));
        let claims = (0..MOST_CLAIMS).map(|number| Claim { kind: Kind::Person, name: format!("人物{number}"), aliases: (0..20).map(|other| format!("名{number}-{other}")).collect(), ..Claim::default() }).collect();
        let largest = Contribution { findings: Findings { claims, links: vec![] }, ..given() };
        let start = std::time::Instant::now();
        assert!(together(&[largest], "").is_some());
        assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
    }

    #[test]
    fn what_several_gave_becomes_one() {
        let other = Contribution {
            book: SharedBook { title: "史记".into(), author: "司马迁".into(), file: "another".into() }, model: "b".into(),
            findings: Findings { claims: vec![Claim { kind: Kind::Person, name: "项羽".into(), evidence: vec![Evidence { part: 9, ..Evidence::default() }], ..Claim::default() }], links: vec![] },
            ..given()
        };
        assert_eq!(book_key(&given().book.title, "司马迁"), book_key(&other.book.title, "司马迁"));
        assert_ne!(book_key("史记", ""), book_key("汉书", ""));
        let mut whole = together(&[given(), other], "file").unwrap();
        assert_eq!(whole.check(), Ok(()));
        assert_eq!(whole.findings.claims[0].name, "项羽");
        assert_eq!(whole.findings.claims[0].evidence.len(), 1);
        // The reader finds the words again in its own text.
        suits(&mut whole.findings, &parts());
        assert_eq!(whole.findings.claims[0].evidence[0].quote, "项王军壁垓下");
        assert!(together::<&Contribution>(&[], "").is_none());
    }
}
