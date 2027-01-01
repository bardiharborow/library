#![doc = include_str!("../README.md")]

pub mod models;
pub mod schema;
pub mod store;
pub mod terms;

use diesel_migrations::{EmbeddedMigrations, embed_migrations};

/// Creates the BIBFRAME tables. Run it with [`diesel_migrations::MigrationHarness`].
pub const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");
