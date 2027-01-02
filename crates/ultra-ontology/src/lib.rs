//! What a book tells of, as a graph: its people, places, events and things, how they belong
//! together, and where the text says so.
//!
//! A book is read in parts (`text::parts`). A language model is asked about each part (`ask`) and
//! names what it finds there with a quotation for every fact. The quotations are looked up in the
//! text, and what cannot be found there is thrown away (`check`). The parts are then joined
//! (`join`): the same person under several names becomes one, and every place that names them is
//! found by looking, not by asking. The result is kept in a graph database (`store`) and may be
//! given to others without a word of the book (`share`).
//!
//! The idea of an ontology that grows out of a text, with each fact tied to its place, was learnt
//! from https://github.com/baojie/shiji-kb. Nothing of its data, prompts or code is used here.

pub mod ask;
pub mod check;
pub mod join;
pub mod layout;
mod model;
pub mod record;
pub mod share;
#[cfg(feature = "store")]
pub mod store;
pub mod text;

pub use model::*;
