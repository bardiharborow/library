use std::{sync::Arc, time::Duration};

use anyhow::Context;
use tokio::sync::Notify;

use crate::{
    Config,
    db::Pool,
    files::Files,
    oidc::Oidc,
    sources::{Library, MetadataSource, OpenLibrary, Wikidata},
};

/// Shared by all handlers and cloned per request, so keep fields cheap to clone.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: Pool,
    /// Doesn't follow redirects.
    pub http: reqwest::Client,
    pub oidc: Arc<Oidc>,
    /// In order of preference
    pub sources: Arc<[Box<dyn MetadataSource>]>,
    /// Missing unless a bucket is set.
    pub files: Option<Files>,
    /// Wakes the job worker as soon as there is something to do.
    pub new_job: Arc<Notify>,
}

impl AppState {
    pub fn new(config: Config, db: Pool) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(20))
            .user_agent(user_agent(config.metadata_contact.as_deref()))
            .build()
            .context("failed to set up the HTTP client")?;
        Ok(Self {
            oidc: Arc::new(Oidc::new(&config, http.clone())?),
            sources: Arc::new([
                Box::new(Library::new()?),
                Box::new(OpenLibrary::new(config.metadata_contact.is_some())?),
                Box::new(Wikidata::new(config.metadata_contact.is_some())?),
            ]),
            files: config.bucket.as_ref().map(Files::from_config).transpose()?,
            new_job: Arc::default(),
            config: Arc::new(config),
            http,
            db,
        })
    }
}

fn user_agent(contact: Option<&str>) -> String {
    let name = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));
    contact.map_or_else(|| name.to_owned(), |contact| format!("{name} ({contact})"))
}

#[cfg(test)]
mod tests {
    use super::user_agent;

    #[test]
    fn contact_is_only_sent_if_set() {
        assert!(!user_agent(None).contains('('));
        assert!(user_agent(Some("a@example.com")).ends_with(" (a@example.com)"));
    }
}
