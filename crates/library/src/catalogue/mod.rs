//! Descriptions of works and editions, and how they are found, edited and exchanged.

pub mod changeset;
pub mod collections;
pub mod edit;
pub mod export;
pub mod import;
pub mod language;
pub mod mapping;
pub mod marc;
pub mod opf;
pub mod record;
pub mod search;
pub mod view;
pub mod xml;

pub use record::{
    Candidate, Classification, Contributor, Field, Identifier, Provision, Record, Relation, Series,
    Subject,
};
