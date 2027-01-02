//! A small S3 in this process. It checks signatures, forms and checksums, and keeps every version, so
//! that mistakes show up as they would with the real thing.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
    time::Duration,
};

use app::{
    AppState,
    config::{BackupConfig, StorageConfig},
    s3::{S3, UploadForm},
};
use axum::{
    Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, FromRequest, Multipart, Request, State},
    http::{HeaderMap, Method, Response, StatusCode, Uri},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use hmac::{Hmac, KeyInit, Mac};
use object_store::{StaticCredentialProvider, aws::AwsCredential};
use serde_json::Value;
use sha2::{Digest, Sha256};
use time::{OffsetDateTime, format_description::well_known::Rfc3339, macros::format_description};
use url::Url;

const KEY: &str = "test-key";
const SECRET: &str = "test-secret";

#[derive(Debug, Clone)]
pub struct Version {
    pub id: String,
    pub content: Bytes,
    pub media_type: String,
    pub modified: OffsetDateTime,
}

#[derive(Default)]
struct Store {
    objects: BTreeMap<String, Vec<Version>>,
    count: usize,
    /// Requests, such as `GET books/key`
    log: Vec<String>,
    down: bool,
}

#[derive(Clone)]
pub struct Bucket {
    store: Arc<Mutex<Store>>,
    pub url: Url,
}

impl Bucket {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap())
            .parse()
            .unwrap();
        let bucket = Self {
            store: Arc::default(),
            url,
        };
        let app = Router::new()
            .fallback(answer)
            .layer(DefaultBodyLimit::disable())
            .with_state(bucket.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        bucket
    }

    pub fn storage(&self) -> StorageConfig {
        StorageConfig {
            bucket: "books".to_owned(),
            endpoint: Some(self.url.clone()),
            region: "eu-west-1".to_owned(),
            path_style: true,
            encryption: Some("AES256".to_owned()),
            download_link: Duration::from_secs(300),
            upload_form: Duration::from_mins(15),
            max_book: 10_000_000,
            key_files: None,
            max_cover: 1_000_000,
        }
    }

    pub fn backup(&self) -> BackupConfig {
        BackupConfig {
            bucket: "backups".to_owned(),
            endpoint: Some(self.url.clone()),
            region: "eu-west-1".to_owned(),
            path_style: true,
            access_key: KEY.to_owned(),
            secret_key: SECRET.to_owned(),
            key: [9; 32],
            keep_days: 30,
        }
    }

    /// Lets the app use this, without credentials from the environment.
    pub fn attach(&self, state: &mut AppState) {
        let credential = AwsCredential {
            key_id: KEY.to_owned(),
            secret_key: SECRET.to_owned(),
            token: None,
        };
        let credentials = Arc::new(StaticCredentialProvider::new(credential));
        state.s3 =
            Some(S3::with_credentials(&self.storage(), credentials, state.http.clone()).unwrap());
    }

    /// The keys with their current content, such as `books/objects/a/b`
    pub fn keys(&self, prefix: &str) -> Vec<String> {
        let store = self.store.lock().unwrap();
        store
            .objects
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect()
    }

    pub fn versions(&self, key: &str) -> Vec<Version> {
        self.store
            .lock()
            .unwrap()
            .objects
            .get(key)
            .cloned()
            .unwrap_or_default()
    }

    /// Changes things behind the app's back.
    pub fn change(&self, change: impl FnOnce(&mut BTreeMap<String, Vec<Version>>)) {
        change(&mut self.store.lock().unwrap().objects);
    }

    pub fn set_down(&self, down: bool) {
        self.store.lock().unwrap().down = down;
    }

    pub fn log(&self) -> Vec<String> {
        self.store.lock().unwrap().log.clone()
    }

    /// Sends a form like a browser. Returns the status and where it leads.
    pub async fn send(form: &UploadForm, content: &[u8]) -> (StatusCode, Option<String>) {
        Self::send_fields(
            form.action.as_str(),
            &form
                .fields
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect::<Vec<_>>(),
            content,
        )
        .await
    }

    pub async fn send_fields(
        action: &str,
        fields: &[(String, String)],
        content: &[u8],
    ) -> (StatusCode, Option<String>) {
        let mut body = Vec::new();
        for (name, value) in fields {
            body.extend(
                format!(
                    "--x\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                )
                .bytes(),
            );
        }
        body.extend(b"--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a\"\r\nContent-Type: application/octet-stream\r\n\r\n");
        body.extend(content);
        body.extend(b"\r\n--x--\r\n");
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let response = client
            .post(action)
            .header("content-type", "multipart/form-data; boundary=x")
            .body(body)
            .send()
            .await
            .unwrap();
        let location = response
            .headers()
            .get("location")
            .map(|location| location.to_str().unwrap().to_owned());
        (response.status(), location)
    }
}

fn sign(date: &str, region: &str, message: &str) -> String {
    let mut key = format!("AWS4{SECRET}").into_bytes();
    for part in [date, region, "s3", "aws4_request", message] {
        let mut mac = Hmac::<Sha256>::new_from_slice(&key).unwrap();
        mac.update(part.as_bytes());
        key = mac.finalize().into_bytes().to_vec();
    }
    key.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn error(status: u16, code: &str) -> Response<Body> {
    Response::builder()
        .status(status)
        .body(format!("<Error><Code>{code}</Code></Error>").into())
        .unwrap()
}

/// Calculates the signature of an address again.
fn is_signed(
    method: &Method,
    uri: &Uri,
    headers: &HeaderMap,
) -> Result<HashMap<String, String>, &'static str> {
    let raw = uri.query().unwrap_or("");
    let query: HashMap<String, String> =
        url::form_urlencoded::parse(raw.replace('+', "%2B").as_bytes())
            .into_owned()
            .collect();
    let get = |name: &str| query.get(name).map(String::as_str).ok_or("AccessDenied");
    let credential: Vec<&str> = get("X-Amz-Credential")?.split('/').collect();
    let [KEY, date, region, "s3", "aws4_request"] = credential[..] else {
        return Err("InvalidAccessKeyId");
    };
    let at = time::PrimitiveDateTime::parse(
        get("X-Amz-Date")?,
        format_description!("[year][month][day]T[hour][minute][second]Z"),
    )
    .map_err(|_error| "Malformed")?;
    let lifetime = get("X-Amz-Expires")?
        .parse()
        .map_err(|_error| "Malformed")?;
    if at.assume_utc() + time::Duration::seconds(lifetime) < OffsetDateTime::now_utc() {
        return Err("AccessDenied");
    }
    let mut pairs: Vec<&str> = raw
        .split('&')
        .filter(|pair| !pair.starts_with("X-Amz-Signature="))
        .collect();
    pairs.sort_unstable();
    let names = get("X-Amz-SignedHeaders")?;
    let mut request = format!("{method}\n{}\n{}\n", uri.path(), pairs.join("&"));
    for name in names.split(';') {
        let value = headers
            .get(name)
            .ok_or("SignatureDoesNotMatch")?
            .to_str()
            .unwrap();
        request.push_str(&format!("{name}:{}\n", value.trim()));
    }
    // Every header with a meaning to S3 has to be signed.
    if headers.keys().any(|name| {
        name.as_str().starts_with("x-amz-")
            && !names.split(';').any(|signed| signed == name.as_str())
    }) {
        return Err("AccessDenied");
    }
    request.push_str(&format!("\n{names}\nUNSIGNED-PAYLOAD"));
    let digest: String = Sha256::digest(&request)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let message = format!(
        "AWS4-HMAC-SHA256\n{}\n{date}/{region}/s3/aws4_request\n{digest}",
        get("X-Amz-Date")?
    );
    if sign(date, region, &message) != get("X-Amz-Signature")? {
        return Err("SignatureDoesNotMatch");
    }
    Ok(query)
}

async fn answer(State(bucket): State<Bucket>, request: Request) -> Response<Body> {
    let (method, uri, headers) = (
        request.method().clone(),
        request.uri().clone(),
        request.headers().clone(),
    );
    let path = percent_encoding::percent_decode_str(uri.path().trim_start_matches('/'))
        .decode_utf8()
        .unwrap()
        .into_owned();
    {
        let mut store = bucket.store.lock().unwrap();
        store.log.push(format!("{method} {path}"));
        if store.down {
            return error(503, "SlowDown");
        }
    }
    if method == Method::POST {
        return form(&bucket, &path, request).await;
    }
    let query = match is_signed(&method, &uri, &headers) {
        Ok(query) => query,
        Err(code) => return error(403, code),
    };
    let header = |name: &str| {
        headers
            .get(name)
            .map(|value| value.to_str().unwrap().to_owned())
    };
    let body = axum::body::to_bytes(request.into_body(), usize::MAX)
        .await
        .unwrap();
    let mut store = bucket.store.lock().unwrap();
    let wanted = query.get("versionId");
    let (name, key) = path.split_once('/').unwrap_or((&path, ""));
    if key.is_empty() {
        return list(&store, name, &query);
    }
    let found = store.objects.get(&path).and_then(|versions| match wanted {
        Some(id) => versions.iter().find(|version| version.id == *id),
        None => versions.last(),
    });
    match method {
        Method::GET | Method::HEAD => {
            let Some(version) = found else {
                return error(404, "NoSuchKey");
            };
            let mut response = Response::builder()
                .header("x-amz-version-id", &version.id)
                .header("content-length", version.content.len())
                .header("accept-ranges", "bytes")
                .header(
                    "content-type",
                    query
                        .get("response-content-type")
                        .unwrap_or(&version.media_type),
                );
            for (parameter, name) in [
                ("response-cache-control", "cache-control"),
                ("response-content-disposition", "content-disposition"),
            ] {
                if let Some(value) = query.get(parameter) {
                    response = response.header(name, value);
                }
            }
            response
                .body(if method == Method::HEAD {
                    Body::empty()
                } else {
                    version.content.clone().into()
                })
                .unwrap()
        }
        Method::PUT => {
            let content = if let Some(source) = header("x-amz-copy-source") {
                let source = percent_encoding::percent_decode_str(source.trim_start_matches('/'))
                    .decode_utf8()
                    .unwrap()
                    .into_owned();
                let (from, id) = source.split_once("?versionId=").unwrap();
                let source = store
                    .objects
                    .get(from)
                    .and_then(|versions| versions.iter().find(|version| version.id == id));
                let Some(source) = source else {
                    return error(404, "NoSuchKey");
                };
                source.content.clone()
            } else {
                let digest = BASE64_STANDARD.encode(Sha256::digest(&body));
                if header("x-amz-checksum-sha256").as_deref() != Some(&digest) {
                    return error(400, "BadDigest");
                }
                body
            };
            let id = add(
                &mut store,
                &path,
                content,
                header("content-type").unwrap_or_default(),
            );
            Response::builder()
                .header("x-amz-version-id", id)
                .body(Body::from("<CopyObjectResult/>"))
                .unwrap()
        }
        Method::DELETE => {
            let id = wanted.expect("only versions may be deleted").clone();
            if let Some(versions) = store.objects.get_mut(&path) {
                versions.retain(|version| version.id != id);
            }
            store.objects.retain(|_, versions| !versions.is_empty());
            Response::builder().status(204).body(Body::empty()).unwrap()
        }
        _ => error(405, "MethodNotAllowed"),
    }
}

fn add(store: &mut Store, path: &str, content: Bytes, media_type: String) -> String {
    store.count += 1;
    let id = format!("v{}", store.count);
    let version = Version {
        id: id.clone(),
        content,
        media_type,
        modified: OffsetDateTime::now_utc(),
    };
    store
        .objects
        .entry(path.to_owned())
        .or_default()
        .push(version);
    id
}

fn list(store: &Store, bucket: &str, query: &HashMap<String, String>) -> Response<Body> {
    if query.contains_key("versioning") {
        return Response::new(
            "<VersioningConfiguration><Status>Enabled</Status></VersioningConfiguration>".into(),
        );
    }
    if query.contains_key("uploads") {
        return Response::new("<ListMultipartUploadsResult></ListMultipartUploadsResult>".into());
    }
    // Small pages, so that going on with the next one is tried too.
    const PAGE: usize = 2;
    let prefix = format!("{bucket}/{}", query["prefix"]);
    let mut all = Vec::new();
    for (key, versions) in store
        .objects
        .iter()
        .filter(|(key, _)| key.starts_with(&prefix))
    {
        for version in versions {
            all.push((key.strip_prefix(&format!("{bucket}/")).unwrap(), version));
        }
    }
    let start = match (query.get("key-marker"), query.get("version-id-marker")) {
        (Some(key), Some(id)) => {
            all.iter()
                .position(|(other, version)| other == key && version.id == *id)
                .unwrap()
                + 1
        }
        _ => 0,
    };
    let mut xml = String::from("<ListVersionsResult>");
    let page = &all[start..all.len().min(start + PAGE)];
    for (key, version) in page {
        let at = version.modified.format(&Rfc3339).unwrap();
        xml.push_str(&format!("<Version><Key>{key}</Key><VersionId>{}</VersionId><LastModified>{at}</LastModified><Size>{}</Size></Version>", version.id, version.content.len()));
    }
    if start + page.len() < all.len() {
        let (key, version) = page.last().unwrap();
        xml.push_str(&format!("<IsTruncated>true</IsTruncated><NextKeyMarker>{key}</NextKeyMarker><NextVersionIdMarker>{}</NextVersionIdMarker>", version.id));
    } else {
        xml.push_str("<IsTruncated>false</IsTruncated>");
    }
    Response::new(format!("{xml}</ListVersionsResult>").into())
}

/// Checks a form against the rules that it carries, like the real service.
async fn form(bucket: &Bucket, name: &str, request: Request) -> Response<Body> {
    let mut fields = HashMap::new();
    let mut form = Multipart::from_request(request, &()).await.unwrap();
    let mut content = None;
    while let Some(field) = form.next_field().await.unwrap() {
        let name = field.name().unwrap().to_lowercase();
        if name == "file" {
            // Later fields are ignored.
            content = Some(field.bytes().await.unwrap());
            break;
        }
        fields.insert(name, field.text().await.unwrap());
    }
    let Some(content) = content else {
        return error(400, "MalformedPOSTRequest");
    };
    let (Some(policy), Some(signature)) =
        (fields.remove("policy"), fields.remove("x-amz-signature"))
    else {
        return error(403, "AccessDenied");
    };
    let credential = fields["x-amz-credential"].clone();
    let parts: Vec<&str> = credential.split('/').collect();
    if sign(parts[1], parts[2], &policy) != signature {
        return error(403, "SignatureDoesNotMatch");
    }
    let policy: Value = serde_json::from_slice(&BASE64_STANDARD.decode(policy).unwrap()).unwrap();
    if OffsetDateTime::parse(policy["expiration"].as_str().unwrap(), &Rfc3339).unwrap()
        < OffsetDateTime::now_utc()
    {
        return error(403, "AccessDenied");
    }
    let mut covered = Vec::new();
    for condition in policy["conditions"].as_array().unwrap() {
        if let Some(rule) = condition.as_object() {
            let (field, value) = rule.iter().next().unwrap();
            let sent = if field == "bucket" {
                name
            } else {
                fields.get(&field.to_lowercase()).map_or("", String::as_str)
            };
            if value != sent {
                return error(403, "AccessDenied");
            }
            covered.push(field.to_lowercase());
        } else {
            let (low, high) = (
                condition[1].as_u64().unwrap(),
                condition[2].as_u64().unwrap(),
            );
            let size = content.len() as u64;
            if size < low || size > high {
                return error(
                    400,
                    if size < low {
                        "EntityTooSmall"
                    } else {
                        "EntityTooLarge"
                    },
                );
            }
        }
    }
    if fields.keys().any(|field| !covered.contains(field)) {
        return error(403, "AccessDenied");
    }
    let id = add(
        &mut bucket.store.lock().unwrap(),
        &format!("{name}/{}", fields["key"]),
        content,
        fields["content-type"].clone(),
    );
    let response = Response::builder().header("x-amz-version-id", id);
    match fields.get("success_action_redirect") {
        Some(url) => response.status(303).header(
            "location",
            format!("{url}?bucket={name}&key={}&etag=x", fields["key"]),
        ),
        None => response.status(201),
    }
    .body(Body::empty())
    .unwrap()
}
