//! Holds an answer against the text. What the text does not say is thrown away.

use std::collections::HashMap;

use crate::ask::{Answer, Entry, Joined, parse, shown};
use crate::record::{Across, AcrossLink, Named};
use crate::text::{Letters, Part, find_quote, folded};
use crate::{Claim, Evidence, Findings, Kind, Link, Ontology, Tie};

/// How an answer held up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub kept: u32,
    /// Not in the text.
    pub dropped: u32,
}

/// The answer was not in the form that was asked for: it may be better at the next try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

const LONGEST_NAME: usize = 60;
const LONGEST_ABOUT: usize = 600;

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

struct Checker<'a> {
    index: u32,
    part: &'a Part,
    letters: Vec<Letters>,
    findings: Findings,
    /// Where each name stands among the claims: several may have one, as a state and its land do.
    names: HashMap<String, Vec<usize>>,
    report: Report,
}

impl Checker<'_> {
    /// Where a quotation stands: in the passage it is said to be from, or in another.
    fn evidence(&self, passage: usize, quote: &str) -> Option<Evidence> {
        let named = passage.checked_sub(1).filter(|index| *index < self.part.passages.len());
        let others = (0..self.part.passages.len()).filter(|index| Some(*index) != named);
        named.into_iter().chain(others).find_map(|index| {
            let passage = &self.part.passages[index];
            let (from, to) = find_quote(&passage.text, quote)?;
            let quote = passage.text[from as usize..to as usize].to_owned();
            let (from, to) = passage.whole((from, to));
            Some(Evidence { part: self.index, spot: passage.spot, from, to, quote })
        })
    }

    fn is_in_text(&self, name: &str) -> bool {
        let name: Vec<char> = folded(name).chars().collect();
        !name.is_empty() && self.letters.iter().any(|letters| letters.all.windows(name.len()).any(|part| part == name))
    }

    fn remember(&mut self, name: &str, at: usize) {
        let known = self.names.entry(folded(name)).or_default();
        if !known.contains(&at) {
            known.push(at);
        }
    }

    /// The claim that is told of again: a model may list one several times.
    fn again(&self, kind: Kind, name: &str) -> Option<usize> {
        let name = folded(name);
        self.findings.claims.iter().position(|claim| claim.kind == kind && folded(&claim.name) == name)
    }

    /// The two a relation is between. Where a name leads to several, the one that can have such a
    /// relation is meant; if more than one can, nobody knows which.
    fn pair(&self, from: &str, to: &str, tie: Tie) -> Option<(usize, usize)> {
        let (from, to) = (self.names.get(&folded(from))?, self.names.get(&folded(to))?);
        let claims = &self.findings.claims;
        let mut fitting = from.iter().flat_map(|from| to.iter().map(move |to| (*from, *to)))
            .filter(|(from, to)| from != to && tie.joins(claims[*from].kind, claims[*to].kind));
        let found = fitting.next()?;
        fitting.next().is_none().then_some(found)
    }

    /// Who is meant by a name in an event.
    fn other(&self, name: &str, fits: impl Fn(Kind) -> bool) -> Option<usize> {
        let mut fitting = self.names.get(&folded(name))?.iter().filter(|at| fits(self.findings.claims[**at].kind));
        let found = fitting.next()?;
        fitting.next().is_none().then_some(*found)
    }

    fn entity(&mut self, entry: Entry) {
        let kind = Kind::from_name(&entry.kind).filter(|kind| *kind != Kind::Event);
        let aliases: Vec<String> = entry.aliases.into_iter()
            .filter(|alias| folded(alias) != folded(&entry.name) && alias.chars().count() <= LONGEST_NAME && self.is_in_text(alias)).collect();
        // A name the model knew from elsewhere stands if the text has another one for the same.
        let (Some(kind), true) = (kind, !aliases.is_empty() || self.is_in_text(&entry.name)) else {
            self.report.dropped += 1;
            return;
        };
        if folded(&entry.name).is_empty() || entry.name.chars().count() > LONGEST_NAME {
            self.report.dropped += 1;
            return;
        }
        let evidence: Vec<Evidence> = self.evidence(entry.passage, &entry.quote).into_iter().collect();
        self.report.kept += 1;
        if let Some(at) = self.again(kind, &entry.name) {
            let claim = &mut self.findings.claims[at];
            for alias in aliases {
                if !claim.aliases.contains(&alias) {
                    claim.aliases.push(alias);
                }
            }
            for found in evidence {
                if !claim.evidence.contains(&found) {
                    claim.evidence.push(found);
                }
            }
            if claim.about.is_empty() {
                claim.about = cut(&entry.about, LONGEST_ABOUT);
            }
            if claim.sort.is_empty() {
                claim.sort = cut(&entry.sort, LONGEST_NAME);
            }
            return;
        }
        self.findings.claims.push(Claim {
            kind, name: entry.name, sort: cut(&entry.sort, LONGEST_NAME), aliases, about: cut(&entry.about, LONGEST_ABOUT), time: String::new(), evidence,
        });
    }

    fn event(&mut self, entry: Entry) -> Option<(usize, Entry)> {
        let evidence = self.evidence(entry.passage, &entry.quote);
        // The name of an event is the model's own: only the quotation proves it.
        let (Some(evidence), false) = (evidence, folded(&entry.name).is_empty()) else {
            self.report.dropped += 1;
            return None;
        };
        self.report.kept += 1;
        if let Some(at) = self.again(Kind::Event, &entry.name) {
            let claim = &mut self.findings.claims[at];
            if !claim.evidence.contains(&evidence) {
                claim.evidence.push(evidence);
            }
            return Some((at, entry));
        }
        self.findings.claims.push(Claim {
            kind: Kind::Event, name: cut(&entry.name, LONGEST_NAME), sort: cut(&entry.sort, LONGEST_NAME), aliases: Vec::new(),
            about: cut(&entry.about, LONGEST_ABOUT), time: cut(&entry.time, LONGEST_NAME), evidence: vec![evidence],
        });
        Some((self.findings.claims.len() - 1, entry))
    }

    fn link(&mut self, from: usize, to: usize, tie: Tie, label: &str, about: &str, evidence: Vec<Evidence>) -> bool {
        let claims = &self.findings.claims;
        if from == to || !tie.joins(claims[from].kind, claims[to].kind) {
            return false;
        }
        self.findings.links.push(Link { from, to, tie, label: cut(label, LONGEST_NAME), about: cut(about, LONGEST_ABOUT), evidence });
        true
    }
}

/// What an answer about a part says that the text says too.
pub fn read(index: u32, part: &Part, answer: &str) -> Result<(Findings, Report), Unreadable> {
    let answer: Answer = parse(answer).ok_or(Unreadable)?;
    let mut checker = Checker {
        index, part, letters: part.passages.iter().map(|passage| Letters::of(&passage.text)).collect(), findings: Findings::default(), names: HashMap::new(), report: Report::default(),
    };
    for entry in answer.entities {
        checker.entity(entry);
    }
    // Names first: another one's alias must not take them.
    for at in 0..checker.findings.claims.len() {
        let name = checker.findings.claims[at].name.clone();
        checker.remember(&name, at);
    }
    for at in 0..checker.findings.claims.len() {
        for alias in checker.findings.claims[at].aliases.clone() {
            if !checker.findings.claims.iter().any(|claim| folded(&claim.name) == folded(&alias)) {
                checker.remember(&alias, at);
            }
        }
    }
    let events: Vec<(usize, Entry)> = answer.events.into_iter().filter_map(|entry| checker.event(entry)).collect();
    for (at, entry) in &events {
        checker.remember(&entry.name, *at);
    }
    for (at, entry) in events {
        let evidence = checker.findings.claims[at].evidence.clone();
        for name in entry.people.iter().chain(&entry.things) {
            if let Some(who) = checker.other(name, |kind| Tie::TakesPart.joins(kind, Kind::Event)) {
                checker.link(who, at, Tie::TakesPart, "", "", evidence.clone());
            }
        }
        if let Some(place) = checker.other(&entry.place, |kind| Tie::At.joins(Kind::Event, kind)) {
            checker.link(at, place, Tie::At, "", "", evidence);
        }
    }
    for tied in answer.relations {
        let tie = Tie::from_name(&tied.tie).unwrap_or_default();
        let kept = match (checker.pair(&tied.from, &tied.to, tie), checker.evidence(tied.passage, &tied.quote)) {
            (Some((from, to)), Some(evidence)) => checker.link(from, to, tie, &tied.label, &tied.about, vec![evidence]),
            _ => false,
        };
        if kept { checker.report.kept += 1 } else { checker.report.dropped += 1 }
    }
    put_in_order(&mut checker.findings);
    Ok((checker.findings, checker.report))
}

/// Turns round what is said the wrong way about: that one event comes before another, where both
/// the text and the list of events have the other one first. A cause that comes after what it
/// brings about is none, so only the order is left of it, and nothing of what was said for it.
/// The list follows what happened, not how it is told: an event that is told later but listed
/// first is left as it is.
pub(crate) fn put_in_order(findings: &mut Findings) {
    let Findings { claims, links } = findings;
    let first = |at: usize| claims.get(at)?.evidence.first().map(|evidence| (evidence.part, evidence.spot, evidence.from));
    for link in links.iter_mut().filter(|link| matches!(link.tie, Tie::Causes | Tie::Before) && link.to < link.from) {
        if let (Some(from), Some(to)) = (first(link.from), first(link.to)) && to < from {
            *link = Link { from: link.to, to: link.from, tie: Tie::Before, evidence: std::mem::take(&mut link.evidence), ..Link::default() };
        }
    }
}

/// What an answer to `ask::join` says about the ontology that was asked about.
pub fn join(book: &Ontology, answer: &str) -> Result<Across, Unreadable> {
    let answer: Joined = parse(answer).ok_or(Unreadable)?;
    let shown = shown(book);
    let entity = |number: usize| shown.get(number.checked_sub(1)?).map(|index| &book.entities[*index]);
    let named = |number: usize| entity(number).map(|entity| Named { kind: entity.kind, name: entity.name.clone() });
    let same = answer.same.into_iter().filter_map(|numbers| {
        let named: Vec<Named> = numbers.into_iter().filter_map(named).collect();
        // One cannot be a person and a place.
        (named.len() > 1 && named.iter().all(|one| one.kind == named[0].kind)).then_some(named)
    }).collect();
    let links = answer.relations.into_iter().filter_map(|tied| {
        let number = |text: &str| text.trim_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().ok();
        let (from, to) = (named(number(&tied.from)?)?, named(number(&tied.to)?)?);
        let tie = Tie::from_name(&tied.tie)?;
        (from != to && tie.joins(from.kind, to.kind))
            .then(|| AcrossLink { from, to, tie, label: cut(&tied.label, LONGEST_NAME), about: cut(&tied.about, LONGEST_ABOUT) })
    }).collect();
    Ok(Across { same, links })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Spot;
    use crate::text::Passage;

    fn part() -> Part {
        let texts = ["项籍者，下相人也，字羽。初起时，年二十四。其季父项梁。", "项王军壁垓下，兵少食尽，汉军及诸侯兵围之数重。", "于是项王乃欲东渡乌江。"];
        Part {
            title: "项羽本纪".into(), piece: (1, 1),
            passages: texts.iter().enumerate().map(|(index, text)| Passage { spot: Spot(4, index as u32 * 2), text: (*text).into(), ..Passage::default() }).collect(),
        }
    }

    const ANSWER: &str = r#"{
        "entities": [
            {"kind": "person", "name": "项羽", "sort": "霸王", "aliases": ["项籍", "项王", "羽", "重瞳子"], "about": "楚军的统帅。", "passage": 1, "quote": "项籍者,下相人也"},
            {"kind": "person", "name": "项梁", "sort": "", "aliases": [], "about": "项羽的叔父。", "passage": 1, "quote": "其季父项梁"},
            {"kind": "place", "name": "垓下", "sort": "", "aliases": [], "about": "", "passage": 1, "quote": "项王军壁垓下"},
            {"kind": "person", "name": "虞姬", "sort": "", "aliases": [], "about": "", "passage": 2, "quote": "有美人名虞"}
        ],
        "events": [
            {"name": "垓下之围", "sort": "战役", "about": "项羽被围。", "time": "", "place": "垓下", "people": ["项王", "虞姬"], "things": [], "passage": 2, "quote": "兵少食尽，汉军及诸侯兵围之数重"},
            {"name": "霸王别姬", "sort": "", "about": "", "time": "", "place": "垓下", "people": ["项羽"], "things": [], "passage": 2, "quote": "虞兮虞兮奈若何"}
        ],
        "relations": [
            {"from": "项梁", "to": "项羽", "tie": "family", "label": "叔父", "about": "", "passage": 1, "quote": "其季父项梁"},
            {"from": "项羽", "to": "垓下", "tie": "family", "label": "", "about": "", "passage": 2, "quote": "项王军壁垓下"},
            {"from": "项羽", "to": "虞姬", "tie": "social", "label": "", "about": "", "passage": 2, "quote": "项王军壁垓下"}
        ]
    }"#;

    #[test]
    fn only_what_the_text_says_is_kept() {
        let (found, report) = read(7, &part(), ANSWER).unwrap();
        let names: Vec<&str> = found.claims.iter().map(|claim| claim.name.as_str()).collect();
        assert_eq!(names, ["项羽", "项梁", "垓下", "垓下之围"]);
        // `重瞳子` is not in this part.
        assert_eq!(found.claims[0].aliases, ["项籍", "项王", "羽"]);
        // It was said to be in passage 1 and is in passage 2.
        assert_eq!((found.claims[2].evidence[0].part, found.claims[2].evidence[0].spot), (7, Spot(4, 2)));
        assert_eq!(found.claims[0].evidence[0].quote, "项籍者，下相人也");
        let links: Vec<(usize, usize, Tie)> = found.links.iter().map(|link| (link.from, link.to, link.tie)).collect();
        assert_eq!(links, [(0, 3, Tie::TakesPart), (3, 2, Tie::At), (1, 0, Tie::Family)]);
        assert_eq!(report, Report { kept: 5, dropped: 4 });
    }

    #[test]
    fn events_come_in_their_order() {
        let read = |events: [(&str, u32, &str); 2], from: usize, to: usize, tie: &str| {
            let list: Vec<String> = events.iter().map(|(name, passage, quote)| format!(r#"{{"name": "{name}", "passage": {passage}, "quote": "{quote}"}}"#)).collect();
            let answer = format!(r#"{{"events": [{}], "relations": [{{"from": "{}", "to": "{}", "tie": "{tie}", "label": "之后", "about": "围后东渡", "passage": 3, "quote": "东渡乌江"}}]}}"#,
                list.join(","), events[from].0, events[to].0);
            let link = super::read(0, &part(), &answer).unwrap().0.links.remove(0);
            assert_eq!(link.evidence[0].quote, "东渡乌江");
            (link.from, link.to, link.tie, link.label)
        };
        let (siege, river) = (("垓下之围", 2, "兵少食尽"), ("欲渡乌江", 3, "东渡乌江"));
        assert_eq!(read([siege, river], 0, 1, "causes"), (0, 1, Tie::Causes, "之后".into()));
        // The text and the list have it the other way.
        assert_eq!(read([siege, river], 1, 0, "before"), (0, 1, Tie::Before, String::new()));
        assert_eq!(read([siege, river], 1, 0, "causes"), (0, 1, Tie::Before, String::new()));
        // It is told later, but the list knows that it was first.
        assert_eq!(read([river, siege], 0, 1, "causes"), (0, 1, Tie::Causes, "之后".into()));
        // Listed late, and told first.
        assert_eq!(read([river, siege], 1, 0, "before"), (1, 0, Tie::Before, "之后".into()));
    }

    #[test]
    fn an_answer_in_another_form_is_told() {
        assert_eq!(read(0, &part(), "对不起"), Err(Unreadable));
        assert_eq!(read(0, &part(), "{}").unwrap().0, Findings::default());
    }

    #[test]
    fn a_name_two_have_leads_to_none() {
        let answer = r#"{"entities": [
            {"kind": "person", "name": "项籍", "aliases": ["项王"], "passage": 1, "quote": "项籍者"},
            {"kind": "person", "name": "项梁", "aliases": ["项王"], "passage": 1, "quote": "项梁"},
            {"kind": "place", "name": "乌江", "aliases": [], "passage": 3, "quote": "东渡乌江"}],
            "relations": [{"from": "项王", "to": "乌江", "tie": "at", "passage": 3, "quote": "东渡乌江"}]}"#;
        assert!(read(0, &part(), answer).unwrap().0.links.is_empty());
    }

    #[test]
    fn one_that_is_listed_twice_is_one_and_keeps_its_relations() {
        let answer = r#"{"entities": [
            {"kind": "person", "name": "项籍", "aliases": [], "passage": 1, "quote": "项籍者"},
            {"kind": "person", "name": "项籍", "aliases": ["项王"], "about": "楚人", "passage": 1, "quote": "字羽"},
            {"kind": "group", "name": "乌江", "aliases": [], "passage": 3, "quote": "东渡乌江"},
            {"kind": "place", "name": "乌江", "aliases": [], "passage": 3, "quote": "东渡乌江"}],
            "events": [{"name": "欲渡乌江", "people": ["项王"], "place": "乌江", "passage": 3, "quote": "东渡乌江"}],
            "relations": [{"from": "项籍", "to": "乌江", "tie": "at", "passage": 3, "quote": "东渡乌江"}]}"#;
        let (found, _) = read(0, &part(), answer).unwrap();
        assert_eq!(found.claims.len(), 4);
        assert_eq!((found.claims[0].aliases.as_slice(), found.claims[0].about.as_str()), (["项王".to_owned()].as_slice(), "楚人"));
        // Only a place can be where something is.
        let ties: Vec<_> = found.links.iter().map(|link| (link.from, link.to, link.tie)).collect();
        assert_eq!(ties, [(0, 3, Tie::TakesPart), (3, 2, Tie::At), (0, 2, Tie::At)]);
    }
}
