//! Catalogues on the internet that can describe a publication.

use std::time::Duration;

use anyhow::{Context, bail, ensure};
use diesel::{prelude::*, sql_query, sql_types};
use diesel_async::RunQueryDsl;
use futures_util::future::BoxFuture;
use reqwest::header::LOCATION;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::{
    AppState,
    catalogue::{
        Candidate, Contributor, Identifier, Record, Subject, marc,
        record::{clean, normalize_isbn, normalize_lccn, tidy_date},
    },
    covers,
    oidc::read_limited,
};

const MAX_RESPONSE: usize = 4 * 1024 * 1024;
/// How many matches to ask each source for.
const MAX_MATCHES: usize = 5;
const MAX_REDIRECTS: usize = 5;

/// What to look for. Numbers are in the form that `normalize_isbn` and `normalize_lccn` return.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "by", content = "value")]
pub enum Query {
    Isbn(String),
    Lccn(String),
    Title(String),
}

impl Query {
    /// Checks what someone typed. The error is written for them.
    pub fn new(by: &str, text: &str) -> Result<Self, String> {
        let text = clean(text, false);
        match by {
            "isbn" => normalize_isbn(&text)
                .map(Self::Isbn)
                .ok_or_else(|| format!("“{text}” is not a valid ISBN.")),
            "lccn" => normalize_lccn(&text)
                .map(Self::Lccn)
                .ok_or_else(|| format!("“{text}” is not a valid LCCN.")),
            _ if text.is_empty() => Err("Enter a title.".to_owned()),
            _ => Ok(Self::Title(text)),
        }
    }

    /// Identifies the query in the cache.
    pub fn key(&self) -> String {
        match self {
            Self::Isbn(value) => format!("isbn:{value}"),
            Self::Lccn(value) => format!("lccn:{value}"),
            Self::Title(value) => format!("title:{}", value.to_lowercase()),
        }
    }
}

pub trait MetadataSource: Send + Sync {
    /// A short name, for the `sources` columns
    fn id(&self) -> &'static str;

    /// The shortest time between requests that the source allows
    fn interval(&self) -> Duration;

    fn search<'a>(
        &'a self,
        state: &'a AppState,
        query: &'a Query,
    ) -> BoxFuture<'a, anyhow::Result<Vec<Candidate>>>;

    /// Where to find a picture of the cover, for a candidate from this source
    fn cover(&self, _candidate: &Candidate) -> Option<Url> {
        None
    }
}

/// The name of a source, for people.
pub fn label(id: &str) -> &str {
    match id {
        "loc" => "Library of Congress",
        "openlibrary" => "Open Library",
        "marcxml" => "MARCXML import",
        "file" => "The file",
        "manual" => "Entered by hand",
        _ => id,
    }
}

/// Waits for this source's turn, which all instances of the app share, then fetches a page.
async fn fetch(state: &AppState, source: &dyn MetadataSource, url: Url) -> anyhow::Result<String> {
    #[derive(QueryableByName)]
    struct Turn {
        #[diesel(sql_type = sql_types::Double)]
        wait: f64,
    }
    let turn: Turn = {
        let mut conn = state.db.get().await?;
        sql_query(
            "INSERT INTO source_limits AS s (source, next_at)
            VALUES ($1, clock_timestamp() + make_interval(secs => $2))
            ON CONFLICT (source) DO UPDATE SET
                next_at = greatest(s.next_at, clock_timestamp()) + make_interval(secs => $2)
            RETURNING extract(epoch FROM next_at - clock_timestamp())::float8 - $2 AS wait",
        )
        .bind::<sql_types::Text, _>(source.id())
        .bind::<sql_types::Double, _>(source.interval().as_secs_f64())
        .get_result(&mut conn)
        .await?
    };
    tokio::time::sleep(Duration::try_from_secs_f64(turn.wait).unwrap_or_default()).await;

    let response = state.http.get(url).send().await?;
    let status = response.status();
    ensure!(status.is_success(), "the server answered with {status}");
    let body = read_limited(response, MAX_RESPONSE).await?;
    String::from_utf8(body).context("the answer isn't UTF-8")
}

/// Downloads a picture from an address that a source gave.
pub async fn download(state: &AppState, mut url: Url) -> anyhow::Result<Vec<u8>> {
    for _ in 0..=MAX_REDIRECTS {
        let response = state.http.get(url.clone()).send().await?;
        let status = response.status();
        if status.is_redirection() {
            let location = response.headers().get(LOCATION);
            let location = location.context("a redirect leads nowhere")?.to_str()?;
            let next = url.join(location)?;
            ensure!(may_follow(&url, &next), "a redirect leads to another site");
            url = next;
            continue;
        }
        ensure!(status.is_success(), "the server answered with {status}");
        return read_limited(response, covers::MAX_FILE).await;
    }
    bail!("there are too many redirects")
}

/// Open Library keeps its covers at the Internet Archive. Nothing else is followed, so that nobody
/// can make the app send requests inside its own network.
fn may_follow(from: &Url, to: &Url) -> bool {
    let archive = to
        .domain()
        .is_some_and(|domain| domain == "archive.org" || domain.ends_with(".archive.org"));
    from.origin() == to.origin() || (archive && to.scheme() == "https")
}

/// The Library of Congress catalogue, over SRU, <https://www.loc.gov/standards/sru/>.
pub struct Library {
    pub url: Url,
    pub interval: Duration,
}

impl Library {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            url: "https://lx2.loc.gov/sru/lcdb".parse()?,
            // It allows 30 requests for MARCXML a minute, and blocks clients for an hour after that.
            interval: Duration::from_secs(2),
        })
    }

    fn request(&self, query: &Query) -> Url {
        let query = match query {
            Query::Isbn(isbn) => format!("bath.isbn={isbn}"),
            Query::Lccn(lccn) => format!("bath.lccn={lccn}"),
            Query::Title(title) => {
                let title = title.replace('\\', "\\\\").replace('"', "\\\"");
                format!("dc.title=\"{title}\"")
            }
        };
        let mut url = self.url.clone();
        url.query_pairs_mut()
            .append_pair("version", "1.1")
            .append_pair("operation", "searchRetrieve")
            .append_pair("query", &query)
            .append_pair("maximumRecords", &MAX_MATCHES.to_string())
            .append_pair("recordSchema", "marcxml");
        url
    }
}

impl MetadataSource for Library {
    fn id(&self) -> &'static str {
        "loc"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    fn search<'a>(
        &'a self,
        state: &'a AppState,
        query: &'a Query,
    ) -> BoxFuture<'a, anyhow::Result<Vec<Candidate>>> {
        Box::pin(async move {
            let xml = fetch(state, self, self.request(query)).await?;
            let records = marc::read(&xml)?;
            Ok(records
                .into_iter()
                .filter(|(record, _)| !record.title.is_empty())
                .map(|(record, original)| Candidate {
                    source: self.id().to_owned(),
                    key: marc::control_number(&original),
                    format: "marcxml".to_owned(),
                    original,
                    record,
                })
                .collect())
        })
    }
}

/// Open Library, <https://openlibrary.org/developers/api>.
pub struct OpenLibrary {
    pub url: Url,
    /// For pictures, <https://openlibrary.org/dev/docs/api/covers>. Requests by number, as here, have
    /// no limit.
    pub covers: Url,
    pub interval: Duration,
}

impl OpenLibrary {
    /// Clients that say how to contact their owner can send more requests.
    pub fn new(identified: bool) -> anyhow::Result<Self> {
        Ok(Self {
            url: "https://openlibrary.org".parse()?,
            covers: "https://covers.openlibrary.org".parse()?,
            interval: Duration::from_millis(if identified { 334 } else { 1000 }),
        })
    }

    async fn editions(&self, state: &AppState, keys: &str) -> anyhow::Result<Vec<Candidate>> {
        let mut url = self.url.join("/api/books")?;
        url.query_pairs_mut()
            .append_pair("bibkeys", keys)
            .append_pair("format", "json")
            .append_pair("jscmd", "data");
        let answer: serde_json::Map<String, Value> =
            serde_json::from_str(&fetch(state, self, url).await?)?;
        Ok(answer
            .values()
            .map(|edition| Candidate {
                source: self.id().to_owned(),
                key: text(edition, "key").to_owned(),
                format: "json".to_owned(),
                original: edition.to_string(),
                record: from_open_library(edition),
            })
            .filter(|candidate| !candidate.record.title.is_empty())
            .collect())
    }
}

impl MetadataSource for OpenLibrary {
    fn id(&self) -> &'static str {
        "openlibrary"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    fn search<'a>(
        &'a self,
        state: &'a AppState,
        query: &'a Query,
    ) -> BoxFuture<'a, anyhow::Result<Vec<Candidate>>> {
        Box::pin(async move {
            let keys = match query {
                Query::Isbn(isbn) => format!("ISBN:{isbn}"),
                Query::Lccn(lccn) => format!("LCCN:{lccn}"),
                Query::Title(title) => {
                    let mut url = self.url.join("/search.json")?;
                    url.query_pairs_mut()
                        .append_pair("title", title)
                        .append_pair("limit", &MAX_MATCHES.to_string())
                        // The edition that matches best, for each work.
                        .append_pair("fields", "key,editions,editions.key");
                    let answer: Value = serde_json::from_str(&fetch(state, self, url).await?)?;
                    let editions: Vec<_> = list(&answer, "docs")
                        .filter_map(|work| {
                            let edition = work.pointer("/editions/docs/0/key")?.as_str()?;
                            Some(format!("OLID:{}", edition.strip_prefix("/books/")?))
                        })
                        .collect();
                    if editions.is_empty() {
                        return Ok(Vec::new());
                    }
                    editions.join(",")
                }
            };
            self.editions(state, &keys).await
        })
    }

    fn cover(&self, candidate: &Candidate) -> Option<Url> {
        let edition: Value = serde_json::from_str(&candidate.original).ok()?;
        // Such as https://covers.openlibrary.org/b/id/15152634-L.jpg.
        let address = edition.pointer("/cover/large")?.as_str()?;
        let (_, name) = address.rsplit_once("/b/id/")?;
        let number: u64 = name.strip_suffix("-L.jpg")?.parse().ok()?;
        let path = format!("/b/id/{number}-L.jpg?default=false");
        self.covers.join(&path).ok()
    }
}

fn from_open_library(edition: &Value) -> Record {
    let names = |field: &'static str| list(edition, field).map(|value| text(value, "name"));
    let first = |pointer: &str| {
        let value = edition.pointer(pointer).and_then(Value::as_str);
        value.unwrap_or_default().to_owned()
    };
    let identifiers = [
        ("isbn", "isbn_13"),
        ("isbn", "isbn_10"),
        ("lccn", "lccn"),
        ("oclc", "oclc"),
        ("openlibrary", "openlibrary"),
    ];
    let pages = edition.get("number_of_pages").and_then(Value::as_u64);
    let extent = text(edition, "pagination");
    Record {
        title: text(edition, "title").to_owned(),
        subtitle: text(edition, "subtitle").to_owned(),
        contributors: names("authors")
            .map(|name| Contributor {
                kind: "person".to_owned(),
                name: name.to_owned(),
                dates: String::new(),
                role: "aut".to_owned(),
                uri: String::new(),
                display_name: String::new(),
            })
            .collect(),
        // Anyone can add these, and popular books have hundreds.
        subjects: list(edition, "subjects")
            .take(10)
            .map(|subject| Subject {
                scheme: "openlibrary".to_owned(),
                term: text(subject, "name").to_owned(),
                uri: text(subject, "url").to_owned(),
            })
            .collect(),
        lcc: first("/classifications/lc_classifications/0"),
        ddc: first("/classifications/dewey_decimal_class/0").replace('/', ""),
        responsibility: text(edition, "by_statement").to_owned(),
        publisher: names("publishers").next().unwrap_or_default().to_owned(),
        place: names("publish_places")
            .next()
            .unwrap_or_default()
            .to_owned(),
        published: tidy_date(text(edition, "publish_date")),
        extent: match pages {
            Some(pages) if extent.is_empty() => format!("{pages} pages"),
            _ => extent.to_owned(),
        },
        identifiers: identifiers
            .into_iter()
            .flat_map(|(scheme, field)| {
                let values = edition.get("identifiers").into_iter();
                values
                    .flat_map(move |identifiers| list(identifiers, field))
                    .filter_map(Value::as_str)
                    .map(move |value| Identifier {
                        scheme: scheme.to_owned(),
                        value: value.to_owned(),
                    })
            })
            .collect(),
        ..Record::default()
    }
    .cleaned()
}

fn text<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).and_then(Value::as_str).unwrap_or_default()
}

fn list<'a>(value: &'a Value, field: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    value
        .get(field)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::Field;

    #[test]
    fn open_library_editions_are_understood() {
        let books: Value =
            serde_json::from_str(include_str!("../tests/data/openlibrary-books.json")).unwrap();
        let record = from_open_library(&books["ISBN:9780141439518"]);
        assert_eq!(record.title, "Pride and Prejudice");
        assert_eq!(record.get(Field::Contributors), "Jane Austen | aut");
        assert_eq!(record.publisher, "Penguin Books");
        assert_eq!(record.place, "London");
        assert_eq!(record.published, "2003");
        assert_eq!(record.extent, "xlii, 435 p.");
        assert_eq!(record.subjects.len(), 10);
        assert_eq!(
            record.get(Field::Identifiers),
            "isbn 9780141439518\noclc 703617314\nopenlibrary OL37076991M"
        );
    }

    #[test]
    fn covers_have_an_address() {
        let library = OpenLibrary::new(false).unwrap();
        let cover = |original: &str| {
            let url = library.cover(&Candidate {
                source: "openlibrary".to_owned(),
                key: String::new(),
                format: "json".to_owned(),
                original: original.to_owned(),
                record: Record::default(),
            });
            url.map(String::from)
        };
        assert_eq!(
            cover(r#"{"cover": {"large": "https://covers.openlibrary.org/b/id/12-L.jpg"}}"#)
                .as_deref(),
            Some("https://covers.openlibrary.org/b/id/12-L.jpg?default=false")
        );
        assert_eq!(cover(r#"{"cover": {"large": "http://x/b/id/../1"}}"#), None);
        assert_eq!(cover("{}"), None);
    }

    #[test]
    fn redirects_stay_within_the_source() {
        let may = |from: &str, to: &str| may_follow(&from.parse().unwrap(), &to.parse().unwrap());
        let start = "https://covers.openlibrary.org/a";
        assert!(may(start, "https://covers.openlibrary.org/b"));
        assert!(may(start, "https://archive.org/b"));
        assert!(may(start, "https://ia800603.us.archive.org/b"));
        assert!(!may(start, "http://archive.org/b"));
        assert!(!may(start, "https://notarchive.org/b"));
        assert!(!may(start, "https://169.254.169.254/b"));
    }

    #[test]
    fn less_common_fields_are_understood() {
        let record = from_open_library(&serde_json::json!({
            "title": "A", "subtitle": "B", "by_statement": "C", "number_of_pages": 12,
            "classifications": {"lc_classifications": ["PR1"], "dewey_decimal_class": ["823/.7"]},
        }));
        assert_eq!(record.subtitle, "B");
        assert_eq!(record.responsibility, "C");
        assert_eq!(record.extent, "12 pages");
        assert_eq!(record.lcc, "PR1");
        assert_eq!(record.ddc, "823.7");
        assert_eq!(from_open_library(&Value::Null), Record::default());
    }

    #[test]
    fn queries_are_checked_and_have_a_key() {
        let isbn = Query::new("isbn", "0-14-143951-3").unwrap();
        assert_eq!(isbn.key(), "isbn:9780141439518");
        let lccn = Query::new("lccn", " 85-2 ").unwrap();
        assert_eq!(lccn.key(), "lccn:85000002");
        let title = Query::new("title", " Moby  Dick ").unwrap();
        assert_eq!(title, Query::Title("Moby Dick".to_owned()));
        assert_eq!(title.key(), "title:moby dick");
        for by in ["isbn", "lccn", "title"] {
            assert!(Query::new(by, " ").is_err());
        }
    }

    #[test]
    fn titles_cannot_change_the_library_of_congress_query() {
        let library = Library::new().unwrap();
        let query = |query| {
            let url = library.request(&query);
            let (_, value) = url.query_pairs().find(|(key, _)| key == "query").unwrap();
            value.into_owned()
        };
        assert_eq!(
            query(Query::Title(r#"a" or \ b"#.to_owned())),
            r#"dc.title="a\" or \\ b""#
        );
        assert_eq!(query(Query::Isbn("1".to_owned())), "bath.isbn=1");
        assert_eq!(query(Query::Lccn("2".to_owned())), "bath.lccn=2");
    }

    #[test]
    fn request_rates_follow_the_published_limits() {
        assert_eq!(Library::new().unwrap().interval().as_secs(), 2);
        assert_eq!(
            OpenLibrary::new(false).unwrap().interval().as_millis(),
            1000
        );
        assert_eq!(OpenLibrary::new(true).unwrap().interval().as_millis(), 334);
    }
}
