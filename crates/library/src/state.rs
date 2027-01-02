use std::{sync::Arc, time::Duration};

use anyhow::{Context, ensure};

use crate::{
    Config,
    db::Pool,
    oidc::Oidc,
    s3::S3,
    sources::{Endpoints, PublicOnly},
};

/// Shared by all handlers and cloned per request, so keep fields cheap to clone.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: Pool,
    /// Doesn't follow redirects.
    pub http: reqwest::Client,
    /// For catalogues and sites on the internet. Doesn't follow redirects, and can't reach the
    /// operator's own network.
    pub outside: reqwest::Client,
    pub oidc: Arc<Oidc>,
    /// Missing unless a bucket is set.
    pub s3: Option<S3>,
}

impl AppState {
    pub fn new(config: Config, db: Pool) -> anyhow::Result<Self> {
        let client = || {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .user_agent(user_agent(config.metadata_contact.as_deref()))
        };
        let http = client()
            .timeout(Duration::from_secs(20))
            .build()
            .context("failed to set up the HTTP client")?;
        // Files can take long, so only silence ends a transfer. Callers limit the rest.
        let outside = client()
            .read_timeout(Duration::from_secs(20))
            .dns_resolver(Arc::new(PublicOnly))
            .https_only(config.endpoints == Endpoints::default())
            .build()
            .context("failed to set up the HTTP client")?;
        let s3 = match &config.storage {
            Some(storage) => Some(S3::new(storage, http.clone())?),
            None => None,
        };
        if let Some(s3) = &s3 {
            // Files would share the library's origin, and readers could send it their credentials.
            let host = s3
                .origin()
                .parse::<url::Url>()?
                .host_str()
                .map(str::to_owned);
            ensure!(
                host.as_deref() != config.public_url.host_str(),
                "the bucket and the library need different host names"
            );
        }
        Ok(Self {
            oidc: Arc::new(Oidc::new(&config, http.clone())?),
            s3,
            config: Arc::new(config),
            http,
            outside,
            db,
        })
    }

    /// The bucket, for features that don't work without it.
    pub fn bucket(&self) -> Result<&S3, crate::AppError> {
        let message = "No bucket for files is set up. Set S3_BUCKET first.";
        self.s3
            .as_ref()
            .ok_or_else(|| crate::AppError::Dependency(message.to_owned()))
    }

    /// The origin of addresses that the library gives to things, without a slash at the end.
    pub fn origin(&self) -> String {
        self.config.public_url.origin().ascii_serialization()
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
