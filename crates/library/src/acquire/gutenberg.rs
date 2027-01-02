//! Project Gutenberg, from its offline catalogue, <https://www.gutenberg.org/ebooks/offline_catalogs.html>.
//! Files come from a mirror that the operator chose. Its main site doesn't want to be read by programs,
//! <https://www.gutenberg.org/policy/robot_access.html>.

use std::{
    collections::HashMap,
    io::{BufReader, Read},
    path::Path,
};

use anyhow::{Context, bail, ensure};
use diesel_async::AsyncConnection;
use futures_util::StreamExt;
use oxrdf::{NamedNodeRef, NamedOrBlankNode, Quad, Term};
use reqwest::{StatusCode, header};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use url::Url;
use uuid::Uuid;

use super::matching::{Facts, Offer, Ours, Person, title_key};
use crate::{
    AppError, AppState,
    catalogue::language,
    jobs::Lease,
    rdf::io::{self, Format},
    sources::enrich::fold,
    sql::sql,
};

const MAX_CATALOG: u64 = 2 << 30;
const MAX_ENTRY: u64 = 8 << 20;
const BATCH: usize = 1000;
const TERMS: &str = "http://www.gutenberg.org/2009/pgterms/";
const DC: &str = "http://purl.org/dc/terms/";
/// The address for people
const PAGE: &str = "https://www.gutenberg.org/ebooks/";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Book {
    number: i32,
    title: String,
    title_key: String,
    languages: Vec<String>,
    issued: String,
    creators: Vec<Person>,
    subjects: Vec<String>,
    files: Vec<Offer>,
    modified: String,
}

pub fn page(number: &str) -> String {
    format!("{PAGE}{number}")
}

/// What came of a refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refresh {
    Unchanged,
    New { snapshot: Uuid, books: usize },
}

/// Downloads the catalogue, and uses it if it looks right. Otherwise, the last one stays.
pub async fn refresh(state: &AppState, lease: &Lease) -> anyhow::Result<Refresh> {
    let source = &state.config.acquisition.gutenberg_catalog;
    let mut conn = state.db.get().await?;
    let last: Option<(String, String, usize)> =
        sql("SELECT jsonb_build_array(source, etag, books) FROM gutenberg_snapshots WHERE current")
            .value(&mut conn)
            .await?;
    drop(conn);
    let mut request = state
        .outside
        .get(source.clone())
        .timeout(std::time::Duration::from_secs(3600));
    if let Some((known, etag, _)) = &last
        && known == source.as_str()
        && !etag.is_empty()
    {
        request = request.header(header::IF_NONE_MATCH, etag);
    }
    let response = request.send().await.map_err(reqwest::Error::without_url)?;
    if response.status() == StatusCode::NOT_MODIFIED {
        return Ok(Refresh::Unchanged);
    }
    ensure!(
        response.status().is_success(),
        "the catalogue's server answered with {}",
        response.status()
    );
    let etag = response
        .headers()
        .get(header::ETAG)
        .and_then(|etag| etag.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let file = tempfile::NamedTempFile::new()?;
    let digest = download(response, file.path(), MAX_CATALOG).await?.1;

    let snapshot = Uuid::new_v4();
    let (sender, mut receiver) = tokio::sync::mpsc::channel::<Vec<Book>>(4);
    let (path, name) = (file.path().to_owned(), source.path().to_owned());
    let reader = tokio::task::spawn_blocking(move || {
        read(&path, &name, &mut |books| Ok(sender.blocking_send(books)?))
    });
    let mut conn = state.db.get().await?;
    sql("INSERT INTO gutenberg_snapshots (id, source, digest, etag, books) VALUES ($1, $2, $3, $4, 0)")
        .bind(snapshot)
        .bind(source.as_str())
        .bind(digest)
        .bind(etag)
        .run(&mut conn)
        .await?;
    let stored = async {
        let mut count = 0;
        while let Some(books) = receiver.recv().await {
            count += books.len();
            sql("INSERT INTO gutenberg_books SELECT * FROM jsonb_populate_recordset(NULL::gutenberg_books, $1) ON CONFLICT DO NOTHING")
                .bind(with_snapshot(&books, snapshot)?)
                .run(&mut conn)
                .await?;
        }
        reader.await??;
        anyhow::Ok(count)
    }
    .await;
    let books = match stored
        .and_then(|books| plausible(books, last.as_ref().map_or(0, |(_, _, books)| *books)))
    {
        Ok(books) => books,
        Err(error) => {
            sql("DELETE FROM gutenberg_snapshots WHERE id = $1")
                .bind(snapshot)
                .run(&mut conn)
                .await?;
            return Err(error);
        }
    };
    conn.transaction(async |conn| {
        lease.check(conn).await?;
        sql("UPDATE gutenberg_snapshots SET current = false WHERE current").run(conn).await?;
        sql("UPDATE gutenberg_snapshots SET current = true, books = $2, fetched_at = now() WHERE id = $1")
            .bind(snapshot)
            .bind(i32::try_from(books).map_err(anyhow::Error::new)?)
            .run(conn)
            .await?;
        sql("DELETE FROM gutenberg_snapshots WHERE NOT current").run(conn).await?;
        Ok::<_, AppError>(())
    })
    .await?;
    sql("ANALYZE gutenberg_books").run(&mut conn).await?;
    Ok(Refresh::New { snapshot, books })
}

fn with_snapshot(books: &[Book], snapshot: Uuid) -> anyhow::Result<serde_json::Value> {
    let mut rows = serde_json::to_value(books)?;
    for row in rows.as_array_mut().into_iter().flatten() {
        if let Some(row) = row.as_object_mut() {
            row.insert("snapshot_id".to_owned(), serde_json::json!(snapshot));
        }
    }
    Ok(rows)
}

/// The catalogue only grows, so a much smaller one is broken.
fn plausible(books: usize, before: usize) -> anyhow::Result<usize> {
    ensure!(books > 0, "the catalogue is empty");
    ensure!(
        books >= before - before / 10,
        "the catalogue has only {books} books, and had {before} before"
    );
    Ok(books)
}

/// Saves an answer to a file, unless it is too long. Returns its size and digest.
pub(super) async fn download(
    response: reqwest::Response,
    path: &Path,
    limit: u64,
) -> anyhow::Result<(u64, Vec<u8>)> {
    let declared = response.content_length();
    let mut file = tokio::fs::File::create(path).await?;
    let (mut size, mut hasher) = (0, Sha256::new());
    let mut content = response.bytes_stream();
    while let Some(chunk) = content.next().await {
        let chunk = chunk.map_err(reqwest::Error::without_url)?;
        size += u64::try_from(chunk.len())?;
        ensure!(size <= limit, "the file is larger than {limit} bytes");
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    ensure!(
        declared.is_none_or(|declared| declared == size),
        "the transfer broke off"
    );
    Ok((size, hasher.finalize().to_vec()))
}

type Sink<'a> = dyn FnMut(Vec<Book>) -> anyhow::Result<()> + 'a;

/// Reads the whole catalogue. A single mistake in it ends this, so that no half catalogue is used.
fn read(path: &Path, name: &str, sink: &mut Sink<'_>) -> anyhow::Result<()> {
    let file = BufReader::new(std::fs::File::open(path)?);
    let name = name.to_lowercase();
    if Path::new(&name)
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("csv"))
    {
        return read_csv(file, sink);
    }
    if name.ends_with(".csv.gz") {
        return read_csv(flate2::read::GzDecoder::new(file), sink);
    }
    let content: Box<dyn Read> = match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("bz2") => Box::new(bzip2::read::MultiBzDecoder::new(file)),
        Some("gz" | "tgz") => Box::new(flate2::read::GzDecoder::new(file)),
        Some("tar") => Box::new(file),
        _ => bail!("the catalogue has to be a .tar.bz2, .tar.gz, .tar, .csv.gz or .csv file"),
    };
    read_rdf(content, sink)
}

fn read_rdf(content: impl Read, sink: &mut Sink<'_>) -> anyhow::Result<()> {
    let mut archive = tar::Archive::new(content);
    let mut books = Vec::new();
    for entry in archive.entries()? {
        let mut entry = entry?;
        let name = entry.path()?.to_string_lossy().into_owned();
        if !entry.header().entry_type().is_file()
            || !Path::new(&name)
                .extension()
                .is_some_and(|end| end.eq_ignore_ascii_case("rdf"))
        {
            continue;
        }
        ensure!(entry.size() <= MAX_ENTRY, "{name} is too large");
        let mut text = Vec::new();
        entry.read_to_end(&mut text)?;
        let quads = io::parse(&text, Format::RdfXml, "http://www.gutenberg.org/")
            .map_err(|error| anyhow::anyhow!("{name}: {error}"))?;
        // Recordings and pictures aren't books. Some entries are placeholders without a title.
        if let Some(book) = understand(&quads) {
            books.push(book);
        }
        if books.len() >= BATCH {
            sink(std::mem::take(&mut books))?;
        }
    }
    sink(books)
}

struct Graph<'a>(HashMap<(&'a NamedOrBlankNode, &'a str), Vec<&'a Term>>);

impl<'a> Graph<'a> {
    fn new(quads: &'a [Quad]) -> Self {
        let mut index: HashMap<_, Vec<&Term>> = HashMap::new();
        for quad in quads {
            index
                .entry((&quad.subject, quad.predicate.as_str()))
                .or_default()
                .push(&quad.object);
        }
        Self(index)
    }

    fn all(&self, subject: &NamedOrBlankNode, predicate: &str) -> Vec<&'a Term> {
        self.0
            .iter()
            .find(|((of, name), _)| *of == subject && *name == predicate)
            .map_or_default(|(_, terms)| terms.clone())
    }

    fn text(&self, subject: &NamedOrBlankNode, predicate: &str) -> String {
        self.all(subject, predicate)
            .first()
            .map_or_default(|term| value(term))
    }

    /// Most values are inside a node of their own.
    fn values(&self, subject: &NamedOrBlankNode, predicate: &str) -> Vec<String> {
        let nodes = self.all(subject, predicate).into_iter().filter_map(node);
        nodes
            .map(|node| self.text(&node, "http://www.w3.org/1999/02/22-rdf-syntax-ns#value"))
            .collect()
    }
}

fn node(term: &Term) -> Option<NamedOrBlankNode> {
    match term {
        Term::NamedNode(node) => Some(node.clone().into()),
        Term::BlankNode(node) => Some(node.clone().into()),
        Term::Literal(_) => None,
    }
}

fn value(term: &Term) -> String {
    match term {
        Term::Literal(literal) => literal.value().to_owned(),
        Term::NamedNode(node) => node.as_str().to_owned(),
        Term::BlankNode(_) => String::new(),
    }
}

/// The roles that matter for telling editions apart
const ROLES: [(&str, &str); 5] = [
    ("http://purl.org/dc/terms/creator", "aut"),
    ("http://id.loc.gov/vocabulary/relators/trl", "trl"),
    ("http://id.loc.gov/vocabulary/relators/edt", "edt"),
    ("http://id.loc.gov/vocabulary/relators/ill", "ill"),
    ("http://id.loc.gov/vocabulary/relators/ctb", "ctb"),
];

fn understand(quads: &[Quad]) -> Option<Book> {
    let kind = NamedNodeRef::new_unchecked("http://www.w3.org/1999/02/22-rdf-syntax-ns#type");
    let class = Term::from(oxrdf::NamedNode::new_unchecked(format!("{TERMS}ebook")));
    let book = &quads
        .iter()
        .find(|quad| quad.predicate == kind && quad.object == class)?
        .subject;
    let NamedOrBlankNode::NamedNode(address) = book else {
        return None;
    };
    let number: i32 = address.as_str().rsplit('/').next()?.parse().ok()?;
    let graph = Graph::new(quads);
    let dc = |name: &str| format!("{DC}{name}");
    if graph
        .values(book, &dc("type"))
        .first()
        .is_none_or(|kind| kind != "Text")
    {
        return None;
    }
    let title = graph
        .text(book, &dc("title"))
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_owned();
    if title.is_empty() {
        return None;
    }
    let mut creators = Vec::new();
    for (predicate, role) in ROLES {
        for agent in graph.all(book, predicate).into_iter().filter_map(node) {
            let (born, died) = (
                graph.text(&agent, &format!("{TERMS}birthdate")),
                graph.text(&agent, &format!("{TERMS}deathdate")),
            );
            creators.push(Person {
                name: graph.text(&agent, &format!("{TERMS}name")),
                dates: if born.is_empty() && died.is_empty() {
                    String::new()
                } else {
                    format!("{born}-{died}")
                },
                role: role.to_owned(),
            });
        }
    }
    let mut files: Vec<Offer> = graph
        .all(book, &dc("hasFormat"))
        .into_iter()
        .filter_map(node)
        .filter_map(|file| {
            let NamedOrBlankNode::NamedNode(address) = &file else {
                return None;
            };
            let media_type = graph
                .values(&file, &dc("format"))
                .into_iter()
                .find(|format| !format.contains("zip") || format.contains("epub"))?;
            let media_type = media_type.split(';').next()?.trim().to_owned();
            // Only files that the mirror has in a known place
            mirror_path(number, address.as_str())?;
            Some(Offer {
                media_type,
                address: address.as_str().to_owned(),
                size: graph.text(&file, &dc("extent")).parse().ok(),
                revision: graph.text(&file, &dc("modified")),
            })
        })
        .filter(|file| {
            matches!(
                file.media_type.as_str(),
                "application/epub+zip" | "application/pdf" | "text/plain"
            )
        })
        .collect();
    files.sort_by_key(|file| (rank(&file.address), file.address.clone()));
    let languages = graph
        .values(book, &dc("language"))
        .iter()
        .map(|tag| language::from_tag(tag))
        .filter(|code| !code.is_empty())
        .collect();
    Some(Book {
        number,
        title_key: title_key(&title),
        title,
        languages,
        issued: graph.text(book, &dc("issued")),
        creators,
        subjects: graph.values(book, &dc("subject")),
        modified: files
            .iter()
            .map(|file| file.revision.clone())
            .max()
            .unwrap_or_default(),
        files,
    })
}

/// Of several files in the same format, the newest kind with pictures comes first.
fn rank(address: &str) -> usize {
    const ORDER: [&str; 4] = [
        ".epub3.images",
        ".epub.images",
        ".epub.noimages",
        ".txt.utf-8",
    ];
    ORDER
        .iter()
        .position(|end| address.ends_with(end))
        .unwrap_or(ORDER.len())
}

/// Where a mirror keeps a file, <https://www.gutenberg.org/help/mirroring.html>. Nothing for addresses
/// of any other form.
fn mirror_path(number: i32, address: &str) -> Option<String> {
    let path = address
        .strip_prefix("https://www.gutenberg.org/")
        .or_else(|| address.strip_prefix("http://www.gutenberg.org/"))?;
    let is_name = |name: &str| {
        !name.is_empty()
            && !name.starts_with('.')
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    };
    if let Some(kind) = path.strip_prefix(&format!("ebooks/{number}.")) {
        let name = match kind {
            "epub3.images" => format!("pg{number}-images-3.epub"),
            "epub.images" => format!("pg{number}-images.epub"),
            "epub.noimages" => format!("pg{number}.epub"),
            "txt.utf-8" => format!("pg{number}.txt"),
            _ => return None,
        };
        return Some(format!("cache/epub/{number}/{name}"));
    }
    if let Some(name) = path.strip_prefix(&format!("cache/epub/{number}/")) {
        return is_name(name).then(|| path.to_owned());
    }
    let name = path
        .strip_prefix(&format!("files/{number}/"))
        .filter(|name| is_name(name))?;
    // Each digit but the last is a folder, and single digits are in the folder 0.
    let digits = number.to_string();
    let folders: Vec<String> = match digits.char_indices().next_back() {
        Some((0, _)) | None => vec!["0".to_owned()],
        Some((last, _)) => digits.get(..last)?.chars().map(String::from).collect(),
    };
    Some(format!("{}/{number}/{name}", folders.join("/")))
}

/// The address of a file on the operator's mirror.
pub fn route(mirror: &Url, edition: &str, offer: &Offer) -> Option<Url> {
    let path = mirror_path(edition.parse().ok()?, &offer.address)?;
    let mut base = mirror.clone();
    if !base.path().ends_with('/') {
        base.set_path(&format!("{}/", mirror.path()));
    }
    let url = base.join(&path).ok()?;
    (url.origin() == mirror.origin() && url.path().starts_with(base.path())).then_some(url)
}

/// The weekly list, which says nothing about files.
fn read_csv(content: impl Read, sink: &mut Sink<'_>) -> anyhow::Result<()> {
    let mut reader = csv::Reader::from_reader(content);
    let headers = reader.headers()?.clone();
    let column = |name: &str| {
        headers
            .iter()
            .position(|header| header == name)
            .with_context(|| format!("the list has no column {name}"))
    };
    let (number, kind, title, languages, authors) = (
        column("Text#")?,
        column("Type")?,
        column("Title")?,
        column("Language")?,
        column("Authors")?,
    );
    let issued = column("Issued")?;
    let mut books = Vec::new();
    for row in reader.records() {
        let row = row?;
        let field = |index: usize| row.get(index).unwrap_or("").trim();
        if field(kind) != "Text" || field(title).is_empty() {
            continue;
        }
        books.push(Book {
            number: field(number).parse().context("a number isn't one")?,
            title_key: title_key(field(title)),
            title: field(title).to_owned(),
            languages: field(languages)
                .split(';')
                .map(|tag| language::from_tag(tag.trim()))
                .filter(|code| !code.is_empty())
                .collect(),
            issued: field(issued).to_owned(),
            creators: field(authors)
                .split("; ")
                .filter(|name| !name.is_empty())
                .map(author)
                .collect(),
            ..Book::default()
        });
        if books.len() >= BATCH {
            sink(std::mem::take(&mut books))?;
        }
    }
    sink(books)
}

/// Such as `Austen, Jane, 1775-1817` or `Roe, Ann [Translator]`
fn author(text: &str) -> Person {
    let (text, role) = match text.split_once(" [") {
        Some((name, role)) => (name, role.trim_end_matches(']')),
        None => (text, "Author"),
    };
    let (name, dates) = crate::catalogue::mapping::split_dates(text);
    let role = match role {
        "Author" => "aut",
        "Translator" => "trl",
        "Editor" => "edt",
        "Illustrator" => "ill",
        _ => "ctb",
    };
    Person {
        name: name.to_owned(),
        dates: dates.to_owned(),
        role: role.to_owned(),
    }
}

/// The current catalogue, as its ID and its age
pub async fn snapshot(
    conn: &mut diesel_async::AsyncPgConnection,
) -> Result<Option<(Uuid, String)>, AppError> {
    sql("SELECT jsonb_build_array(id, fetched_at) FROM gutenberg_snapshots WHERE current")
        .value(conn)
        .await
}

/// Books that could be the work, by title, or by the numbers that other catalogues know.
pub async fn candidates(
    conn: &mut diesel_async::AsyncPgConnection,
    ours: &Ours,
    numbers: &[String],
) -> Result<Vec<Facts>, AppError> {
    let numbers: Vec<i64> = numbers
        .iter()
        .filter_map(|number| number.parse().ok())
        .collect();
    let rows: Vec<Book> = sql(
        "SELECT b.* FROM gutenberg_books b JOIN gutenberg_snapshots s ON s.id = snapshot_id AND current
        WHERE title_key = ANY ($1) OR number = ANY ($2) ORDER BY number LIMIT 200",
    )
    .bind(ours.keys())
    .bind(numbers)
    .all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|book| Facts {
            provider: "gutenberg".to_owned(),
            edition: book.number.to_string(),
            title: book.title,
            creators: book.creators,
            languages: book.languages,
            issued: book.issued,
            files: book.files,
        })
        .collect())
}

/// Whether a file calls itself something else than the catalogue does
pub fn names_other_title(facts: &Facts, title: &str) -> bool {
    let (theirs, own) = (fold(&facts.title), fold(title));
    !own.is_empty() && !theirs.starts_with(&own) && !own.starts_with(&title_key(&facts.title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_is_understood() {
        let mut archive = tar::Builder::new(bzip2::write::BzEncoder::new(
            Vec::new(),
            bzip2::Compression::fast(),
        ));
        let text = include_bytes!("../../tests/data/rdf/pg158.rdf");
        let mut header = tar::Header::new_gnu();
        header.set_size(u64::try_from(text.len()).unwrap());
        archive
            .append_data(&mut header, "cache/epub/158/pg158.rdf", &text[..])
            .unwrap();
        let content = archive.into_inner().unwrap().finish().unwrap();
        let mut books = Vec::new();
        read_rdf(
            bzip2::read::MultiBzDecoder::new(&content[..]),
            &mut |batch| {
                books.extend(batch);
                Ok(())
            },
        )
        .unwrap();
        let [book] = books.as_slice() else {
            panic!("{books:?}")
        };
        assert_eq!(
            (book.number, book.title.as_str(), book.title_key.as_str()),
            (158, "Emma", "emma")
        );
        assert_eq!(book.languages, ["eng"]);
        assert_eq!(book.creators, [author("Austen, Jane, 1775-1817")]);
        let files: Vec<_> = book
            .files
            .iter()
            .map(|file| (file.media_type.as_str(), file.address.as_str()))
            .collect();
        assert_eq!(
            files.first(),
            Some(&(
                "application/epub+zip",
                "https://www.gutenberg.org/ebooks/158.epub3.images"
            ))
        );
        assert!(files.contains(&(
            "text/plain",
            "https://www.gutenberg.org/ebooks/158.txt.utf-8"
        )));
        assert!(
            files
                .iter()
                .all(|(_, address)| !address.contains("kindle") && !address.contains("html"))
        );
        assert!(book.files[0].size.unwrap() > 0 && book.files[0].revision.starts_with("20"));
        // A catalogue that breaks off isn't used.
        assert!(
            read_rdf(
                bzip2::read::MultiBzDecoder::new(&content[..content.len() / 2]),
                &mut |_| Ok(())
            )
            .is_err()
        );
    }

    #[test]
    fn the_list_is_understood() {
        let list = "Text#,Type,Issued,Title,Language,Authors,Subjects,LoCC,Bookshelves\n\
            158,Text,1994-08-01,Emma,en,\"Austen, Jane, 1775-1817; Roe, Ann [Translator]\",,,\n\
            159,Sound,1994-08-01,Emma,en,,,,\n";
        let mut books = Vec::new();
        read_csv(list.as_bytes(), &mut |batch| {
            books.extend(batch);
            Ok(())
        })
        .unwrap();
        assert_eq!(books.len(), 1);
        let creators: Vec<_> = books[0]
            .creators
            .iter()
            .map(|p| (p.name.as_str(), p.dates.as_str(), p.role.as_str()))
            .collect();
        assert_eq!(
            creators,
            [
                ("Austen, Jane", "1775-1817", "aut"),
                ("Roe, Ann", "", "trl")
            ]
        );
        assert!(books[0].files.is_empty());
        assert!(read_csv("a,b\n1,2\n".as_bytes(), &mut |_| Ok(())).is_err());
    }

    #[test]
    fn a_shrunken_catalog_is_refused() {
        assert!(plausible(0, 0).is_err());
        assert!(plausible(1, 0).is_ok());
        assert!(plausible(60_000, 75_000).is_err());
        assert!(plausible(74_000, 75_000).is_ok());
    }

    #[test]
    fn files_have_one_place_on_a_mirror() {
        let mirror: Url = "https://mirror.example/gutenberg".parse().unwrap();
        let route = |number: &str, address: &str| {
            let offer = Offer {
                address: address.to_owned(),
                ..Offer::default()
            };
            route(&mirror, number, &offer).map(String::from)
        };
        for (number, address, expected) in [
            (
                "158",
                "ebooks/158.epub3.images",
                "cache/epub/158/pg158-images-3.epub",
            ),
            ("158", "ebooks/158.txt.utf-8", "cache/epub/158/pg158.txt"),
            ("158", "files/158/158-pdf.pdf", "1/5/158/158-pdf.pdf"),
            ("7", "files/7/7.pdf", "0/7/7.pdf"),
            ("12345", "files/12345/a.pdf", "1/2/3/4/12345/a.pdf"),
        ] {
            let address = format!("https://www.gutenberg.org/{address}");
            assert_eq!(
                route(number, &address),
                Some(format!("https://mirror.example/gutenberg/{expected}"))
            );
        }
        for address in [
            "https://example.com/files/158/a.pdf",
            "https://www.gutenberg.org/files/158/../159/a.pdf",
            "https://www.gutenberg.org/files/159/a.pdf",
            "https://www.gutenberg.org/files/158/..",
            "https://www.gutenberg.org/ebooks/158.kindle.images",
            "https://www.gutenberg.org/files/158/a.pdf?x=1",
        ] {
            assert_eq!(route("158", address), None, "{address}");
        }
    }

    #[test]
    fn files_have_to_name_the_same_book() {
        let facts = Facts {
            title: "Emma\nA Novel".to_owned(),
            ..Facts::default()
        };
        for title in ["Emma", "EMMA: a novel", "Emma (Illustrated)", ""] {
            assert!(!names_other_title(&facts, title), "{title}");
        }
        assert!(names_other_title(&facts, "Persuasion"));
    }
}
