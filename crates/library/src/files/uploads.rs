//! Files that staff send. The browser sends them straight to the bucket, with a form that is signed
//! here. Whatever the browser says about that is only a hint to look.

use diesel_async::AsyncPgConnection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use crate::{
    AppError, AppState,
    catalogue::record::clean,
    config::StorageConfig,
    graph::{Kind, get_active, random_id},
    jobs,
    processor::{BOOKS, PICTURES},
    rdf::io::Format,
    s3::{FormRules, UploadForm},
    sql::sql,
};

/// The largest list or description that staff can import
pub const MAX_IMPORT: u64 = 32 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Purpose {
    Book,
    Cover,
    Rdf,
    Copies,
    Moves,
}

impl Purpose {
    pub fn key(self) -> &'static str {
        match self {
            Self::Book => "book",
            Self::Cover => "cover",
            Self::Rdf => "rdf",
            Self::Copies => "copies",
            Self::Moves => "moves",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        [
            Self::Book,
            Self::Cover,
            Self::Rdf,
            Self::Copies,
            Self::Moves,
        ]
        .into_iter()
        .find(|purpose| purpose.key() == key)
    }

    /// Media types with their usual file extensions
    pub fn formats(self) -> Vec<(&'static str, &'static str)> {
        match self {
            Self::Book => BOOKS
                .iter()
                .map(|(_, media_type, extension)| (*media_type, *extension))
                .collect(),
            Self::Cover => PICTURES.to_vec(),
            Self::Rdf => Format::ALL
                .iter()
                .map(|format| (format.media_type(), format.extension()))
                .collect(),
            Self::Copies | Self::Moves => vec![("text/csv", "csv")],
        }
    }

    pub fn max_size(self, config: &StorageConfig) -> u64 {
        match self {
            Self::Book => config.max_book,
            Self::Cover => config.max_cover,
            Self::Rdf | Self::Copies | Self::Moves => MAX_IMPORT,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewUpload {
    pub purpose: Purpose,
    pub media_type: String,
    /// The digital edition that a book is for, or the edition of a cover
    #[serde(default)]
    pub instance: Option<String>,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Upload {
    pub id: Uuid,
    pub actor: Option<Uuid>,
    pub purpose: Purpose,
    pub media_type: String,
    pub instance_id: Option<String>,
    pub file_name: String,
    #[serde(skip_serializing)]
    pub declared_size: Option<u64>,
    pub max_size: u64,
    #[serde(skip_serializing)]
    pub object_key: String,
    #[serde(skip_serializing)]
    pub s3_version: Option<String>,
    pub state: String,
    pub reason: String,
    #[serde(skip_serializing)]
    pub report: Option<Value>,
    #[serde(skip_serializing)]
    pub warnings_accepted_by: Option<Uuid>,
    pub size: Option<u64>,
    #[serde(skip_serializing)]
    pub scan: String,
    pub result: String,
    pub created_at: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    #[serde(default, skip_serializing)]
    pub sha256_hex: Option<String>,
}

impl Upload {
    pub fn state_label(&self) -> &'static str {
        match self.state.as_str() {
            "pending" => "Waiting for the file",
            "checking" => "Being checked",
            "needs_review" => "Needs a decision",
            "accepted" => "Done",
            "rejected" => "Rejected",
            "expired" => "Never arrived",
            _ => "",
        }
    }

    pub fn warnings(&self) -> Vec<String> {
        let warnings = self
            .report
            .as_ref()
            .and_then(|report| report.get("warnings"));
        warnings
            .and_then(|warnings| serde_json::from_value(warnings.clone()).ok())
            .unwrap_or_default()
    }
}

const COLUMNS: &str = "SELECT uploads.*, encode(sha256, 'hex') AS sha256_hex FROM uploads";

pub async fn get(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Upload, AppError> {
    let upload = sql(format!("{COLUMNS} WHERE id = $1"))
        .bind(id)
        .optional(conn)
        .await?;
    upload.ok_or(AppError::NotFound)
}

/// The newest uploads that aren't finished, and the newest finished ones.
pub async fn list(conn: &mut AsyncPgConnection) -> Result<Vec<Upload>, AppError> {
    sql(format!("{COLUMNS} ORDER BY state NOT IN ('needs_review', 'checking', 'pending'), created_at DESC LIMIT 100"))
        .all(conn)
        .await
}

/// Records what is going to be sent, and returns a form to send it with. `back` is where the bucket
/// sends the browser afterwards, unless this is for an API client.
pub async fn request(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    user: Uuid,
    new: &NewUpload,
    browser: bool,
) -> Result<(Upload, UploadForm), AppError> {
    let storage = state.config.storage.as_ref();
    let storage =
        storage.ok_or_else(|| AppError::Dependency("No bucket for files is set up.".to_owned()))?;
    if !new
        .purpose
        .formats()
        .iter()
        .any(|(media_type, _)| *media_type == new.media_type)
    {
        return Err(AppError::field(
            "mediaType",
            "Files of this type aren’t accepted here.",
        ));
    }
    let max_size = new.purpose.max_size(storage);
    if let Some(size) = new.size
        && !(1..=max_size).contains(&size)
    {
        return Err(AppError::field(
            "size",
            format!("The file can have up to {max_size} bytes, and can’t be empty."),
        ));
    }
    if matches!(new.purpose, Purpose::Book | Purpose::Cover) {
        let instance = new
            .instance
            .as_deref()
            .unwrap_or("")
            .rsplit('/')
            .next()
            .unwrap_or("");
        get_active(conn, instance, Kind::Instance)
            .await
            .map_err(|_error| {
                AppError::field("instance", "The library doesn’t have this edition.")
            })?;
        let digital: Option<bool> = sql("SELECT digital FROM instances WHERE id = $1")
            .bind(instance)
            .value(conn)
            .await?;
        if new.purpose == Purpose::Book && digital != Some(true) {
            return Err(AppError::field(
                "instance",
                "This is a printed edition. Add a digital edition for the file.",
            ));
        }
    } else if new.instance.is_some() {
        return Err(AppError::field(
            "instance",
            "Only books and covers belong to an edition.",
        ));
    }
    let id = Uuid::new_v4();
    let key = format!("quarantine/{id}/{}", random_id(16));
    let expires_at = OffsetDateTime::now_utc() + storage.upload_form;
    sql("INSERT INTO uploads (id, actor, purpose, media_type, instance_id, file_name, declared_size, max_size, object_key, expires_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)")
    .bind(id)
    .bind(user)
    .bind(new.purpose.key())
    .bind(&new.media_type)
    .bind(new.instance.as_deref().and_then(|instance| instance.rsplit('/').next()).map(str::to_owned))
    .bind(clean(&new.file_name, false).chars().take(200).collect::<String>())
    .bind(new.size.map(i64::try_from).transpose().map_err(anyhow::Error::new)?)
    .bind(i64::try_from(max_size).map_err(anyhow::Error::new)?)
    .bind(&key)
    .bind(expires_at)
    .run(conn)
    .await?;
    let back: Option<Url> = browser
        .then(|| format!("{}/uploads/{id}/sent", state.origin()).parse())
        .transpose()
        .map_err(anyhow::Error::new)?;
    let rules = FormRules {
        key: &key,
        media_type: &new.media_type,
        min_size: new.size.unwrap_or(1),
        max_size: new.size.unwrap_or(max_size),
        redirect: back.as_ref(),
        lifetime: storage.upload_form,
    };
    let form = state.bucket()?.upload_form(&rules).await?;
    Ok((get(conn, id).await?, form))
}

/// Asks the worker to look for the file. Doing so again changes nothing.
pub async fn sent(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Upload, AppError> {
    let upload = get(conn, id).await?;
    if upload.state == "pending" {
        check_later(conn, id).await?;
    }
    Ok(upload)
}

async fn check_later(conn: &mut AsyncPgConnection, id: Uuid) -> Result<(), AppError> {
    let job = jobs::New::of("intake", json!({ "upload": id })).once(format!("intake:{id}"));
    let job = jobs::enqueue(conn, &job).await?;
    sql("UPDATE uploads SET job_id = $2 WHERE id = $1")
        .bind(id)
        .bind(job)
        .run(conn)
        .await?;
    Ok(())
}

/// Accepts the warnings about a file, so that it is published. Must run in a transaction.
pub async fn accept(conn: &mut AsyncPgConnection, id: Uuid, user: Uuid) -> Result<(), AppError> {
    let changed = sql("UPDATE uploads SET state = 'checking', warnings_accepted_by = $2 WHERE id = $1 AND state = 'needs_review'")
        .bind(id)
        .bind(user)
        .run(conn)
        .await?;
    if changed == 0 {
        get(conn, id).await?;
        return Err(AppError::Conflict(
            "Someone has already decided about this file.".to_owned(),
        ));
    }
    check_later(conn, id).await
}

/// Turns down a file that waits for a decision. The object is deleted with other leftovers.
pub async fn reject(conn: &mut AsyncPgConnection, id: Uuid, reason: &str) -> Result<(), AppError> {
    let reason = clean(reason, false);
    let reason = if reason.is_empty() {
        "A librarian turned it down.".to_owned()
    } else {
        reason
    };
    let changed = sql(
        "UPDATE uploads SET state = 'rejected', reason = $2, report = report - 'picture'
        WHERE id = $1 AND state = 'needs_review'",
    )
    .bind(id)
    .bind(reason)
    .run(conn)
    .await?;
    if changed == 0 {
        get(conn, id).await?;
        return Err(AppError::Conflict(
            "Someone has already decided about this file.".to_owned(),
        ));
    }
    Ok(())
}

/// Looks for files whose browser never came back, and ends forms that weren't used.
pub async fn sweep(conn: &mut AsyncPgConnection) -> Result<usize, AppError> {
    let waiting: Vec<Uuid> = sql(
        "SELECT id FROM uploads WHERE state = 'pending' AND created_at < now() - interval '2 minutes'
            OR state = 'checking' AND NOT EXISTS (SELECT FROM jobs
                WHERE jobs.id = uploads.job_id AND jobs.state IN ('queued', 'running', 'retry_wait', 'failed'))
        ORDER BY created_at LIMIT 500",
    )
    .values(conn)
    .await?;
    for id in &waiting {
        check_later(conn, *id).await?;
    }
    Ok(waiting.len())
}
