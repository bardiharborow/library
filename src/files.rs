//! Digital files in an S3 bucket. The app reads and deletes them, but browsers send uploads straight
//! to the bucket.

use std::{
    collections::HashMap,
    fmt::Write,
    io::{self, Read, Seek, SeekFrom},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, anyhow};
use base64::{
    Engine,
    prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD},
};
use diesel::prelude::*;
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl};
use futures_util::TryStreamExt;
use hmac::{Hmac, KeyInit, Mac};
use object_store::{
    ObjectMeta, ObjectStore, ObjectStoreExt,
    aws::{AmazonS3, AmazonS3Builder, AwsCredential},
    path::Path,
    signer::{Method, SignedUrlOptions, Signer},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::Sha256;
use time::{OffsetDateTime, format_description::well_known::Rfc3339, macros::format_description};
use tokio::runtime::Handle;
use url::Url;
use uuid::Uuid;

use crate::{
    AppError, AppState,
    catalogue::{Candidate, opf, store},
    config::BucketConfig,
    covers,
    schema::{digital_files, instances},
};

/// How long a download link works. Downloads that have started aren't cut off.
const LINK_LIFETIME: Duration = Duration::from_secs(300);
/// How long an upload form works. It is only checked when an upload starts.
const FORM_LIFETIME: time::Duration = time::Duration::hours(1);
/// The most that S3 accepts from a form.
const MAX_UPLOAD: u64 = 5 * 1024 * 1024 * 1024;
/// Starts the name of the folder for files of one instance, before its UUID.
const EDITION_FOLDER: &str = "edition-";
/// How much to read from the bucket at once.
const BLOCK: u64 = 256 * 1024;
/// Far more than a book's metadata needs.
const MAX_METADATA: u64 = 4 * 1024 * 1024;

const MEDIA_TYPES: &[(&str, &str)] = &[
    ("epub", "application/epub+zip"),
    ("pdf", "application/pdf"),
    ("mobi", "application/x-mobipocket-ebook"),
    ("azw3", "application/vnd.amazon.ebook"),
    ("cbz", "application/vnd.comicbook+zip"),
    ("mp3", "audio/mpeg"),
    ("m4b", "audio/mp4"),
];

#[derive(Clone)]
pub struct Files {
    pub store: Arc<dyn ObjectStore>,
    pub signer: Arc<AmazonS3>,
    pub bucket: String,
    pub prefix: Path,
}

/// A form that lets a browser add one file to the bucket, without the file passing through the app.
/// <https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-post-example.html>
#[derive(Debug)]
pub struct UploadForm {
    pub action: Url,
    /// Hidden fields, which must come before the file.
    pub fields: Vec<(&'static str, String)>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanResult {
    pub added: usize,
    pub changed: usize,
    pub missing: usize,
    /// Files whose metadata couldn't be read
    pub unreadable: Vec<String>,
}

impl Files {
    pub fn from_config(config: &BucketConfig) -> anyhow::Result<Self> {
        let bucket = AmazonS3Builder::from_env()
            .with_bucket_name(&config.name)
            // Only one file is deleted at a time, and not every service supports more.
            .with_disable_bulk_delete(true)
            .build()
            .context("invalid S3 settings")?;
        let bucket = Arc::new(bucket);
        Ok(Self {
            store: Arc::<AmazonS3>::clone(&bucket),
            signer: bucket,
            bucket: config.name.clone(),
            prefix: Path::parse(config.prefix.trim_matches('/')).context("invalid S3_PREFIX")?,
        })
    }

    /// Returns a link that anyone can use for a few minutes.
    pub async fn link(&self, key: &str) -> anyhow::Result<Url> {
        let path = Path::parse(key)?;
        let name = path.filename().unwrap_or("download");
        let name: String =
            url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>();
        // This header needs %20 instead.
        let name = name.replace('+', "%20");
        let options = SignedUrlOptions::new().with_query([(
            "response-content-disposition",
            format!("attachment; filename*=UTF-8''{name}"),
        )]);
        Ok(self
            .signer
            .signed_url_opts(Method::GET, &path, LINK_LIFETIME, &options)
            .await?)
    }

    /// Deletes a file from the bucket. It's no error if it is already gone.
    pub async fn delete(&self, key: &str) -> Result<(), AppError> {
        let path = Path::parse(key).context("invalid object key")?;
        match self.store.delete(&path).await {
            Ok(()) | Err(object_store::Error::NotFound { .. }) => Ok(()),
            Err(error @ object_store::Error::PermissionDenied { .. }) => {
                tracing::warn!("the bucket refused to delete {key}: {error}");
                Err(AppError::Conflict(
                    "The bucket doesn't let the library delete files.".to_owned(),
                ))
            }
            Err(error) => Err(anyhow::Error::new(error)
                .context("failed to delete a file from the bucket")
                .into()),
        }
    }

    /// Returns a form that anyone can use for a while. Afterwards, the bucket sends the browser to
    /// `redirect`, with the file's `key` in the query. The file is for the edition with the UUID `instance`, if there is one.
    pub async fn upload_form(
        &self,
        redirect: &Url,
        instance: Option<Uuid>,
    ) -> anyhow::Result<UploadForm> {
        let credential = self.signer.credentials().get_credential().await?;
        // Only signed links tell the bucket's address and region, whichever way they were set.
        let mut action = self
            .signer
            .signed_url(Method::POST, &Path::from("x"), LINK_LIFETIME)
            .await?;
        let region = action
            .query_pairs()
            .find(|(name, _)| name == "X-Amz-Credential")
            .and_then(|(_, scope)| scope.rsplit('/').nth(2).map(str::to_owned))
            .context("a signed link has no region")?;
        action.set_query(None);
        let path = action.path().trim_end_matches('x').trim_end_matches('/');
        let path = path.to_owned();
        action.set_path(&path);

        // Forms can't be told not to replace a file, so each gets a folder of its own.
        let folder = BASE64_URL_SAFE_NO_PAD.encode(rand::random::<[u8; 12]>());
        // The bucket only accepts this folder, so `edition` can trust it.
        let edition = instance.map_or_else(String::new, |uuid| format!("{EDITION_FOLDER}{uuid}/"));
        let folder = format!("{}/uploads/{edition}{folder}/", self.prefix);
        let fields = sign_form(
            &credential,
            &region,
            &self.bucket,
            folder.trim_start_matches('/'),
            redirect,
            OffsetDateTime::now_utc(),
        )?;
        Ok(UploadForm { action, fields })
    }

    /// The instance that a file was uploaded for. It may have been deleted since.
    pub fn edition(&self, key: &Path) -> Option<Uuid> {
        let mut parts = key.prefix_match(&self.prefix)?;
        if parts.next()?.as_ref() != "uploads" {
            return None;
        }
        let edition = parts.next()?;
        // Otherwise, this is the name of the file.
        parts.next()?;
        edition.as_ref().strip_prefix(EDITION_FOLDER)?.parse().ok()
    }
}

fn sign_form(
    credential: &AwsCredential,
    region: &str,
    bucket: &str,
    folder: &str,
    redirect: &Url,
    now: OffsetDateTime,
) -> anyhow::Result<Vec<(&'static str, String)>> {
    let date = now.format(format_description!("[year][month][day]"))?;
    let time = now.format(format_description!(
        "[year][month][day]T[hour][minute][second]Z"
    ))?;
    let scope = format!("{}/{date}/{region}/s3/aws4_request", credential.key_id);
    let mut fields = vec![
        ("success_action_redirect", redirect.to_string()),
        ("x-amz-algorithm", "AWS4-HMAC-SHA256".to_owned()),
        ("x-amz-credential", scope),
        ("x-amz-date", time),
    ];
    if let Some(token) = &credential.token {
        fields.push(("x-amz-security-token", token.clone()));
    }
    let mut conditions = vec![
        json!({ "bucket": bucket }),
        json!(["starts-with", "$key", folder]),
        json!(["content-length-range", 1, MAX_UPLOAD]),
    ];
    conditions.extend(fields.iter().map(|(name, value)| json!({ *name: value })));
    let expiration = (now + FORM_LIFETIME)
        .replace_nanosecond(0)?
        .format(&Rfc3339)?;
    let policy = json!({ "expiration": expiration, "conditions": conditions });
    let policy = BASE64_STANDARD.encode(policy.to_string());

    let mut key = format!("AWS4{}", credential.secret_key).into_bytes();
    for part in [&date, region, "s3", "aws4_request"] {
        key = hmac(&key, part)?;
    }
    let mut signature = String::new();
    for byte in hmac(&key, &policy)? {
        write!(signature, "{byte:02x}")?;
    }
    // The bucket fills in the name.
    fields.push(("key", format!("{folder}${{filename}}")));
    fields.push(("policy", policy));
    fields.push(("x-amz-signature", signature));
    Ok(fields)
}

fn hmac(key: &[u8], message: &str) -> anyhow::Result<Vec<u8>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key)?;
    mac.update(message.as_bytes());
    Ok(mac.finalize().into_bytes().to_vec())
}

/// The extensions of files that the library keeps, for a file input's `accept` attribute.
pub fn accepted() -> String {
    let extensions: Vec<_> = MEDIA_TYPES
        .iter()
        .map(|(extension, _)| format!(".{extension}"))
        .collect();
    extensions.join(",")
}

/// The media type of a file, if it's of a kind that the library keeps.
pub fn media_type(key: &str) -> Option<&'static str> {
    let (_, extension) = key.rsplit_once('.')?;
    MEDIA_TYPES
        .iter()
        .find(|(known, _)| extension.eq_ignore_ascii_case(known))
        .map(|(_, media_type)| *media_type)
}

/// What an EPUB says about itself.
#[derive(Default)]
struct Book {
    candidate: Option<Candidate>,
    /// A picture that is ready to keep
    cover: Option<Vec<u8>>,
}

/// Compares the bucket with the database.
pub async fn scan(state: &AppState) -> anyhow::Result<ScanResult> {
    let files = state.files.as_ref().context("S3_BUCKET is not set")?;
    let mut known: HashMap<String, (i64, String, bool)> = {
        let mut conn = state.db.get().await?;
        digital_files::table
            .select((
                digital_files::object_key,
                (
                    digital_files::id,
                    digital_files::version,
                    digital_files::present,
                ),
            ))
            .load::<(String, (i64, String, bool))>(&mut conn)
            .await?
            .into_iter()
            .collect()
    };

    let mut result = ScanResult::default();
    let mut objects = files.store.list(Some(&files.prefix));
    while let Some(object) = objects
        .try_next()
        .await
        .context("failed to list the bucket")?
    {
        let key = object.location.to_string();
        let Some(media_type) = media_type(&key) else {
            continue;
        };
        let version = version(&object);
        let old = known.remove(&key);
        if let Some((_, old_version, true)) = &old
            && *old_version == version
        {
            continue;
        }
        if old.is_some() {
            result.changed += 1;
        } else {
            result.added += 1;
        }
        if !index(state, files, &object, media_type).await? {
            result.unreadable.push(key);
        }
    }

    // Only after the whole list was read, or a network error would look like deleted files.
    let missing: Vec<i64> = known
        .into_values()
        .filter(|(_, _, present)| *present)
        .map(|(id, ..)| id)
        .collect();
    result.missing = missing.len();
    let mut conn = state.db.get().await?;
    diesel::update(digital_files::table.filter(digital_files::id.eq_any(missing)))
        .set(digital_files::present.eq(false))
        .execute(&mut conn)
        .await?;
    Ok(result)
}

/// Adds one file without a scan. Returns whether the bucket has it.
pub async fn add(state: &AppState, key: &Path) -> anyhow::Result<bool> {
    let files = state.files.as_ref().context("S3_BUCKET is not set")?;
    let Some(media_type) = media_type(key.as_ref()) else {
        return Ok(false);
    };
    let object = match files.store.head(key).await {
        Ok(object) => object,
        Err(object_store::Error::NotFound { .. }) => return Ok(false),
        Err(error) => return Err(error).context("failed to look up a file in the bucket"),
    };
    index(state, files, &object, media_type).await?;
    Ok(true)
}

/// Changes when the file does.
fn version(object: &ObjectMeta) -> String {
    object
        .e_tag
        .clone()
        .unwrap_or_else(|| format!("{}-{}", object.last_modified.timestamp(), object.size))
}

/// Saves what is known about a file. Returns false if its metadata couldn't be read.
async fn index(
    state: &AppState,
    files: &Files,
    object: &ObjectMeta,
    media_type: &str,
) -> anyhow::Result<bool> {
    let mut readable = true;
    let book = if media_type == "application/epub+zip" {
        read_epub(Arc::clone(&files.store), object.clone())
            .await
            .unwrap_or_else(|error| {
                let key = &object.location;
                tracing::warn!("failed to read metadata from {key}: {error:#}");
                readable = false;
                Book::default()
            })
    } else {
        Book::default()
    };
    let edition = files.edition(&object.location);
    save(state, object, media_type, book, edition).await?;
    Ok(readable)
}

async fn save(
    state: &AppState,
    object: &ObjectMeta,
    media_type: &str,
    book: Book,
    edition: Option<Uuid>,
) -> anyhow::Result<()> {
    let mut conn = state.db.get().await?;
    conn.transaction(async |conn| save_in(conn, object, media_type, book, edition).await)
        .await
}

async fn save_in(
    conn: &mut AsyncPgConnection,
    object: &ObjectMeta,
    media_type: &str,
    Book { candidate, cover }: Book,
    edition: Option<Uuid>,
) -> anyhow::Result<()> {
    let chosen: Option<i64> = match edition {
        Some(uuid) => instances::table
            .filter(instances::uuid.eq(uuid))
            .select(instances::id)
            .first(conn)
            .await
            .optional()?,
        None => None,
    };
    let matches = match (chosen, &candidate) {
        (Some(id), _) => vec![id],
        (None, Some(candidate)) => store::matching(conn, &candidate.record).await?,
        (None, None) => Vec::new(),
    };
    // Several editions can share an ISBN by mistake. A librarian has to choose then.
    let instance_id = match matches.as_slice() {
        [id] => Some(*id),
        _ => None,
    };
    let old_cover: Option<i64> = digital_files::table
        .filter(digital_files::object_key.eq(object.location.as_ref()))
        .select(digital_files::cover_id)
        .first(conn)
        .await
        .optional()?
        .flatten();
    let cover_id = match cover {
        Some(jpeg) => Some(covers::add(conn, &jpeg).await?),
        None => None,
    };
    let values = (
        digital_files::version.eq(version(object)),
        digital_files::size.eq(i64::try_from(object.size)?),
        digital_files::media_type.eq(media_type),
        digital_files::candidate.eq(candidate.map(serde_json::to_value).transpose()?),
        digital_files::present.eq(true),
        digital_files::cover_id.eq(cover_id),
    );
    let id = diesel::insert_into(digital_files::table)
        .values((
            digital_files::object_key.eq(object.location.as_ref()),
            digital_files::instance_id.eq(instance_id),
            values.clone(),
        ))
        .on_conflict(digital_files::object_key)
        .do_update()
        // Keeps the instance, which a librarian may have chosen.
        .set(values)
        .returning(digital_files::id)
        .get_result(conn)
        .await?;
    covers::use_from_file(conn, id, old_cover).await?;
    Ok(())
}

/// Reads the metadata and cover in an EPUB file without downloading all of it.
async fn read_epub(store: Arc<dyn ObjectStore>, object: ObjectMeta) -> anyhow::Result<Book> {
    let handle = Handle::current();
    let key = object.location.to_string();
    let (package, cover) = tokio::task::spawn_blocking(move || {
        let file = RemoteFile {
            store,
            object,
            handle,
            position: 0,
            block: Vec::new(),
            block_start: 0,
        };
        let mut archive = zip::ZipArchive::new(file)?;
        let mut read = |name: &str, limit: u64| -> anyhow::Result<Vec<u8>> {
            let mut content = Vec::new();
            archive
                .by_name(name)?
                .take(limit)
                .read_to_end(&mut content)?;
            Ok(content)
        };
        let path = opf::package_path(&String::from_utf8(read(
            "META-INF/container.xml",
            MAX_METADATA,
        )?)?)?
        .context("the file doesn't name its package document")?;
        let package = String::from_utf8(read(&path, MAX_METADATA)?)?;
        // A book without a cover is still a book.
        let limit = u64::try_from(covers::MAX_FILE)?;
        let cover = opf::cover_path(&package, &path)
            .and_then(|path| path.map(|path| read(&path, limit)).transpose());
        anyhow::Ok((package, cover))
    })
    .await??;
    let cover = match cover {
        Ok(Some(file)) => covers::convert(file).await.map(Some),
        other => other,
    }
    .unwrap_or_else(|error| {
        tracing::warn!("failed to read the cover in {key}: {error:#}");
        None
    });
    let record = opf::read(&package)?;
    let candidate = (!record.title.is_empty()).then(|| Candidate {
        source: "file".to_owned(),
        key,
        format: "opf".to_owned(),
        original: package.replace('\0', ""),
        record,
    });
    Ok(Book { candidate, cover })
}

/// Reads parts of an object as they are needed. Blocks, so don't use it in async code.
struct RemoteFile {
    store: Arc<dyn ObjectStore>,
    object: ObjectMeta,
    handle: Handle,
    position: u64,
    block: Vec<u8>,
    block_start: u64,
}

impl Read for RemoteFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.object.size {
            return Ok(0);
        }
        let start = self.position - self.position % BLOCK;
        if self.block.is_empty() || self.block_start != start {
            let range = start..(start + BLOCK).min(self.object.size);
            let block = self
                .handle
                .block_on(self.store.get_range(&self.object.location, range))
                .map_err(io::Error::other)?;
            self.block = block.to_vec();
            self.block_start = start;
        }
        let offset = usize::try_from(self.position - start).map_err(io::Error::other)?;
        let mut rest = self.block.get(offset..).unwrap_or_default();
        let count = rest.read(buffer)?;
        self.position += u64::try_from(count).map_err(io::Error::other)?;
        Ok(count)
    }
}

impl Seek for RemoteFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let position = match to {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(offset) => self.object.size.checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        };
        self.position =
            position.ok_or_else(|| io::Error::other(anyhow!("tried to read before the start")))?;
        Ok(self.position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_books_and_audio_are_kept() {
        assert_eq!(media_type("a/b.EPUB"), Some("application/epub+zip"));
        assert_eq!(media_type("a.pdf"), Some("application/pdf"));
        assert_eq!(media_type("cover.jpg"), None);
        assert_eq!(media_type("epub"), None);
    }

    #[test]
    fn upload_forms_are_signed() {
        let credential = AwsCredential {
            key_id: "AKIAIOSFODNN7EXAMPLE".to_owned(),
            secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_owned(),
            token: Some("temporary".to_owned()),
        };
        let redirect = "https://library.test/files/uploaded".parse().unwrap();
        let now = time::macros::datetime!(2026-01-02 03:04:05.6 UTC);
        let fields = sign_form(&credential, "eu-west-1", "books", "a/b/", &redirect, now).unwrap();
        let fields: HashMap<_, _> = fields.into_iter().collect();
        assert_eq!(fields["key"], "a/b/${filename}");
        let policy = BASE64_STANDARD.decode(&fields["policy"]).unwrap();
        let policy: serde_json::Value = serde_json::from_slice(&policy).unwrap();
        assert_eq!(
            policy,
            json!({
                "expiration": "2026-01-02T04:04:05Z",
                "conditions": [
                    { "bucket": "books" },
                    ["starts-with", "$key", "a/b/"],
                    ["content-length-range", 1, 5_368_709_120_u64],
                    { "success_action_redirect": "https://library.test/files/uploaded" },
                    { "x-amz-algorithm": "AWS4-HMAC-SHA256" },
                    { "x-amz-credential": "AKIAIOSFODNN7EXAMPLE/20260102/eu-west-1/s3/aws4_request" },
                    { "x-amz-date": "20260102T030405Z" },
                    { "x-amz-security-token": "temporary" },
                ],
            })
        );
        // From botocore, for the same policy.
        assert_eq!(
            fields["x-amz-signature"],
            "52e117ab50c0c89532b78dde4b54bf660cca2682c5e8ca684141d45d96de0446"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn files_are_read_in_blocks() {
        let store: Arc<dyn ObjectStore> = Arc::new(object_store::memory::InMemory::new());
        let path = Path::from("a");
        let content: Vec<u8> = (0..=250).cycle().take(600_000).collect();
        store.put(&path, content.clone().into()).await.unwrap();
        let object = store.head(&path).await.unwrap();
        let handle = Handle::current();
        let (read, end) = tokio::task::spawn_blocking(move || {
            let mut file = RemoteFile {
                store,
                object,
                handle,
                position: 0,
                block: Vec::new(),
                block_start: 0,
            };
            let mut read = Vec::new();
            file.read_to_end(&mut read).unwrap();
            assert!(file.seek(SeekFrom::Current(-700_000)).is_err());
            file.seek(SeekFrom::End(-3)).unwrap();
            file.seek(SeekFrom::Current(1)).unwrap();
            let mut end = Vec::new();
            file.read_to_end(&mut end).unwrap();
            (read, end)
        })
        .await
        .unwrap();
        assert_eq!(read, content);
        assert_eq!(end, content[content.len() - 2..]);
    }
}
