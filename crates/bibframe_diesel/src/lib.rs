#![cfg_attr(feature = "store", doc = include_str!("../README.md"))]
#![cfg_attr(
    not(feature = "store"),
    doc = "BIBFRAME 3 as PostgreSQL tables, using Diesel"
)]

pub mod models;
pub mod schema;
#[cfg(feature = "store")]
pub mod store;
pub mod terms;

use diesel_migrations::{EmbeddedMigrations, embed_migrations};

/// The ontology that the tables come from, as the Library of Congress published it in RDF/XML.
pub const ONTOLOGY: &str = include_str!("../ontology/bibframe-3.0.1.rdf");

/// Creates the BIBFRAME tables. Run it with [`diesel_migrations::MigrationHarness`].
pub const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");
