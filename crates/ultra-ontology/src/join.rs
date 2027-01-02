//! Makes one graph of what several sources say: the same person under several names becomes one.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::record::{Across, Named};
use crate::text::{Names, Part, folded, is_telling};
use crate::{Claim, Entity, Evidence, Findings, Kind, Mention, Ontology, Relation, Spot, Tie, hash};

type Key = (Kind, String);

fn key(kind: Kind, name: &str) -> Key {
    (kind, folded(name))
}

/// The same in every book that names one so.
pub fn id_of(kind: Kind, name: &str) -> String {
    format!("{:016x}", hash(&format!("{}:{}", kind.name(), folded(name))))
}

/// How many times as many must say one thing as say another for it to hold.
const CLEARLY: usize = 3;

/// Kinds that are easily taken for each other: a band of ten is a group to one and a person to
/// another, a state a group or a place, a law a work or an idea.
fn is_close(one: Kind, other: Kind) -> bool {
    let matter = |kind| matches!(kind, Kind::Thing | Kind::Work | Kind::Idea);
    one == other || matches!((one, other), (Kind::Group, Kind::Person | Kind::Place) | (Kind::Person | Kind::Place, Kind::Group)) || matter(one) && matter(other)
}

/// Groups that grow together.
struct Groups(Vec<usize>);

impl Groups {
    fn root(&mut self, mut of: usize) -> usize {
        while self.0[of] != of {
            self.0[of] = self.0[self.0[of]];
            of = self.0[of];
        }
        of
    }

    fn unite(&mut self, one: usize, other: usize) {
        let (one, other) = (self.root(one), self.root(other));
        // The earlier one stays, so that the outcome does not depend on the order of the names.
        self.0[one.max(other)] = one.min(other);
    }
}

fn longest<'a>(texts: impl Iterator<Item = &'a String>) -> String {
    texts.fold("", |best, text| if text.chars().count() > best.chars().count() { text } else { best }).to_owned()
}

/// What most say, and of equals the first.
fn commonest<'a>(texts: impl Iterator<Item = &'a String>) -> String {
    let mut counts: Vec<(&String, usize)> = Vec::new();
    for text in texts.filter(|text| !text.is_empty()) {
        match counts.iter_mut().find(|(known, _)| *known == text) {
            Some((_, count)) => *count += 1,
            None => counts.push((text, 1)),
        }
    }
    let most = counts.iter().map(|(_, count)| *count).max().unwrap_or(0);
    counts.into_iter().find(|(_, count)| *count == most).map(|(text, _)| text.clone()).unwrap_or_default()
}

fn in_order(mut evidence: Vec<Evidence>) -> Vec<Evidence> {
    evidence.sort_by_key(|one| (one.part, one.spot, one.from, one.to));
    evidence.dedup_by_key(|one| (one.part, one.spot, one.from));
    evidence
}

/// Joins what the sources say. `across` tells who is the same beyond what the names tell, and what
/// belongs together across the sources: the first `concluded` of them are a model's, which must not
/// contradict the sources, and the others the reader's own. `hidden` are those the reader does not want.
pub fn join(sources: &[&Findings], across: &[&Across], concluded: usize, hidden: &[Named]) -> Ontology {
    // Everyone of one kind and name is one, to begin with.
    let mut keys: Vec<Key> = Vec::new();
    let mut at: HashMap<Key, usize> = HashMap::new();
    let mut claims: Vec<Vec<(usize, &Claim)>> = Vec::new();
    for (source, findings) in sources.iter().enumerate() {
        for claim in &findings.claims {
            let key = key(claim.kind, &claim.name);
            let index = *at.entry(key.clone()).or_insert_with(|| {
                keys.push(key);
                claims.push(Vec::new());
                keys.len() - 1
            });
            claims[index].push((source, claim));
        }
    }
    let mut groups = Groups((0..keys.len()).collect());

    let told_by: Vec<HashSet<usize>> = claims.iter().map(|claims| claims.iter().map(|(source, _)| *source).collect()).collect();
    // How many sources list both, and so tell them apart. One may do so by mistake.
    let apart = |one: usize, other: usize| told_by[one].intersection(&told_by[other]).count();
    let mut named_so: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, (_, name)) in keys.iter().enumerate().filter(|(_, (kind, name))| *kind != Kind::Event && is_telling(name)) {
        named_so.entry(name).or_default().push(index);
    }
    for same in named_so.values() {
        let pairs = || same.iter().enumerate().flat_map(|(at, one)| same[at + 1..].iter().map(move |other| (*one, *other)));
        if pairs().all(|(one, other)| is_close(keys[one].0, keys[other].0) && apart(one, other) * CLEARLY <= told_by[one].len().min(told_by[other].len())) {
            pairs().for_each(|(one, other)| groups.unite(one, other));
        }
    }

    // Who goes by a name that others are listed under, and how many say so.
    let mut called: HashMap<usize, HashMap<usize, HashSet<usize>>> = HashMap::new();
    for (owner, claims) in claims.iter().enumerate() {
        for (source, claim) in claims {
            for alias in claim.aliases.iter().map(|alias| key(claim.kind, alias)).filter(|(_, alias)| is_telling(alias)) {
                if let Some(named) = at.get(&alias).filter(|named| **named != owner) {
                    called.entry(*named).or_default().entry(owner).or_default().insert(*source);
                }
            }
        }
    }
    let mut names_of: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (named, by) in &called {
        for (owner, sources) in by {
            names_of.entry(*owner).or_default().push((*named, sources.len()));
        }
    }
    let mut called: Vec<(usize, Vec<(usize, usize)>)> = called.iter().map(|(named, by)| {
        // Two names that are told apart elsewhere are not names of one, but belong to it.
        let is_name = |owner: usize, count: usize| names_of[&owner].iter().all(|(other, _)| other == named || apart(*named, *other) < count);
        let mut by: Vec<(usize, usize)> = by.iter().map(|(owner, sources)| (*owner, sources.len())).filter(|(owner, count)| is_name(*owner, *count)).collect();
        by.sort_unstable();
        (*named, by)
    }).collect();
    called.sort_unstable();
    // Each that is joined can settle whom another name means, so it is asked again until nothing changes.
    let mut is_changed = true;
    while is_changed {
        is_changed = false;
        // Whom each name means, where most agree on it.
        let mut meant: Vec<(usize, usize)> = Vec::new();
        let mut unclear: HashSet<usize> = HashSet::new();
        for (named, by) in &called {
            let mut votes: BTreeMap<usize, usize> = BTreeMap::new();
            for (owner, count) in by {
                *votes.entry(groups.root(*owner)).or_default() += count;
            }
            let Some((most, count)) = votes.iter().map(|(root, count)| (*root, *count)).max_by_key(|(root, count)| (*count, std::cmp::Reverse(*root))) else { continue };
            // `武王` may be the king of Zhou in one chapter and that of Qin in another: such a name joins nobody.
            if count >= (votes.values().sum::<usize>() - count) * CLEARLY {
                meant.push((*named, most));
            } else {
                unclear.insert(*named);
            }
        }
        for (named, most) in meant {
            let (own, most) = (groups.root(named), groups.root(most));
            if own == most {
                continue;
            }
            // A title of several is no bridge between them.
            let mut count = 0;
            for (named, by) in called.iter().filter(|(named, _)| !unclear.contains(named)) {
                let named = groups.root(*named);
                for (owner, times) in by.iter().filter(|(owner, _)| !unclear.contains(owner)) {
                    let owner = groups.root(*owner);
                    count += if (named, owner) == (own, most) || (named, owner) == (most, own) { *times } else { 0 };
                }
            }
            let mut sources = |root: usize| -> HashSet<usize> {
                (0..keys.len()).filter(|index| groups.root(*index) == root).flat_map(|index| told_by[index].iter().copied()).collect()
            };
            let (one, other) = (sources(own), sources(most));
            // Few words against many chapters that know both by themselves are a slip.
            if one.intersection(&other).count() < count && count * CLEARLY >= one.len().min(other.len()) {
                groups.unite(own, most);
                is_changed = true;
            }
        }
    }
    let find = |named: &Named| at.get(&key(named.kind, &named.name)).copied();
    let same = |across: &[&Across]| -> Vec<(usize, usize)> {
        across.iter().flat_map(|across| &across.same).flat_map(|same| {
            let found: Vec<usize> = same.iter().filter_map(find).collect();
            found.windows(2).map(|pair| (pair[0], pair[1])).collect::<Vec<_>>()
        }).collect()
    };
    let (told, own) = across.split_at(concluded.min(across.len()));
    // The reader knows.
    for (one, other) in same(own) {
        groups.unite(one, other);
    }
    // A model that looks at names alone takes those for one who are only met together. Where the
    // chapters give both a name in common, one that lists them apart may be wrong; else none may.
    let called: Vec<HashSet<String>> = claims.iter().zip(&keys).map(|(claims, (_, name))| {
        claims.iter().flat_map(|(_, claim)| &claim.aliases).map(|alias| folded(alias)).chain([name.clone()]).filter(|name| is_telling(name)).collect()
    }).collect();
    let has_common = |(one, other): &(usize, usize)| {
        !called[*one].is_disjoint(&called[*other]) || keys[*one].1.contains(&keys[*other].1) || keys[*other].1.contains(&keys[*one].1)
    };
    let (common, guessed): (Vec<_>, Vec<_>) = same(told).into_iter().partition(has_common);
    for (pairs, slips) in [(common, 1), (guessed, 0)] {
        for (one, other) in pairs {
            let (one, other) = (groups.root(one), groups.root(other));
            let mut sources = |root: usize| -> HashSet<usize> {
                (0..keys.len()).filter(|index| groups.root(*index) == root).flat_map(|index| told_by[index].iter().copied()).collect()
            };
            if sources(one).intersection(&sources(other)).count() <= slips {
                groups.unite(one, other);
            }
        }
    }
    let unwanted: HashSet<usize> = hidden.iter().filter_map(find).map(|index| groups.root(index)).collect();

    let mut members: Vec<Vec<usize>> = vec![Vec::new(); keys.len()];
    for index in 0..keys.len() {
        let root = groups.root(index);
        members[root].push(index);
    }
    let mut ids: Vec<Option<String>> = vec![None; keys.len()];
    let mut entities: Vec<Entity> = Vec::new();
    for (root, members) in members.iter().enumerate() {
        if members.is_empty() || unwanted.contains(&root) {
            continue;
        }
        // The name that tells the most sources who it is, and which others are explained by.
        let best = members.iter().copied().max_by_key(|index| {
            let own = &claims[*index];
            (own.len() + own.iter().map(|(_, claim)| claim.aliases.len()).sum::<usize>(), std::cmp::Reverse(*index))
        }).expect("a group has a member");
        // Of which kind it is, most decide. A band is more easily taken for a person than a person for a band.
        let best = members.iter().copied().filter(|index| keys[*index].1 == keys[best].1)
            .max_by_key(|index| (claims[*index].len(), keys[*index].0 == Kind::Group, *index == best)).unwrap_or(best);
        let all: Vec<(usize, &Claim)> = members.iter().flat_map(|index| claims[*index].iter().copied()).collect();
        let first = claims[best][0].1;
        let mut names: Vec<&String> = Vec::new();
        let mut told = HashSet::from([keys[best].1.clone()]);
        for name in all.iter().map(|(_, claim)| &claim.name).chain(all.iter().flat_map(|(_, claim)| &claim.aliases)) {
            // One who is listed under that name is another, whom a chapter took for this one.
            let is_other = || Kind::ALL.iter().filter(|kind| is_close(**kind, keys[best].0)).filter_map(|kind| at.get(&key(*kind, name))).any(|index| !members.contains(index));
            if told.insert(folded(name)) && !is_other() {
                names.push(name);
            }
        }
        let id = id_of(first.kind, &first.name);
        for index in members {
            ids[*index] = Some(id.clone());
        }
        entities.push(Entity {
            id, kind: first.kind, name: first.name.clone(), sort: commonest(all.iter().map(|(_, claim)| &claim.sort)), aliases: names.into_iter().cloned().collect(),
            about: longest(all.iter().map(|(_, claim)| &claim.about)), time: commonest(all.iter().map(|(_, claim)| &claim.time)),
            evidence: in_order(all.iter().flat_map(|(_, claim)| claim.evidence.iter().cloned()).collect()), mentions: Vec::new(), weight: 0,
            support: all.iter().map(|(source, _)| source).collect::<HashSet<_>>().len() as u32,
        });
    }

    let mut relations: Vec<(Relation, HashSet<usize>)> = Vec::new();
    let mut known: HashMap<(String, String, Tie, String), usize> = HashMap::new();
    let mut add = |source: usize, relation: Relation| {
        let (mut from, mut to) = (relation.from.clone(), relation.to.clone());
        if relation.from == relation.to {
            return;
        }
        if relation.tie.is_mutual() && from > to {
            std::mem::swap(&mut from, &mut to);
        }
        let key = (from, to, relation.tie, folded(&relation.label));
        match known.get(&key) {
            Some(index) => {
                let (known, sources) = &mut relations[*index];
                if relation.about.chars().count() > known.about.chars().count() {
                    known.about = relation.about;
                }
                known.evidence.extend(relation.evidence);
                known.concluded &= relation.concluded;
                sources.insert(source);
            }
            None => {
                known.insert(key, relations.len());
                relations.push((relation, HashSet::from([source])));
            }
        }
    };
    for (source, findings) in sources.iter().enumerate() {
        for link in &findings.links {
            let end = |index: usize| {
                let claim = findings.claims.get(index)?;
                ids[at[&key(claim.kind, &claim.name)]].clone()
            };
            if let (Some(from), Some(to)) = (end(link.from), end(link.to)) {
                // That something only came later needs no word of its own, and the words differ in every chapter.
                let is_plain = link.tie == Tie::Before || link.tie == Tie::Causes && link.label == "leads to";
                let label = if is_plain { String::new() } else { link.label.clone() };
                add(source, Relation {
                    from, to, tie: link.tie, label, about: link.about.clone(), evidence: link.evidence.clone(), support: 0, concluded: false,
                });
            }
        }
    }
    for (index, across) in across.iter().enumerate() {
        for link in &across.links {
            let end = |named: &Named| ids[find(named)?].clone();
            if let (Some(from), Some(to)) = (end(&link.from), end(&link.to)) {
                add(sources.len() + index, Relation {
                    from, to, tie: link.tie, label: link.label.clone(), about: link.about.clone(), evidence: Vec::new(), support: 0, concluded: true,
                });
            }
        }
    }
    let relations: Vec<Relation> = relations.into_iter().map(|(relation, sources)| Relation {
        evidence: in_order(relation.evidence), support: sources.len() as u32, ..relation
    }).collect();
    let mut book = Ontology { entities, relations };
    weigh(&mut book);
    book
}

fn weigh(book: &mut Ontology) {
    let mut ties: HashMap<&str, u32> = HashMap::new();
    for relation in &book.relations {
        *ties.entry(&relation.from).or_default() += 1;
        *ties.entry(&relation.to).or_default() += 1;
    }
    for entity in &mut book.entities {
        // Names are cheap: the hundredth time says less than the first.
        let named: u32 = entity.mentions.iter().map(|mention| mention.count).sum();
        entity.weight = ties.get(entity.id.as_str()).copied().unwrap_or(0) * 2 + entity.support + (f64::from(named).sqrt() * 2.0) as u32;
    }
    let places: HashMap<String, (std::cmp::Reverse<u32>, usize)> =
        book.entities.iter().enumerate().map(|(index, entity)| (entity.id.clone(), (std::cmp::Reverse(entity.weight), index))).collect();
    book.entities.sort_by_key(|entity| places[&entity.id]);
}

/// Finds every place of the text that names someone. `sources` tells, by the number of the part,
/// who a name means there that can mean several elsewhere.
pub fn find_mentions(book: &mut Ontology, parts: &[Part], sources: &[(u32, &Findings)]) {
    // Whom each name can mean.
    let mut means: HashMap<String, HashSet<usize>> = HashMap::new();
    for (index, entity) in book.entities.iter().enumerate().filter(|(_, entity)| entity.kind != Kind::Event) {
        for name in std::iter::once(&entity.name).chain(&entity.aliases) {
            means.entry(folded(name)).or_default().insert(index);
        }
    }
    let of: HashMap<(Kind, String), usize> = book.entities.iter().enumerate()
        .flat_map(|(index, entity)| std::iter::once(&entity.name).chain(&entity.aliases).map(move |name| ((entity.kind, folded(name)), index))).collect();
    let everywhere: Vec<(String, usize)> = means.iter().filter(|(name, who)| who.len() == 1 && is_telling(name))
        .map(|(name, who)| (name.clone(), *who.iter().next().expect("there is one"))).collect();

    // Who is named in which passage: for the events, which are named in none.
    let mut passages: Vec<Place> = Vec::new();
    let mut named_in: HashMap<usize, Vec<usize>> = HashMap::new();
    for (number, part) in parts.iter().enumerate() {
        let number = number as u32;
        let mut names: HashMap<String, usize> = everywhere.iter().cloned().collect();
        for claim in sources.iter().filter(|(of, _)| *of == number).flat_map(|(_, findings)| &findings.claims).filter(|claim| claim.kind != Kind::Event) {
            // It may be listed as of another kind than this part says.
            let named = |kind| of.get(&(kind, folded(&claim.name)));
            let Some(who) = named(claim.kind).or_else(|| Kind::ALL.into_iter().filter(|kind| is_close(*kind, claim.kind)).find_map(named)) else { continue };
            for name in std::iter::once(&claim.name).chain(&claim.aliases) {
                names.insert(folded(name), *who);
            }
        }
        let names = Names::new(names);
        for passage in &part.passages {
            let mut first = None;
            names.each(&passage.text, |who, from, to| {
                let (from, to) = passage.whole((from, to));
                let at = *first.get_or_insert_with(|| {
                    passages.push((number, passage.spot, from, to));
                    passages.len() - 1
                });
                let places = named_in.entry(who).or_default();
                if places.last() != Some(&at) {
                    places.push(at);
                }
                let mentions = &mut book.entities[who].mentions;
                match mentions.last_mut().filter(|mention| mention.part == number) {
                    Some(mention) => mention.count += 1,
                    None => mentions.push(Mention { part: number, count: 1, spot: passage.spot, from, to }),
                }
            });
        }
    }
    place_events(book, &passages, &named_in);
    weigh(book);
}

/// A passage: its part and spot, and the bytes of the first name in it.
type Place = (u32, Spot, u32, u32);

/// Events that came without a place in this text, from another edition say, are put where most of
/// those with a part in them are named together.
fn place_events(book: &mut Ontology, passages: &[Place], named_in: &HashMap<usize, Vec<usize>>) {
    let at: HashMap<&str, usize> = book.entities.iter().enumerate().map(|(index, entity)| (entity.id.as_str(), index)).collect();
    let mut with: HashMap<usize, HashSet<usize>> = HashMap::new();
    for relation in book.relations.iter().filter(|relation| matches!(relation.tie, Tie::TakesPart | Tie::At)) {
        let (Some(from), Some(to)) = (at.get(relation.from.as_str()), at.get(relation.to.as_str())) else { continue };
        for (one, other) in [(*from, *to), (*to, *from)] {
            if book.entities[one].kind == Kind::Event && book.entities[one].evidence.is_empty() {
                with.entry(one).or_default().insert(other);
            }
        }
    }
    for (event, with) in with {
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for passage in with.iter().filter_map(|who| named_in.get(who)).flatten() {
            *counts.entry(*passage).or_default() += 1;
        }
        // The first of those where the most meet, and at least two.
        let best = counts.into_iter().filter(|(_, count)| *count >= 2).max_by_key(|(passage, count)| (*count, std::cmp::Reverse(*passage)));
        if let Some((passage, _)) = best {
            let (part, spot, from, to) = passages[passage];
            book.entities[event].mentions = vec![Mention { part, count: 1, spot, from, to }];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Link;
    use crate::record::AcrossLink;
    use crate::text::Passage;

    fn claim(kind: Kind, name: &str, aliases: &[&str]) -> Claim {
        Claim { kind, name: name.into(), aliases: aliases.iter().map(|name| (*name).into()).collect(), ..Claim::default() }
    }

    fn person(name: &str, aliases: &[&str]) -> Claim {
        claim(Kind::Person, name, aliases)
    }

    fn link(from: usize, to: usize, tie: Tie, label: &str) -> Link {
        Link { from, to, tie, label: label.into(), ..Link::default() }
    }

    fn names(book: &Ontology) -> Vec<(&str, Vec<&str>)> {
        let mut names: Vec<_> = book.entities.iter().map(|entity| (entity.name.as_str(), entity.aliases.iter().map(String::as_str).collect::<Vec<_>>())).collect();
        names.sort();
        names
    }

    #[test]
    fn one_under_several_names_becomes_one() {
        let first = Findings { claims: vec![person("刘邦", &["沛公", "刘季"]), person("项羽", &["项王"])], links: vec![link(0, 1, Tie::Conflict, "对手")] };
        let second = Findings { claims: vec![person("沛公", &[]), person("项羽", &["项籍"])], links: vec![link(1, 0, Tie::Conflict, "对手")] };
        let book = join(&[&first, &second], &[], 0, &[]);
        assert_eq!(names(&book), [("刘邦", vec!["沛公", "刘季"]), ("项羽", vec!["项王", "项籍"])]);
        assert_eq!(book.relations.len(), 1);
        assert_eq!(book.relations[0].support, 2);
        assert!(book.entities.iter().all(|entity| entity.support == 2));
    }

    #[test]
    fn a_name_of_two_joins_nobody() {
        let first = Findings { claims: vec![person("周武王", &["武王"])], links: vec![] };
        let second = Findings { claims: vec![person("秦武王", &["武王"])], links: vec![] };
        let third = Findings { claims: vec![person("武王", &[])], links: vec![] };
        assert_eq!(join(&[&first, &second, &third], &[], 0, &[]).entities.len(), 3);
        // A person has nothing to do with a thing: a ship may have the name of a queen.
        let ship = Findings { claims: vec![claim(Kind::Thing, "周武王", &[])], links: vec![] };
        assert_eq!(join(&[&first, &ship], &[], 0, &[]).entities.len(), 2);
    }

    #[test]
    fn one_taken_for_another_kind_elsewhere_stays_one() {
        let of = |kind, aliases: &[&str]| Findings { claims: vec![claim(kind, "十常侍", aliases), person("何进", &[])], links: vec![link(0, 1, Tie::Conflict, "对手")] };
        let (first, second) = (of(Kind::Group, &[]), of(Kind::Person, &["侍"]));
        let mut book = join(&[&first, &second], &[], 0, &[]);
        assert_eq!((book.entities.len(), book.relations.len(), book.relations[0].support), (2, 1, 2));
        let kind = |book: &Ontology| book.entities.iter().find(|entity| entity.name == "十常侍").unwrap().kind;
        assert_eq!(kind(&book), Kind::Group);
        assert_eq!(kind(&join(&[&first, &second, &second], &[], 0, &[])), Kind::Person);
        // A name only this part uses is found there, though the part takes them for a person.
        let part = |text: &str| Part { passages: vec![Passage { text: text.into(), ..Passage::default() }], ..Part::default() };
        find_mentions(&mut book, &[part("十常侍既握重权。"), part("侍怒。")], &[(0, &first), (1, &second)]);
        let band = book.entities.iter().find(|entity| entity.name == "十常侍").unwrap();
        assert_eq!(band.mentions.iter().map(|mention| mention.part).collect::<Vec<_>>(), [0, 1]);
        // Hidden under one kind it is gone under both.
        assert_eq!(join(&[&first, &second], &[], 0, &[Named { kind: Kind::Person, name: "十常侍".into() }]).entities.len(), 1);

        let both = Findings { claims: vec![claim(Kind::Group, "乌江", &[]), claim(Kind::Place, "乌江", &[])], links: vec![] };
        let place = Findings { claims: vec![claim(Kind::Place, "乌江", &[])], links: vec![] };
        assert_eq!(join(&[&both, &place], &[], 0, &[]).entities.len(), 2);
        // Were the group the same as each of them, the person would be a place.
        let all = [Kind::Person, Kind::Group, Kind::Place].map(|kind| Findings { claims: vec![claim(kind, "巨鹿", &[])], links: vec![] });
        assert_eq!(join(&all.iter().collect::<Vec<_>>(), &[], 0, &[]).entities.len(), 3);
    }

    #[test]
    fn what_most_say_holds_against_a_slip() {
        let of = |claims: Vec<Claim>| Findings { claims, links: vec![] };
        // Three of four say whose name it is, and one that there are two.
        let mut sources: Vec<Findings> = (0..4).map(|_| of(vec![person("刘备", &["玄德", "刘玄德"])])).collect();
        sources.extend([of(vec![person("玄德", &["刘备"])]), of(vec![person("刘玄德", &["玄德"])]), of(vec![person("刘备", &[]), person("玄德", &[])])]);
        let met = || of(vec![person("孙策", &[]), person("孙权", &[])]);
        // Who is listed in their own right is no other name of somebody.
        let book = join(&[&met(), &of(vec![person("孙策", &["孙权", "伯符"])]), &met()], &[], 0, &[]);
        assert_eq!(names(&book), [("孙权", vec![]), ("孙策", vec!["伯符"])]);
        let all = |sources: &[Findings]| join(&sources.iter().collect::<Vec<_>>(), &[], 0, &[]).entities.len();
        assert_eq!(all(&sources), 1);
        // One mistaken name does not make one of two who are met together, nor of two who each have chapters of their own.
        let alone = |name| of(vec![person(name, &[])]);
        assert_eq!(all(&[alone("孙策"), alone("孙策"), alone("孙策"), alone("孙策"), of(vec![person("孙权", &["孙策"])]), alone("孙权"), alone("孙权"), alone("孙权")]), 2);
        // A title of both is no bridge.
        assert_eq!(all(&[of(vec![person("曹丕", &["魏主"])]), of(vec![person("曹叡", &["魏主"])]), of(vec![person("魏主", &["曹丕"])]), of(vec![person("魏主", &["曹叡"])])]), 3);
        assert_eq!(all(&[met(), of(vec![person("孙策", &["孙权"])]), met()]), 2);
    }

    #[test]
    fn members_are_not_names_of_their_band() {
        let first = Findings { claims: vec![person("十常侍", &["张让", "赵忠"])], links: vec![] };
        let second = Findings { claims: vec![person("张让", &[]), person("赵忠", &[])], links: vec![] };
        assert_eq!(join(&[&first, &second], &[], 0, &[]).entities.len(), 3);
    }

    #[test]
    fn what_was_concluded_across_the_parts_is_joined_too() {
        let named = |name: &str| Named { kind: Kind::Person, name: name.into() };
        let first = Findings { claims: vec![person("黥布", &[]), person("韩信", &[])], links: vec![link(0, 1, Tie::Social, "同袍")] };
        let second = Findings { claims: vec![person("英布", &[]), person("萧何", &[])], links: vec![] };
        let across = Across {
            same: vec![vec![named("英布"), named("黥布")], vec![named("韩信"), named("谁")]],
            links: vec![
                AcrossLink { from: named("萧何"), to: named("韩信"), tie: Tie::Power, label: "举荐".into(), about: String::new() },
                AcrossLink { from: named("英布"), to: named("韩信"), tie: Tie::Social, label: "同袍".into(), about: String::new() },
            ],
        };
        let book = join(&[&first, &second], &[&across], 1, &[]);
        assert_eq!(book.entities.len(), 3);
        let concluded: Vec<(&str, bool)> = book.relations.iter().map(|relation| (relation.label.as_str(), relation.concluded)).collect();
        assert_eq!(concluded, [("同袍", false), ("举荐", true)]);
        // Who was hidden is gone with all relations, under each of the names.
        let book = join(&[&first, &second], &[&across], 1, &[named("英布")]);
        assert_eq!((book.entities.len(), book.relations.len()), (2, 1));
    }

    #[test]
    fn a_conclusion_gives_way_to_the_chapters_but_the_reader_does_not() {
        let both = Findings { claims: vec![person("蔡瑁", &[]), person("张允", &[])], links: vec![] };
        let same = Across { same: vec![["蔡瑁", "张允"].map(|name| Named { kind: Kind::Person, name: name.into() }).to_vec()], links: vec![] };
        assert_eq!(join(&[&both], &[&same], 1, &[]).entities.len(), 2);
        assert_eq!(join(&[&both], &[&same], 0, &[]).entities.len(), 1);
        // With a name in common one chapter may be wrong.
        let named = Findings { claims: vec![person("蔡瑁", &["德珪"]), person("张允", &["德珪"])], links: vec![] };
        assert_eq!(join(&[&named], &[&same], 1, &[]).entities.len(), 1);
        assert_eq!(join(&[&named, &both], &[&same], 1, &[]).entities.len(), 2);
    }

    #[test]
    fn every_place_that_names_someone_is_found() {
        let part = |texts: &[&str]| Part {
            passages: texts.iter().enumerate().map(|(index, text)| Passage { spot: Spot(0, index as u32), text: (*text).into(), ..Passage::default() }).collect(), ..Part::default()
        };
        let parts = [part(&["武王伐纣。", "太公佐之。武王克商。"]), part(&["武王举鼎。"]), part(&["周武王之后，羽。"])];
        let first = Findings { claims: vec![person("周武王", &["武王"]), person("太公", &["羽"])], links: vec![] };
        let second = Findings { claims: vec![person("秦武王", &["武王"])], links: vec![] };
        let mut book = join(&[&first, &second], &[], 0, &[]);
        find_mentions(&mut book, &parts, &[(0, &first), (1, &second)]);
        let of = |name: &str| book.entities.iter().find(|entity| entity.name == name).unwrap().mentions.iter()
            .map(|mention| (mention.part, mention.count, mention.spot.1)).collect::<Vec<_>>();
        assert_eq!(of("周武王"), [(0, 2, 0), (2, 1, 0)]);
        assert_eq!(of("秦武王"), [(1, 1, 0)]);
        assert_eq!(of("太公"), [(0, 1, 1)]);
        assert_eq!(book.entities[0].name, "周武王");
    }

    #[test]
    fn an_event_without_a_place_is_put_where_its_people_meet() {
        let parts = [Part { passages: vec![Passage { spot: Spot(0, 0), text: "张良在此。".into(), ..Passage::default() }, Passage { spot: Spot(0, 1), text: "张良与樊哙入帐。".into(), ..Passage::default() }], ..Part::default() }];
        let given = Findings {
            claims: vec![person("张良", &[]), person("樊哙", &[]), claim(Kind::Event, "鸿门宴", &[])],
            links: vec![link(0, 2, Tie::TakesPart, ""), link(1, 2, Tie::TakesPart, "")],
        };
        let mut book = join(&[&given], &[], 0, &[]);
        find_mentions(&mut book, &parts, &[]);
        let event = book.entities.iter().find(|entity| entity.kind == Kind::Event).unwrap();
        assert_eq!(event.mentions[0].spot, Spot(0, 1));
    }
}
