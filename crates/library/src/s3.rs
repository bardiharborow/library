//! The bucket that files are in. Browsers and reading apps transfer files directly, using links and
//! forms that are signed here. Every object has a version, and links are always for one version.

use std::{fmt::Write, path::Path, sync::Arc, time::Duration};

use anyhow::{Context, anyhow, bail, ensure};
use base64::{Engine, prelude::BASE64_STANDARD};
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use hmac::{Hmac, KeyInit, Mac};
use object_store::{
    CredentialProvider, StaticCredentialProvider,
    aws::{AmazonS3Builder, AwsCredential},
};
use reqwest::{Method, Response, StatusCode, header::HeaderMap};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use time::{OffsetDateTime, format_description::well_known::Rfc3339, macros::format_description};
use url::Url;

use crate::config::{BackupConfig, StorageConfig};

/// How long the library's own requests stay valid
const OWN_REQUEST: Duration = Duration::from_secs(300);

#[derive(Clone)]
pub struct S3 {
    /// The address of the bucket, ending with a slash
    base: Url,
    bucket: String,
    region: String,
    encryption: Option<String>,
    credentials: Arc<dyn CredentialProvider<Credential = AwsCredential>>,
    http: reqwest::Client,
}

/// An object as the bucket has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    pub key: String,
    pub version: String,
    pub size: u64,
    pub modified: OffsetDateTime,
    /// Deleted objects leave one of these, and their earlier versions.
    pub delete_marker: bool,
}

/// How to send a downloaded file to the reader.
pub struct Delivery<'a> {
    pub media_type: &'a str,
    /// Files without a name are shown instead of saved.
    pub file_name: Option<&'a str>,
    pub cache_control: &'a str,
}

/// A form that lets a browser add one file to the bucket, without the file passing through the app,
/// <https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-HTTPPOSTConstructPolicy.html>.
#[derive(Debug, Clone, serde::Serialize)]
pub struct UploadForm {
    pub action: Url,
    /// Hidden fields, which must come before the file
    pub fields: Vec<(&'static str, String)>,
}

pub struct FormRules<'a> {
    pub key: &'a str,
    pub media_type: &'a str,
    pub min_size: u64,
    pub max_size: u64,
    /// Where the bucket sends the browser afterwards. Apps get a 201 response instead.
    pub redirect: Option<&'a Url>,
    pub lifetime: Duration,
}

impl S3 {
    pub fn new(config: &StorageConfig, http: reqwest::Client) -> anyhow::Result<Self> {
        // It knows all the ways in which a workload can get credentials.
        let mut store = AmazonS3Builder::from_env()
            .with_bucket_name(&config.bucket)
            .with_region(&config.region);
        if let Some((id, secret)) = &config.key_files {
            let read = |path: &Path| {
                std::fs::read_to_string(path)
                    .map(|text| text.trim().to_owned())
                    .with_context(|| format!("failed to read {}", path.display()))
            };
            store = store
                .with_access_key_id(read(id)?)
                .with_secret_access_key(read(secret)?);
        }
        let store = store.build().context("invalid S3 settings")?;
        Self::with_credentials(config, Arc::clone(store.credentials()), http)
    }

    pub fn with_credentials(
        config: &StorageConfig,
        credentials: Arc<dyn CredentialProvider<Credential = AwsCredential>>,
        http: reqwest::Client,
    ) -> anyhow::Result<Self> {
        let base = base(
            config.endpoint.as_ref(),
            &config.bucket,
            &config.region,
            config.path_style,
        )?;
        Ok(Self {
            base,
            bucket: config.bucket.clone(),
            region: config.region.clone(),
            encryption: config.encryption.clone(),
            credentials,
            http,
        })
    }

    /// Where backups go.
    pub fn for_backups(config: &BackupConfig, http: reqwest::Client) -> anyhow::Result<Self> {
        Ok(Self {
            base: base(
                config.endpoint.as_ref(),
                &config.bucket,
                &config.region,
                config.path_style,
            )?,
            bucket: config.bucket.clone(),
            region: config.region.clone(),
            encryption: None,
            credentials: Arc::new(StaticCredentialProvider::new(AwsCredential {
                key_id: config.access_key.clone(),
                secret_key: config.secret_key.clone(),
                token: None,
            })),
            http,
        })
    }

    /// For content security policies.
    pub fn origin(&self) -> String {
        self.base.origin().ascii_serialization()
    }

    /// Returns a link that anyone can use until it expires.
    pub async fn link(
        &self,
        method: &Method,
        key: &str,
        version: &str,
        delivery: &Delivery<'_>,
        lifetime: Duration,
    ) -> anyhow::Result<Url> {
        ensure!(!version.is_empty(), "links need a version");
        let mut query = vec![
            ("versionId", version.to_owned()),
            ("response-content-type", delivery.media_type.to_owned()),
            ("response-cache-control", delivery.cache_control.to_owned()),
        ];
        if let Some(name) = delivery.file_name {
            query.push(("response-content-disposition", attachment(name)));
        }
        self.sign(method, key, query, &[], lifetime).await
    }

    /// Whether the credentials expire. Nobody tells when, but it is at least five minutes from now.
    pub async fn is_temporary(&self) -> anyhow::Result<bool> {
        Ok(self.credentials.get_credential().await?.token.is_some())
    }

    async fn sign(
        &self,
        method: &Method,
        key: &str,
        query: Vec<(&str, String)>,
        headers: &[(&str, &str)],
        lifetime: Duration,
    ) -> anyhow::Result<Url> {
        let credential = self
            .credentials
            .get_credential()
            .await
            .context("no S3 credentials")?;
        let mut url = self.base.clone();
        let path = format!("{}{}", url.path(), escape(key, true));
        url.set_path(&path);
        sign_url(
            &credential,
            &self.region,
            method,
            url,
            query,
            headers,
            lifetime,
            OffsetDateTime::now_utc(),
        )
    }

    /// Returns a form that anyone can use for a while, to add one object.
    pub async fn upload_form(&self, rules: &FormRules<'_>) -> anyhow::Result<UploadForm> {
        let credential = self
            .credentials
            .get_credential()
            .await
            .context("no S3 credentials")?;
        let mut action = self.base.clone();
        let path = action.path().trim_end_matches('/').to_owned();
        action.set_path(&path);
        Ok(UploadForm {
            action,
            fields: sign_form(
                &credential,
                &self.region,
                &self.bucket,
                self.encryption.as_deref(),
                rules,
                OffsetDateTime::now_utc(),
            )?,
        })
    }

    async fn send(
        &self,
        method: Method,
        key: &str,
        query: Vec<(&str, String)>,
        headers: &[(&str, &str)],
        body: Option<reqwest::Body>,
    ) -> anyhow::Result<Response> {
        let url = self.sign(&method, key, query, headers, OWN_REQUEST).await?;
        let mut request = self
            .http
            .request(method, url)
            .timeout(Duration::from_mins(15));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some(body) = body {
            request = request.body(body);
        }
        // Errors mention the address, which would let anyone repeat the request.
        request
            .send()
            .await
            .map_err(|error| anyhow!(error.without_url()).context("the bucket doesn't answer"))
    }

    /// Adds an object. Returns its version.
    pub async fn put(
        &self,
        key: &str,
        body: reqwest::Body,
        size: u64,
        media_type: &str,
        sha256: &[u8],
    ) -> anyhow::Result<String> {
        let digest = BASE64_STANDARD.encode(sha256);
        let size = size.to_string();
        let mut headers = vec![
            ("content-length", size.as_str()),
            ("content-type", media_type),
            ("x-amz-checksum-sha256", digest.as_str()),
        ];
        if let Some(encryption) = &self.encryption {
            headers.push(("x-amz-server-side-encryption", encryption));
        }
        let response = self
            .send(Method::PUT, key, vec![], &headers, Some(body))
            .await?;
        let response = succeeded(response, "add an object to").await?;
        version(response.headers())
    }

    /// The current version of an object, or the given one.
    pub async fn head(&self, key: &str, version: Option<&str>) -> anyhow::Result<Option<Object>> {
        let query = version.map(|version| ("versionId", version.to_owned()));
        let response = self
            .send(Method::HEAD, key, query.into_iter().collect(), &[], None)
            .await?;
        // A deleted version answers 405, and an invalid one 400.
        if matches!(
            response.status(),
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED | StatusCode::BAD_REQUEST
        ) {
            return Ok(None);
        }
        let response = succeeded(response, "look up an object in").await?;
        let headers = response.headers();
        let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
        Ok(Some(Object {
            key: key.to_owned(),
            version: self::version(headers)?,
            size: text("content-length")
                .and_then(|size| size.parse().ok())
                .context("no size")?,
            modified: text("last-modified")
                .and_then(|at| {
                    OffsetDateTime::parse(at, &time::format_description::well_known::Rfc2822).ok()
                })
                .unwrap_or(OffsetDateTime::UNIX_EPOCH),
            delete_marker: false,
        }))
    }

    /// Reads one version of an object.
    pub async fn get(
        &self,
        key: &str,
        version: &str,
    ) -> anyhow::Result<impl Stream<Item = anyhow::Result<Bytes>> + use<>> {
        let query = vec![("versionId", version.to_owned())];
        let response = self.send(Method::GET, key, query, &[], None).await?;
        if matches!(
            response.status(),
            StatusCode::NOT_FOUND | StatusCode::BAD_REQUEST
        ) {
            bail!(Missing);
        }
        let response = succeeded(response, "read an object from").await?;
        Ok(response
            .bytes_stream()
            .map(|chunk| Ok(chunk.map_err(reqwest::Error::without_url)?)))
    }

    /// Reads a small object at once.
    pub async fn read(&self, key: &str, version: &str, limit: u64) -> anyhow::Result<Vec<u8>> {
        let mut stream = Box::pin(self.get(key, version).await?);
        let mut content = Vec::new();
        while let Some(chunk) = stream.next().await {
            content.extend_from_slice(&chunk?);
            ensure!(
                u64::try_from(content.len()).is_ok_and(|length| length <= limit),
                "the object is larger than {limit} bytes"
            );
        }
        Ok(content)
    }

    /// Copies one version of an object within the bucket. Returns the copy's version.
    pub async fn copy(
        &self,
        from: &str,
        version: &str,
        to: &str,
        media_type: &str,
    ) -> anyhow::Result<String> {
        let source = format!(
            "/{}/{}?versionId={}",
            self.bucket,
            escape(from, true),
            escape(version, false)
        );
        let mut headers = vec![
            ("content-type", media_type),
            ("x-amz-copy-source", source.as_str()),
            ("x-amz-metadata-directive", "REPLACE"),
        ];
        if let Some(encryption) = &self.encryption {
            headers.push(("x-amz-server-side-encryption", encryption));
        }
        let response = self.send(Method::PUT, to, vec![], &headers, None).await?;
        let response = succeeded(response, "copy an object in").await?;
        let version = self::version(response.headers())?;
        // This can report a failure after it has started to answer with 200.
        let body = response.text().await.map_err(reqwest::Error::without_url)?;
        ensure!(
            !body.contains("<Error>"),
            "the bucket failed to copy an object"
        );
        Ok(version)
    }

    /// Deletes one version for good. It's no error if it is already gone.
    pub async fn delete(&self, key: &str, version: &str) -> anyhow::Result<()> {
        ensure!(!version.is_empty(), "only versions can be deleted for good");
        let response = self
            .send(
                Method::DELETE,
                key,
                vec![("versionId", version.to_owned())],
                &[],
                None,
            )
            .await?;
        if response.status() != StatusCode::NOT_FOUND {
            succeeded(response, "delete an object from").await?;
        }
        Ok(())
    }

    /// Every version of the objects whose keys start with `prefix`, a thousand at a time.
    pub async fn versions(&self, prefix: &str) -> anyhow::Result<Vec<Object>> {
        #[derive(Default, Deserialize)]
        #[serde(rename_all = "PascalCase", default)]
        struct Page {
            is_truncated: bool,
            next_key_marker: String,
            next_version_id_marker: String,
            version: Vec<Entry>,
            delete_marker: Vec<Entry>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Entry {
            key: String,
            version_id: String,
            last_modified: String,
            #[serde(default)]
            size: u64,
        }
        let (mut all, mut after) = (Vec::new(), None::<(String, String)>);
        loop {
            let mut query = vec![("versions", String::new()), ("prefix", prefix.to_owned())];
            if let Some((key, version)) = &after {
                query.push(("key-marker", key.clone()));
                query.push(("version-id-marker", version.clone()));
            }
            let response = self.send(Method::GET, "", query, &[], None).await?;
            let response = succeeded(response, "list").await?;
            let text = response.text().await.map_err(reqwest::Error::without_url)?;
            let page: Page =
                quick_xml::de::from_str(&text).context("the bucket's list can't be read")?;
            let entries = page.version.into_iter().map(|entry| (entry, false));
            for (entry, delete_marker) in
                entries.chain(page.delete_marker.into_iter().map(|entry| (entry, true)))
            {
                all.push(Object {
                    modified: OffsetDateTime::parse(&entry.last_modified, &Rfc3339)?,
                    key: entry.key,
                    version: entry.version_id,
                    size: entry.size,
                    delete_marker,
                });
            }
            if !page.is_truncated {
                return Ok(all);
            }
            let next = (page.next_key_marker, page.next_version_id_marker);
            ensure!(
                after.as_ref() != Some(&next),
                "the bucket's list doesn't end"
            );
            after = Some(next);
        }
    }

    /// Ends uploads in parts that were started before `before` and never finished.
    pub async fn abort_old_uploads(&self, before: OffsetDateTime) -> anyhow::Result<usize> {
        #[derive(Default, Deserialize)]
        #[serde(rename_all = "PascalCase", default)]
        struct Page {
            upload: Vec<Upload>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        #[expect(clippy::struct_field_names, reason = "named as in the protocol")]
        struct Upload {
            key: String,
            upload_id: String,
            initiated: String,
        }
        let response = self
            .send(Method::GET, "", vec![("uploads", String::new())], &[], None)
            .await?;
        let response = succeeded(response, "list uploads to").await?;
        let text = response.text().await.map_err(reqwest::Error::without_url)?;
        let page: Page =
            quick_xml::de::from_str(&text).context("the list of uploads can't be read")?;
        let mut aborted = 0;
        for upload in page.upload {
            if OffsetDateTime::parse(&upload.initiated, &Rfc3339)? < before {
                let query = vec![("uploadId", upload.upload_id)];
                succeeded(
                    self.send(Method::DELETE, &upload.key, query, &[], None)
                        .await?,
                    "clean up",
                )
                .await?;
                aborted += 1;
            }
        }
        Ok(aborted)
    }

    /// Whether the bucket keeps earlier versions. Without them, links could lead to another file.
    pub async fn is_versioned(&self) -> anyhow::Result<bool> {
        let response = self
            .send(
                Method::GET,
                "",
                vec![("versioning", String::new())],
                &[],
                None,
            )
            .await?;
        let text = succeeded(response, "ask for the settings of")
            .await?
            .text()
            .await?;
        Ok(text.contains("<Status>Enabled</Status>"))
    }

    /// Whether anyone can read an object without a signature.
    pub async fn is_public(&self, key: &str) -> anyhow::Result<bool> {
        let mut url = self.base.clone();
        url.set_path(&format!("{}{}", self.base.path(), escape(key, true)));
        let response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(reqwest::Error::without_url)?;
        Ok(response.status().is_success())
    }
}

/// The object isn't in the bucket any more.
#[derive(Debug, thiserror::Error)]
#[error("the object is missing")]
pub struct Missing;

fn base(
    endpoint: Option<&Url>,
    bucket: &str,
    region: &str,
    path_style: bool,
) -> anyhow::Result<Url> {
    let mut url = match endpoint {
        Some(url) => url.clone(),
        None => format!("https://s3.{region}.amazonaws.com").parse()?,
    };
    if path_style {
        let path = format!("{}/{bucket}/", url.path().trim_end_matches('/'));
        url.set_path(&path);
    } else {
        let host = format!(
            "{bucket}.{}",
            url.host_str().context("the S3 address has no host")?
        );
        url.set_host(Some(&host))?;
    }
    Ok(url)
}

/// Turns a refusal into an error that is safe to log.
async fn succeeded(response: Response, action: &str) -> anyhow::Result<Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let body = response.text().await.unwrap_or_default();
    let code = body
        .split_once("<Code>")
        .and_then(|(_, rest)| rest.split_once("</Code>"));
    let code = code.map_or("no reason given", |(code, _)| code);
    bail!("failed to {action} the bucket: {status}, {code}")
}

fn version(headers: &HeaderMap) -> anyhow::Result<String> {
    let version = headers
        .get("x-amz-version-id")
        .and_then(|value| value.to_str().ok());
    let version = version.filter(|version| *version != "null");
    Ok(version
        .context("the bucket has no versions, so turn versioning on")?
        .to_owned())
}

/// Tells browsers to save a file under this name.
fn attachment(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " .-_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!(
        "attachment; filename=\"{plain}\"; filename*=UTF-8''{}",
        escape(name, false)
    )
}

/// Escapes text the way that signatures need it.
fn escape(text: &str, keep_slashes: bool) -> String {
    let mut escaped = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                escaped.push(char::from(byte));
            }
            b'/' if keep_slashes => escaped.push('/'),
            _ => {
                let _ = write!(escaped, "%{byte:02X}");
            }
        }
    }
    escaped
}

/// Signs a request in its address,
/// <https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-query-string-auth.html>.
#[expect(
    clippy::too_many_arguments,
    reason = "the signature covers all of them"
)]
fn sign_url(
    credential: &AwsCredential,
    region: &str,
    method: &Method,
    mut url: Url,
    query: Vec<(&str, String)>,
    headers: &[(&str, &str)],
    lifetime: Duration,
    now: OffsetDateTime,
) -> anyhow::Result<Url> {
    let (date, time) = dates(now)?;
    let host = url.host_str().context("the S3 address has no host")?;
    let host = url
        .port()
        .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"));
    // Content-Length isn't signed, because proxies may change it. The checksum is.
    let mut signed: Vec<(&str, &str)> = headers
        .iter()
        .copied()
        .filter(|(name, _)| *name != "content-length")
        .collect();
    signed.push(("host", &host));
    signed.sort_unstable();
    let names: Vec<&str> = signed.iter().map(|(name, _)| *name).collect();
    let names = names.join(";");

    let mut query = query;
    query.extend([
        ("X-Amz-Algorithm", "AWS4-HMAC-SHA256".to_owned()),
        (
            "X-Amz-Credential",
            format!("{}/{date}/{region}/s3/aws4_request", credential.key_id),
        ),
        ("X-Amz-Date", time.clone()),
        ("X-Amz-Expires", lifetime.as_secs().to_string()),
        ("X-Amz-SignedHeaders", names.clone()),
    ]);
    if let Some(token) = &credential.token {
        query.push(("X-Amz-Security-Token", token.clone()));
    }
    let mut query: Vec<String> = query
        .into_iter()
        .map(|(name, value)| format!("{}={}", escape(name, false), escape(&value, false)))
        .collect();
    query.sort_unstable();
    let query = query.join("&");

    let mut request = format!("{method}\n{}\n{query}\n", url.path());
    for (name, value) in &signed {
        let _ = writeln!(request, "{name}:{}", value.trim());
    }
    let _ = write!(request, "\n{names}\nUNSIGNED-PAYLOAD");
    let scope = format!("{date}/{region}/s3/aws4_request");
    let message = format!(
        "AWS4-HMAC-SHA256\n{time}\n{scope}\n{}",
        hex(&Sha256::digest(request))
    );
    let signature = signature(credential, region, &date, &message)?;
    url.set_query(Some(&format!("{query}&X-Amz-Signature={signature}")));
    Ok(url)
}

fn sign_form(
    credential: &AwsCredential,
    region: &str,
    bucket: &str,
    encryption: Option<&str>,
    rules: &FormRules<'_>,
    now: OffsetDateTime,
) -> anyhow::Result<Vec<(&'static str, String)>> {
    let (date, time) = dates(now)?;
    let mut fields = vec![
        ("key", rules.key.to_owned()),
        ("Content-Type", rules.media_type.to_owned()),
    ];
    match rules.redirect {
        Some(url) => fields.push(("success_action_redirect", url.to_string())),
        None => fields.push(("success_action_status", "201".to_owned())),
    }
    if let Some(encryption) = encryption {
        fields.push(("x-amz-server-side-encryption", encryption.to_owned()));
    }
    fields.extend([
        ("x-amz-algorithm", "AWS4-HMAC-SHA256".to_owned()),
        (
            "x-amz-credential",
            format!("{}/{date}/{region}/s3/aws4_request", credential.key_id),
        ),
        ("x-amz-date", time),
    ]);
    if let Some(token) = &credential.token {
        fields.push(("x-amz-security-token", token.clone()));
    }
    let mut conditions = vec![
        json!({ "bucket": bucket }),
        json!(["content-length-range", rules.min_size, rules.max_size]),
    ];
    conditions.extend(fields.iter().map(|(name, value)| json!({ *name: value })));
    let expiration = (now + rules.lifetime)
        .replace_nanosecond(0)?
        .format(&Rfc3339)?;
    let policy = json!({ "expiration": expiration, "conditions": conditions });
    let policy = BASE64_STANDARD.encode(policy.to_string());
    let signature = signature(credential, region, &date, &policy)?;
    fields.push(("policy", policy));
    fields.push(("x-amz-signature", signature));
    Ok(fields)
}

fn dates(now: OffsetDateTime) -> anyhow::Result<(String, String)> {
    let date = now.format(format_description!("[year][month][day]"))?;
    let time = now.format(format_description!(
        "[year][month][day]T[hour][minute][second]Z"
    ))?;
    Ok((date, time))
}

fn signature(
    credential: &AwsCredential,
    region: &str,
    date: &str,
    message: &str,
) -> anyhow::Result<String> {
    let mut key = format!("AWS4{}", credential.secret_key).into_bytes();
    for part in [date, region, "s3", "aws4_request", message] {
        let mut mac = Hmac::<Sha256>::new_from_slice(&key)?;
        mac.update(part.as_bytes());
        key = mac.finalize().into_bytes().to_vec();
    }
    Ok(hex(&key))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use time::macros::datetime;

    use super::*;

    fn credential(token: Option<&str>) -> AwsCredential {
        AwsCredential {
            key_id: "AKIAIOSFODNN7EXAMPLE".to_owned(),
            secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_owned(),
            token: token.map(str::to_owned),
        }
    }

    /// The example in Amazon's documentation.
    #[test]
    fn links_are_signed() {
        let url = sign_url(
            &credential(None),
            "us-east-1",
            &Method::GET,
            "https://examplebucket.s3.amazonaws.com/test.txt"
                .parse()
                .unwrap(),
            vec![],
            &[],
            Duration::from_hours(24),
            datetime!(2013-05-24 00:00 UTC),
        )
        .unwrap();
        let expected =
            "X-Amz-Signature=aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404";
        assert!(url.as_str().ends_with(expected), "{url}");
    }

    #[test]
    fn forms_are_signed() {
        let redirect = "https://library.test/uploads/1".parse().unwrap();
        let rules = FormRules {
            key: "quarantine/a/b",
            media_type: "application/pdf",
            min_size: 1,
            max_size: 100,
            redirect: Some(&redirect),
            lifetime: Duration::from_secs(3600),
        };
        let now = datetime!(2026-01-02 03:04:05.6 UTC);
        let fields = sign_form(
            &credential(Some("temporary")),
            "eu-west-1",
            "books",
            Some("AES256"),
            &rules,
            now,
        )
        .unwrap();
        let fields: HashMap<_, _> = fields.into_iter().collect();
        let policy = BASE64_STANDARD.decode(&fields["policy"]).unwrap();
        let policy: serde_json::Value = serde_json::from_slice(&policy).unwrap();
        assert_eq!(policy["expiration"], "2026-01-02T04:04:05Z");
        for condition in [
            json!({"bucket": "books"}),
            json!(["content-length-range", 1, 100]),
            json!({"key": "quarantine/a/b"}),
            json!({"Content-Type": "application/pdf"}),
            json!({"success_action_redirect": "https://library.test/uploads/1"}),
            json!({"x-amz-server-side-encryption": "AES256"}),
            json!({"x-amz-security-token": "temporary"}),
        ] {
            assert!(
                policy["conditions"]
                    .as_array()
                    .unwrap()
                    .contains(&condition),
                "{condition}"
            );
        }
        assert_eq!(fields["x-amz-signature"].len(), 64);
    }

    /// Checked with botocore, for the same policy.
    #[test]
    fn signatures_match_other_implementations() {
        let conditions = json!([
            { "bucket": "books" },
            ["starts-with", "$key", "a/b/"],
            ["content-length-range", 1, 5_368_709_120_u64],
            { "success_action_redirect": "https://library.test/files/uploaded" },
            { "x-amz-algorithm": "AWS4-HMAC-SHA256" },
            { "x-amz-credential": "AKIAIOSFODNN7EXAMPLE/20260102/eu-west-1/s3/aws4_request" },
            { "x-amz-date": "20260102T030405Z" },
            { "x-amz-security-token": "temporary" },
        ]);
        let policy = json!({ "expiration": "2026-01-02T04:04:05Z", "conditions": conditions });
        let policy = BASE64_STANDARD.encode(policy.to_string());
        assert_eq!(
            signature(&credential(None), "eu-west-1", "20260102", &policy).unwrap(),
            "52e117ab50c0c89532b78dde4b54bf660cca2682c5e8ca684141d45d96de0446"
        );
    }

    #[test]
    fn buckets_can_be_in_the_host_or_path() {
        let endpoint: Url = "https://s3.example:9000".parse().unwrap();
        let address = |endpoint, path| {
            base(endpoint, "books", "eu-west-1", path)
                .unwrap()
                .to_string()
        };
        assert_eq!(
            address(Some(&endpoint), true),
            "https://s3.example:9000/books/"
        );
        assert_eq!(
            address(Some(&endpoint), false),
            "https://books.s3.example:9000/"
        );
        assert_eq!(
            address(None, false),
            "https://books.s3.eu-west-1.amazonaws.com/"
        );
    }

    #[test]
    fn names_are_safe_in_headers() {
        assert_eq!(
            attachment("Éa \"b\"\r\n.epub"),
            "attachment; filename=\"_a _b___.epub\"; filename*=UTF-8''%C3%89a%20%22b%22%0D%0A.epub"
        );
    }
}
