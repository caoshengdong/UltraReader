use serde::{Deserialize, Serialize};

/// The few kinds everything belongs to. Finer ones (`诸侯`, `兵器`) come out of the text and are
/// words of their own: `Entity::sort`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Person,
    /// People as one: a family, a state, a company, an army.
    Group,
    Place,
    Event,
    /// What can be held or seen, animals included.
    Thing,
    /// A book, a song, a law.
    Work,
    #[default]
    Idea,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Person, Kind::Group, Kind::Place, Kind::Event, Kind::Thing, Kind::Work, Kind::Idea];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Person => "person",
            Kind::Group => "group",
            Kind::Place => "place",
            Kind::Event => "event",
            Kind::Thing => "thing",
            Kind::Work => "work",
            Kind::Idea => "idea",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    fn acts(self) -> bool {
        matches!(self, Kind::Person | Kind::Group)
    }
}

/// What a relation is, roughly. The word for it (`父子`, `mentor of`) is `Relation::label`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tie {
    Family,
    /// Friends, lovers, teachers, guests.
    Social,
    /// Who serves, leads, appoints or belongs to whom.
    Power,
    Conflict,
    /// Someone or something has a part in an event.
    TakesPart,
    /// It is, or happens, at a place.
    At,
    PartOf,
    /// The first brings the second about.
    Causes,
    /// The first comes before the second.
    Before,
    /// Made, wrote or owns.
    Has,
    #[default]
    Other,
}

impl Tie {
    pub const ALL: [Tie; 11] = [
        Tie::Family, Tie::Social, Tie::Power, Tie::Conflict, Tie::TakesPart, Tie::At, Tie::PartOf, Tie::Causes, Tie::Before, Tie::Has, Tie::Other,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tie::Family => "family",
            Tie::Social => "social",
            Tie::Power => "power",
            Tie::Conflict => "conflict",
            Tie::TakesPart => "takes_part",
            Tie::At => "at",
            Tie::PartOf => "part_of",
            Tie::Causes => "causes",
            Tie::Before => "before",
            Tie::Has => "has",
            Tie::Other => "other",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tie| tie.name() == name)
    }

    /// It is the same said from either end.
    pub fn is_mutual(self) -> bool {
        matches!(self, Tie::Conflict | Tie::Social)
    }

    /// Whether two kinds can be tied so: a sword has no brother, and nothing happens at a person.
    pub fn joins(self, from: Kind, to: Kind) -> bool {
        match self {
            Tie::Family => from.acts() && to.acts(),
            Tie::TakesPart => to == Kind::Event && from != Kind::Event,
            Tie::At => to == Kind::Place,
            Tie::Causes | Tie::Before => from == Kind::Event && to == Kind::Event,
            Tie::Social | Tie::Power | Tie::Conflict | Tie::PartOf | Tie::Has | Tie::Other => true,
        }
    }
}

/// Where a passage of the text stands: a section and a block of a book, or a page of a PDF and a
/// passage on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Spot(pub u32, pub u32);

/// The words of the text that say something, and where they are.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    /// The part of the book, from 0.
    pub part: u32,
    pub spot: Spot,
    /// Bytes in the text of the passage.
    pub from: u32,
    pub to: u32,
    /// As it stands in the text. Empty in what came from others: the words of a book are not given away.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quote: String,
}

/// Something a part of the text tells of.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Claim {
    pub kind: Kind,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sort: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// When it happened, for an event, in the words of the text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub time: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
}

/// How two of them belong together: the places of both among the claims beside it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub from: usize,
    pub to: usize,
    pub tie: Tie,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
}

/// What one source says: a part of a book as a model read it, or what a reader gave.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Findings {
    pub claims: Vec<Claim>,
    #[serde(default)]
    pub links: Vec<Link>,
}

/// How often a part of the book names something, and where first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mention {
    pub part: u32,
    pub count: u32,
    pub spot: Spot,
    pub from: u32,
    pub to: u32,
}

/// Something the book tells of, under all its names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    /// Made of its kind and name: the same in every book that names it so.
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub sort: String,
    pub aliases: Vec<String>,
    pub about: String,
    pub time: String,
    pub evidence: Vec<Evidence>,
    pub mentions: Vec<Mention>,
    /// How much of the book it is in: its mentions and relations.
    pub weight: u32,
    /// How many sources tell of it.
    pub support: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    /// The `id`s of two entities.
    pub from: String,
    pub to: String,
    pub tie: Tie,
    pub label: String,
    pub about: String,
    pub evidence: Vec<Evidence>,
    pub support: u32,
    /// No single place says so: it was concluded from several.
    #[serde(default)]
    pub concluded: bool,
}

/// The graph of a book: the weightiest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ontology {
    pub entities: Vec<Entity>,
    pub relations: Vec<Relation>,
}

impl Ontology {
    pub fn entity(&self, id: &str) -> Option<&Entity> {
        self.entities.iter().find(|entity| entity.id == id)
    }
}

/// FNV-1a: the same on every computer and in every version.
pub(crate) fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}
