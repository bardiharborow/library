pub mod acquire;
pub mod auth;
pub mod backup;
pub mod catalogue;
pub mod config;
mod dates;
pub mod db;
pub mod devices;
pub mod error;
pub mod extract;
pub mod files;
mod filters;
pub mod graph;
pub mod guard;
pub mod inventory;
pub mod jobs;
pub mod monitor;
pub mod oidc;
pub mod processor;
pub mod rdf;
pub mod reporting;
pub mod routes;
pub mod s3;
pub mod secrets;
pub mod security;
pub mod security_txt;
pub mod sources;
pub mod sql;
pub mod state;
pub mod telemetry;
pub mod worker;

pub use config::Config;
pub use error::AppError;
pub use routes::router;
pub use state::AppState;

#[cfg(test)]
#[path = "../tests/common/samples.rs"]
mod samples;
