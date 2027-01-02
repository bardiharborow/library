//! Checks files that nobody has vouched for. Each is read by a process of its own that can't use much
//! memory or time, and knows no secrets. That process may be in another container, without a network.

mod epub;
mod pdf;
mod picture;
pub mod service;

use std::{path::Path, process::Stdio, time::Duration};

use anyhow::{Context, ensure};
use serde::{Deserialize, Serialize};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};
use tokio_util::io::ReaderStream;

pub use self::service::serve;
use crate::{catalogue::Record, config::ProcessorConfig};

const TIME_LIMIT: Duration = Duration::from_secs(120);
const EPUBCHECK_TIME_LIMIT: Duration = Duration::from_secs(300);
const MEMORY_LIMIT: u64 = 2 << 30;
/// Enough for a cover and a long list of warnings
const MAX_REPORT: u64 = 16 << 20;
/// Nobody reads more, and a broken file can have thousands.
const MAX_WARNINGS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Epub,
    Pdf,
    Text,
    Picture,
}

/// The formats that books can have, from the most to the least useful.
pub const BOOKS: [(Kind, &str, &str); 3] = [
    (Kind::Epub, "application/epub+zip", "epub"),
    (Kind::Pdf, "application/pdf", "pdf"),
    (Kind::Text, "text/plain", "txt"),
];
pub const PICTURES: [(&str, &str); 4] = [
    ("image/jpeg", "jpg"),
    ("image/png", "png"),
    ("image/webp", "webp"),
    ("image/gif", "gif"),
];

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Epub => "epub",
            Self::Pdf => "pdf",
            Self::Text => "text",
            Self::Picture => "picture",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        [Self::Epub, Self::Pdf, Self::Text, Self::Picture]
            .into_iter()
            .find(|kind| kind.key() == key)
    }

    pub fn of(media_type: &str) -> Option<Self> {
        if PICTURES.iter().any(|(known, _)| *known == media_type) {
            return Some(Self::Picture);
        }
        BOOKS
            .iter()
            .find(|(_, known, _)| *known == media_type)
            .map(|(kind, ..)| *kind)
    }
}

/// What was found in a file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    /// Why the file can't be used at all
    pub problem: String,
    /// What a librarian can accept, but the app can't on its own
    pub warnings: Vec<String>,
    /// `passed`, `failed` or `unavailable`, for EPUB files
    pub epubcheck: String,
    /// What the file says about itself
    pub record: Option<Record>,
    pub picture: Option<Picture>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Base64
    pub jpeg: String,
}

impl Report {
    fn rejected(problem: impl Into<String>) -> Self {
        Self {
            problem: problem.into(),
            ..Self::default()
        }
    }

    fn warn(&mut self, warning: impl Into<String>) {
        let warning = warning.into();
        if self.warnings.len() < MAX_WARNINGS && !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
    }

    /// What to keep in the database. The picture is kept in the bucket.
    #[must_use]
    pub fn without_picture(&self) -> Self {
        Self {
            picture: None,
            ..self.clone()
        }
    }
}

/// Checks a file. An error means that it couldn't be checked now, and says nothing about the file.
pub async fn check(
    config: &ProcessorConfig,
    http: &reqwest::Client,
    kind: Kind,
    file: &Path,
) -> anyhow::Result<Report> {
    let Some(url) = &config.url else {
        return check_here(config, kind, file).await;
    };
    let content = tokio::fs::File::open(file).await?;
    let response = http
        .post(url.join(&format!("check/{}", kind.key()))?)
        .header(
            reqwest::header::CONTENT_LENGTH,
            content.metadata().await?.len(),
        )
        .body(reqwest::Body::wrap_stream(ReaderStream::new(content)))
        .timeout(TIME_LIMIT + EPUBCHECK_TIME_LIMIT + Duration::from_secs(300))
        .send()
        .await
        .context("the processor can't be reached")?
        .error_for_status()?;
    let body = crate::oidc::read_limited(response, usize::try_from(MAX_REPORT)?).await?;
    Ok(serde_json::from_slice(&body)?)
}

async fn check_here(config: &ProcessorConfig, kind: Kind, file: &Path) -> anyhow::Result<Report> {
    let program = match &config.program {
        Some(program) => program.clone(),
        None => std::env::current_exe()?,
    };
    let mut command = Command::new(program);
    command.arg("inspect").arg(kind.key()).arg(file);
    let Some((success, output)) = run(command, TIME_LIMIT, false).await? else {
        return Ok(Report::rejected("The file took too long to check."));
    };
    if !success {
        return Ok(Report::rejected(
            "The file can’t be checked. It may be damaged, or too large or complex.",
        ));
    }
    let mut report: Report = serde_json::from_slice(&output).context("invalid report")?;
    if kind == Kind::Epub && report.problem.is_empty() {
        epubcheck(config, file, &mut report).await?;
    }
    Ok(report)
}

/// Runs a program without our environment. Returns nothing if it ran for too long.
async fn run(
    mut command: Command,
    limit: Duration,
    errors: bool,
) -> anyhow::Result<Option<(bool, Vec<u8>)>> {
    command
        .env_clear()
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(if errors {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stderr(if errors {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .kill_on_drop(true);
    // For programs that are found by name.
    if let Some(path) = std::env::var_os("PATH") {
        command.env("PATH", path);
    }
    let mut child = command.spawn().context("failed to start the checks")?;
    let work = async {
        let mut output = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            stdout.take(MAX_REPORT).read_to_end(&mut output).await?;
        }
        if let Some(stderr) = child.stderr.take() {
            stderr.take(MAX_REPORT).read_to_end(&mut output).await?;
        }
        anyhow::Ok((child.wait().await?.success(), output))
    };
    match timeout(limit, work).await {
        Ok(result) => Ok(Some(result?)),
        // Dropping the child ends it.
        Err(_) => Ok(None),
    }
}

async fn epubcheck(
    config: &ProcessorConfig,
    file: &Path,
    report: &mut Report,
) -> anyhow::Result<()> {
    let Some((program, arguments)) = config.epubcheck.split_first() else {
        "unavailable".clone_into(&mut report.epubcheck);
        return Ok(());
    };
    // It decides by the name whether this is a whole book.
    let folder = tempfile::tempdir()?;
    let named = folder.path().join("book.epub");
    if tokio::fs::hard_link(file, &named).await.is_err() {
        tokio::fs::copy(file, &named).await?;
    }
    let mut command = Command::new(program);
    command.args(arguments).arg(&named);
    let Some((success, output)) = run(command, EPUBCHECK_TIME_LIMIT, true).await? else {
        "failed".clone_into(&mut report.epubcheck);
        report.warn("EPUBCheck took too long.");
        return Ok(());
    };
    let output = String::from_utf8_lossy(&output);
    let errors: Vec<&str> = output
        .lines()
        .filter(|line| line.starts_with("ERROR") || line.starts_with("FATAL"))
        .collect();
    // Without this, a missing Java would count as a fault in the book.
    ensure!(
        success || !errors.is_empty(),
        "EPUBCheck doesn't work: {}",
        output.lines().next().unwrap_or("")
    );
    if success {
        "passed".clone_into(&mut report.epubcheck);
        return Ok(());
    }
    "failed".clone_into(&mut report.epubcheck);
    let path = named.to_string_lossy();
    for error in errors {
        let error = error.replace(&*path, "");
        report.warn(format!(
            "EPUBCheck: {}",
            error.chars().take(300).collect::<String>()
        ));
    }
    Ok(())
}

/// Checks a file in this process, which should do nothing else. Prints the report.
pub fn inspect(kind: &str, file: &Path) -> anyhow::Result<()> {
    let kind = Kind::parse(kind).context("unknown kind of file")?;
    limit_resources()?;
    let report = look_at(kind, file)?;
    serde_json::to_writer(std::io::stdout().lock(), &report)?;
    Ok(())
}

fn limit_resources() -> anyhow::Result<()> {
    use rlimit::Resource;
    for (resource, limit) in [
        (Resource::AS, MEMORY_LIMIT),
        (Resource::CPU, TIME_LIMIT.as_secs()),
        // Nothing needs to be written.
        (Resource::FSIZE, 0),
        (Resource::CORE, 0),
        (Resource::NOFILE, 32),
    ] {
        let result = resource.set(limit, limit);
        // Not every system can limit memory, but the ones that this is deployed on can.
        if cfg!(target_os = "linux") {
            result?;
        }
    }
    Ok(())
}

fn look_at(kind: Kind, file: &Path) -> anyhow::Result<Report> {
    Ok(match kind {
        Kind::Epub => epub::check(std::fs::File::open(file)?),
        Kind::Pdf => pdf::check(file),
        Kind::Text => text(&std::fs::read(file)?),
        Kind::Picture => match picture::convert(&std::fs::read(file)?) {
            Ok(picture) => Report {
                picture: Some(picture),
                ..Report::default()
            },
            Err(error) => Report::rejected(format!("This can’t be used as a cover: {error}.")),
        },
    })
}

fn text(content: &[u8]) -> Report {
    match std::str::from_utf8(content) {
        Ok(text) if text.trim().is_empty() => Report::rejected("The file is empty."),
        Ok(text)
            if text
                .chars()
                .any(|c| c.is_control() && !"\n\r\t\u{c}".contains(c)) =>
        {
            Report::rejected("This isn’t a text file.")
        }
        Ok(_) => Report::default(),
        Err(_) => Report::rejected("The file isn’t encoded as UTF-8."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_utf_8() {
        assert_eq!(text("Ümlaut\r\n\tτ".as_bytes()).problem, "");
        for bad in [&b"\xff\xfe"[..], b"", b"\x7fELF\0\0"] {
            assert!(!text(bad).problem.is_empty(), "{bad:?}");
        }
    }

    #[test]
    fn kinds_are_known_by_their_types() {
        assert_eq!(Kind::of("application/pdf"), Some(Kind::Pdf));
        assert_eq!(Kind::of("image/png"), Some(Kind::Picture));
        assert_eq!(Kind::of("text/html"), None);
        for (kind, ..) in BOOKS {
            assert_eq!(Kind::parse(kind.key()), Some(kind));
        }
    }
}
