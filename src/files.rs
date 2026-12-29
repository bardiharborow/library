//! Digital files in an S3 bucket, which the app only reads.

use std::{
    collections::HashMap,
    io::{self, Read, Seek, SeekFrom},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, anyhow};
use diesel::prelude::*;
use diesel_async::RunQueryDsl;
use futures_util::TryStreamExt;
use object_store::{
    ObjectMeta, ObjectStore, ObjectStoreExt,
    aws::{AmazonS3, AmazonS3Builder},
    path::Path,
    signer::{Method, SignedUrlOptions, Signer},
};
use serde::{Deserialize, Serialize};
use tokio::runtime::Handle;
use url::Url;

use crate::{
    AppState,
    catalogue::{Candidate, opf, store},
    config::BucketConfig,
    schema::digital_files,
};

/// How long a download link works. Downloads that have started aren't cut off.
const LINK_LIFETIME: Duration = Duration::from_secs(300);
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
    pub signer: Arc<dyn Signer>,
    pub prefix: Path,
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
            .build()
            .context("invalid S3 settings")?;
        let bucket = Arc::new(bucket);
        Ok(Self {
            store: Arc::<AmazonS3>::clone(&bucket),
            signer: bucket,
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
}

/// The media type of a file, if it's of a kind that the library keeps.
pub fn media_type(key: &str) -> Option<&'static str> {
    let (_, extension) = key.rsplit_once('.')?;
    MEDIA_TYPES
        .iter()
        .find(|(known, _)| extension.eq_ignore_ascii_case(known))
        .map(|(_, media_type)| *media_type)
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
        let version = object
            .e_tag
            .clone()
            .unwrap_or_else(|| format!("{}-{}", object.last_modified.timestamp(), object.size));
        let old = known.remove(&key);
        if let Some((_, old_version, true)) = &old
            && *old_version == version
        {
            continue;
        }
        let candidate = if media_type == "application/epub+zip" {
            match read_epub(Arc::clone(&files.store), object.clone()).await {
                Ok(candidate) => candidate,
                Err(error) => {
                    tracing::warn!("failed to read metadata from {key}: {error:#}");
                    result.unreadable.push(key.clone());
                    None
                }
            }
        } else {
            None
        };
        if old.is_some() {
            result.changed += 1;
        } else {
            result.added += 1;
        }
        save(state, &object, media_type, &version, candidate).await?;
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

async fn save(
    state: &AppState,
    object: &ObjectMeta,
    media_type: &str,
    version: &str,
    candidate: Option<Candidate>,
) -> anyhow::Result<()> {
    let mut conn = state.db.get().await?;
    let matches = match &candidate {
        Some(candidate) => store::matching(&mut conn, &candidate.record).await?,
        None => Vec::new(),
    };
    // Several editions can share an ISBN by mistake. A librarian has to choose then.
    let instance_id = match matches.as_slice() {
        [id] => Some(*id),
        _ => None,
    };
    let values = (
        digital_files::version.eq(version),
        digital_files::size.eq(i64::try_from(object.size)?),
        digital_files::media_type.eq(media_type),
        digital_files::candidate.eq(candidate.map(serde_json::to_value).transpose()?),
        digital_files::present.eq(true),
    );
    diesel::insert_into(digital_files::table)
        .values((
            digital_files::object_key.eq(object.location.as_ref()),
            digital_files::instance_id.eq(instance_id),
            values.clone(),
        ))
        .on_conflict(digital_files::object_key)
        .do_update()
        // Keeps the instance, which a librarian may have chosen.
        .set(values)
        .execute(&mut conn)
        .await?;
    Ok(())
}

/// Reads the metadata in an EPUB file without downloading all of it.
async fn read_epub(
    store: Arc<dyn ObjectStore>,
    object: ObjectMeta,
) -> anyhow::Result<Option<Candidate>> {
    let handle = Handle::current();
    let key = object.location.to_string();
    let package = tokio::task::spawn_blocking(move || {
        let file = RemoteFile {
            store,
            object,
            handle,
            position: 0,
            block: Vec::new(),
            block_start: 0,
        };
        let mut archive = zip::ZipArchive::new(file)?;
        let mut read = |name: &str| -> anyhow::Result<String> {
            let mut text = String::new();
            archive
                .by_name(name)?
                .take(MAX_METADATA)
                .read_to_string(&mut text)?;
            Ok(text)
        };
        let path = opf::package_path(&read("META-INF/container.xml")?)?
            .context("the file doesn't name its package document")?;
        read(&path)
    })
    .await??;
    let record = opf::read(&package)?;
    if record.title.is_empty() {
        return Ok(None);
    }
    Ok(Some(Candidate {
        source: "file".to_owned(),
        key,
        format: "opf".to_owned(),
        original: package.replace('\0', ""),
        record,
    }))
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
