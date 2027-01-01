//! Bibliographic records, and how they are stored and exchanged.

pub mod agents;
pub mod language;
pub mod marc;
pub mod opf;
pub mod record;
pub mod store;
pub mod xml;

pub use record::{
    Candidate, Classification, Contributor, Field, Identifier, Provision, Record, Relation, Series,
    Subject,
};
