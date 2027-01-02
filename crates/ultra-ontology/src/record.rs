//! What is known of one book, as it is kept in a file: everything a graph can be made of again.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::text::{Part, PartAbout};
use crate::{Evidence, Findings, Kind, Ontology, Tie, check, join};

/// One of an ontology, by what stays the same when it is joined anew.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub kind: Kind,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcrossLink {
    pub from: Named,
    pub to: Named,
    pub tie: Tie,
    pub label: String,
    pub about: String,
}

/// What goes across the parts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Across {
    /// Each a group of names for one.
    #[serde(default)]
    pub same: Vec<Vec<Named>>,
    #[serde(default)]
    pub links: Vec<AcrossLink>,
}

pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub format: u32,
    /// Of the file, by its content.
    pub book: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    /// Which model read it.
    #[serde(default)]
    pub model: String,
    pub parts: Vec<PartAbout>,
    /// By the number of the part.
    #[serde(default)]
    pub found: BTreeMap<u32, Findings>,
    #[serde(default)]
    pub across: Option<Across>,
    /// What was found in parts that are not there any more, because the text is cut in another way
    /// now. It was paid for, so it is kept and told of until its part is read again.
    #[serde(default)]
    pub apart: Vec<(PartAbout, Findings)>,
    /// What other readers gave.
    #[serde(default)]
    pub given: Option<Findings>,
    /// Those the reader said are the same.
    #[serde(default)]
    pub joined: Across,
    /// Those the reader does not want.
    #[serde(default)]
    pub hidden: Vec<Named>,
}

/// Goes through all places, and leaves out those `act` says no to.
fn each_evidence(findings: &mut Findings, mut act: impl FnMut(&mut Evidence) -> bool) {
    findings.claims.iter_mut().for_each(|claim| claim.evidence.retain_mut(&mut act));
    findings.links.iter_mut().for_each(|link| link.evidence.retain_mut(&mut act));
}

/// Looks for the words of a place in a text that is cut in another way now. Words that stand
/// there more than once are left without a place: it is not known which of them was meant.
fn find_again(evidence: &mut Evidence, parts: &[Part]) -> bool {
    let same = parts.iter().position(|part| part.words(evidence.spot, evidence.from, evidence.to).is_some_and(|(_, words)| words == evidence.quote));
    if let Some(number) = same {
        evidence.part = number as u32;
        return true;
    }
    if evidence.quote.is_empty() {
        return false;
    }
    let mut found = parts.iter().enumerate().flat_map(|(number, part)| part.passages.iter().map(move |passage| (number, passage)))
        .flat_map(|(number, passage)| passage.text.match_indices(&evidence.quote).map(move |(at, _)| (number, passage, at)));
    let (Some((number, passage, at)), None) = (found.next(), found.next()) else { return false };
    evidence.part = number as u32;
    evidence.spot = passage.spot;
    evidence.from = passage.start.0 + at as u32;
    evidence.to = evidence.from + evidence.quote.len() as u32;
    true
}

impl Record {
    pub fn new(book: &str, title: &str, author: &str, parts: &[Part]) -> Self {
        Self { format: FORMAT, book: book.to_owned(), title: title.to_owned(), author: author.to_owned(), parts: parts.iter().map(Part::about).collect(), ..Self::default() }
    }

    /// A record read from a file, or `None` where it is of another format or none.
    pub fn read(text: &str) -> Option<Self> {
        let mut record = serde_json::from_str::<Self>(text).ok().filter(|record| record.format == FORMAT)?;
        // Answers were not always held against the order of the text.
        record.found.values_mut().chain(record.apart.iter_mut().map(|(_, findings)| findings)).for_each(check::put_in_order);
        Some(record)
    }

    /// Takes the text as it is cut now. What was found in a part whose text is still there stays.
    pub fn suit(&mut self, parts: &[Part]) {
        let now: Vec<PartAbout> = parts.iter().map(Part::about).collect();
        // A text that cannot be read is no reason to give up what was found in it.
        if now == self.parts || now.is_empty() {
            return;
        }
        let found = std::mem::take(&mut self.found);
        let mut kept: Vec<(PartAbout, Findings)> = std::mem::take(&mut self.apart);
        kept.extend(found.into_iter().filter_map(|(number, findings)| Some((self.parts.get(number as usize)?.clone(), findings))));
        for (number, about) in now.iter().enumerate() {
            if let Some(at) = kept.iter().rposition(|(part, _)| part.hash == about.hash) {
                let (_, mut findings) = kept.remove(at);
                // The places name the part they are in.
                each_evidence(&mut findings, |evidence| {
                    evidence.part = number as u32;
                    true
                });
                self.found.insert(number as u32, findings);
            }
        }
        for (_, findings) in &mut kept {
            each_evidence(findings, |evidence| find_again(evidence, parts));
        }
        self.apart = kept;
        self.parts = now;
    }

    /// Takes what was found in a part. What an earlier cut of the same text told of it is done with.
    pub fn take(&mut self, number: u32, findings: Findings) {
        self.found.insert(number, findings);
        let (complete, found) = (self.is_complete(), &self.found);
        self.apart.retain(|(_, old)| {
            let mut places = old.claims.iter().flat_map(|claim| &claim.evidence).peekable();
            !complete && (places.peek().is_none() || places.any(|evidence| !found.contains_key(&evidence.part)))
        });
        // It was concluded from fewer parts.
        self.across = None;
    }

    pub fn is_empty(&self) -> bool {
        self.found.is_empty() && self.apart.is_empty() && self.given.is_none()
    }

    /// Every part was read.
    pub fn is_complete(&self) -> bool {
        self.found.len() == self.parts.len()
    }

    /// The names the model gave so far, those of most parts first.
    pub fn names(&self, most: usize) -> Vec<String> {
        let mut names: Vec<(&str, usize)> = Vec::new();
        let mut at: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for claim in self.found.values().flat_map(|findings| &findings.claims).filter(|claim| claim.kind != Kind::Event) {
            let index = *at.entry(&claim.name).or_insert_with(|| {
                names.push((&claim.name, 0));
                names.len() - 1
            });
            names[index].1 += 1;
        }
        names.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        names.into_iter().take(most).map(|(name, _)| name.to_owned()).collect()
    }

    /// The graph of the book. `parts` is its text, for finding who is named where.
    pub fn ontology(&self, parts: &[Part]) -> Ontology {
        let apart = || self.apart.iter().map(|(_, findings)| findings);
        let sources: Vec<&Findings> = self.found.values().chain(apart()).chain(&self.given).collect();
        let across: Vec<&Across> = self.across.iter().chain([&self.joined]).collect();
        let mut book = join::join(&sources, &across, usize::from(self.across.is_some()), &self.hidden);
        // What the reader joined is no conclusion of a model, and has no relations.
        let numbered: Vec<(u32, &Findings)> = self.found.iter().map(|(number, findings)| (*number, findings)).collect();
        join::find_mentions(&mut book, parts, &numbered);
        book
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Passage;
    use crate::{Claim, Spot};

    fn part(text: &str) -> Part {
        Part { passages: vec![Passage { spot: Spot(0, 0), text: text.into(), ..Passage::default() }], ..Part::default() }
    }

    #[test]
    fn what_was_found_goes_with_its_text() {
        let mut record = Record::new("id", "书", "", &[part("甲"), part("乙")]);
        let claim = |name: &str, part| Claim { name: name.into(), evidence: vec![Evidence { part, ..Evidence::default() }], ..Claim::default() };
        record.found.insert(0, Findings { claims: vec![claim("甲", 0)], links: vec![] });
        record.found.insert(1, Findings { claims: vec![claim("乙", 1)], links: vec![] });
        assert!(record.is_complete());
        record.suit(&[part("新"), part("丙"), part("甲")]);
        assert_eq!(record.found.keys().copied().collect::<Vec<_>>(), [2]);
        assert_eq!(record.found[&2].claims[0].evidence[0].part, 2);
        assert!(!record.is_complete());
        let text = serde_json::to_string(&record).unwrap();
        assert_eq!(Record::read(&text), Some(record));
        assert_eq!(Record::read("{}"), None);
        assert_eq!(Record::read(r#"{"format": 99, "book": "", "title": "", "parts": []}"#), None);
    }

    #[test]
    fn what_was_paid_for_outlives_another_cut() {
        let passage = |block: u32, text: &str| Passage { spot: Spot(0, block), text: text.into(), ..Passage::default() };
        let whole = Part { passages: vec![passage(0, "项羽乃悉引兵渡河。"), passage(1, "沛公旦日从百余骑来见项王。")], ..Part::default() };
        let mut record = Record::new("id", "书", "", std::slice::from_ref(&whole));
        let claim = |name: &str, block: u32, to: u32| Claim {
            name: name.into(), evidence: vec![Evidence { part: 0, spot: Spot(0, block), from: 0, to, quote: name.into() }], ..Claim::default()
        };
        record.found.insert(0, Findings { claims: vec![claim("项羽", 0, 6), claim("沛公", 1, 6)], links: vec![] });

        // The same text in two parts: nobody is lost, and each is found in its place.
        let halves = [Part { passages: vec![passage(0, "项羽乃悉引兵渡河。")], ..Part::default() }, Part { passages: vec![passage(1, "沛公旦日从百余骑来见项王。")], ..Part::default() }];
        record.suit(&halves);
        assert!(record.found.is_empty() && !record.is_empty());
        let graph = record.ontology(&halves);
        assert_eq!(graph.entities.len(), 2);
        let duke = graph.entities.iter().find(|entity| entity.name == "沛公").unwrap();
        assert_eq!((duke.evidence[0].part, duke.evidence[0].spot), (1, Spot(0, 1)));

        // A text that cannot be read takes nothing away, and the first cut brings all back.
        let before = record.clone();
        record.suit(&[]);
        assert_eq!(record, before);
        let mut again = record.clone();
        again.suit(std::slice::from_ref(&whole));
        assert!(again.is_complete() && again.apart.is_empty());
        assert_eq!(again.found[&0].claims[1].evidence[0].part, 0);

        // The text has moved too: words that stand there once are found, and of others no place is made up.
        let moved = [part("序"), Part { passages: vec![passage(7, "项羽至。沛公旦日来。")], ..Part::default() }, Part { passages: vec![passage(9, "项羽去。")], ..Part::default() }];
        let mut elsewhere = record.clone();
        elsewhere.suit(&moved);
        let places: Vec<_> = elsewhere.apart[0].1.claims.iter().map(|claim| claim.evidence.iter().map(|place| (place.part, place.spot, place.from)).collect::<Vec<_>>()).collect();
        assert_eq!(places, [vec![], vec![(1, Spot(0, 7), 12)]]);

        // What was read anew takes its place, once all it told of is read.
        record.take(0, Findings { claims: vec![claim("项羽", 0, 6)], links: vec![] });
        assert_eq!(record.apart.len(), 1);
        record.take(1, Findings::default());
        assert!(record.apart.is_empty());
    }
}
