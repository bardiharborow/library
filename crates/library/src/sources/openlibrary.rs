//! Open Library, <https://openlibrary.org/dev/docs/api/books>. Its works can group translations, and its
//! editions are described by anyone.

use serde_json::{Value, json};

use super::{
    Failure, Found, Level, MAX_SUBJECTS, Provider, Query, basis, classes, list, maybe_json, text,
};
use crate::{
    AppState,
    catalogue::{
        Candidate, Contributor, Identifier, Record, Series, Subject,
        record::{clean, tidy_date},
    },
};

const MAX_MATCHES: usize = 3;
const MAX_AUTHORS: usize = 5;

async fn load(state: &AppState, path: &str) -> Result<Option<Value>, Failure> {
    let url = state
        .config
        .endpoints
        .openlibrary
        .join(path)
        .map_err(Failure::malformed)?;
    Ok(maybe_json(state, Provider::OpenLibrary, url)
        .await?
        .map(|(_, value)| value))
}

pub async fn search(state: &AppState, query: &Query) -> Result<Vec<Found>, Failure> {
    let paths = match query {
        Query::Isbn(isbn) => vec![format!("/isbn/{isbn}.json")],
        Query::OpenLibrary(id) if id.ends_with('W') => vec![format!("/works/{id}.json")],
        Query::OpenLibrary(id) => vec![format!("/books/{id}.json")],
        Query::Lccn(lccn) => matches(state, &[("q", &format!("lccn:{lccn}"))]).await?,
        Query::Title {
            title,
            creator,
            language,
        } => {
            let mut parameters = vec![("title", title.as_str())];
            if !creator.is_empty() {
                parameters.push(("author", creator));
            }
            if !language.is_empty() {
                parameters.push(("language", language));
            }
            matches(state, &parameters).await?
        }
        _ => return Ok(Vec::new()),
    };
    let mut found = Vec::new();
    for path in paths {
        let Some(record) = load(state, &path).await? else {
            continue;
        };
        let is_work = record.pointer("/type/key").and_then(Value::as_str) == Some("/type/work");
        let work = if is_work {
            record.clone()
        } else {
            match list(&record, "works")
                .next()
                .map(|work| text(work, "key"))
                .filter(|key| is_key(key, "/works/"))
            {
                Some(key) => load(state, &format!("{key}.json"))
                    .await?
                    .unwrap_or_default(),
                None => Value::Null,
            }
        };
        let edition = if is_work { Value::Null } else { record };
        // Editions often leave their authors to the work.
        let named: Vec<String> = list(&work, "authors")
            .filter_map(|author| author.pointer("/author/key")?.as_str())
            .chain(list(&edition, "authors").map(|author| text(author, "key")))
            .filter(|key| is_key(key, "/authors/"))
            .map(str::to_owned)
            .collect();
        let mut authors: Vec<Value> = Vec::new();
        for key in named.iter().take(MAX_AUTHORS) {
            if authors.iter().all(|known| text(known, "key") != key)
                && let Some(author) = load(state, &format!("{key}.json")).await?
            {
                authors.push(author);
            }
        }
        let original = json!({ "edition": edition, "work": work, "authors": authors });
        let record = understand(&original);
        if record.title.is_empty() {
            continue;
        }
        let key = text(if is_work { &work } else { &edition }, "key");
        found.push(Found {
            level: if is_work {
                Level::Work
            } else {
                Level::Instance
            },
            basis: basis(query, &record),
            links: Vec::new(),
            candidate: Candidate {
                source: Provider::OpenLibrary.key().to_owned(),
                key: key.rsplit('/').next().unwrap_or(key).to_owned(),
                format: "json".to_owned(),
                original: original.to_string(),
                record,
            },
        });
    }
    Ok(found)
}

/// Only links to its own records are followed.
fn is_key(key: &str, folder: &str) -> bool {
    key.strip_prefix(folder).is_some_and(|id| {
        id.starts_with("OL") && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

/// Searches, and returns the addresses of the editions that fit best, one for each work.
async fn matches(state: &AppState, parameters: &[(&str, &str)]) -> Result<Vec<String>, Failure> {
    let mut url = state
        .config
        .endpoints
        .openlibrary
        .join("/search.json")
        .map_err(Failure::malformed)?;
    url.query_pairs_mut()
        .extend_pairs(parameters)
        .append_pair("limit", &MAX_MATCHES.to_string())
        .append_pair("fields", "key,editions,editions.key");
    let answer = maybe_json(state, Provider::OpenLibrary, url)
        .await?
        .map_or_default(|(_, value)| value);
    if answer.get("docs").is_none() {
        return Err(Failure::malformed("the search has no results field"));
    }
    Ok(list(&answer, "docs")
        .filter_map(|work| {
            let edition = work
                .pointer("/editions/docs/0/key")
                .and_then(Value::as_str)
                .filter(|key| is_key(key, "/books/"));
            let key =
                edition.or_else(|| Some(text(work, "key")).filter(|key| is_key(key, "/works/")))?;
            Some(format!("{key}.json"))
        })
        .collect())
}

#[expect(clippy::too_many_lines, reason = "one list of cases")]
fn understand(original: &Value) -> Record {
    let part = |name: &str| original.get(name).cloned().unwrap_or_default();
    let (edition, work) = (part("edition"), part("work"));
    let strings = |value: &Value, field: &str| -> Vec<String> {
        list(value, field)
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    let first = |field: &str| {
        strings(&edition, field)
            .into_iter()
            .next()
            .unwrap_or_default()
    };
    let title_of = |value: &Value| {
        let prefix = text(value, "title_prefix");
        clean(&format!("{prefix} {}", text(value, "title")), false)
    };
    let title = match title_of(&edition) {
        title if title.is_empty() => title_of(&work),
        title => title,
    };
    let pages = edition.get("number_of_pages").and_then(Value::as_u64);
    let extent = text(&edition, "pagination");
    let contributors = list(original, "authors").map(|author| {
        let date = |field: &str| {
            text(author, field)
                .split_whitespace()
                .last()
                .unwrap_or("")
                .to_owned()
        };
        let (born, died) = (date("birth_date"), date("death_date"));
        // Other dates, such as “1st century”, would look like part of the name.
        let year = |date: &str| date.len() == 4 && date.bytes().all(|byte| byte.is_ascii_digit());
        let dated = year(&born) && (died.is_empty() || year(&died));
        Contributor {
            kind: if text(author, "entity_type") == "org" {
                "organization"
            } else {
                "person"
            }
            .to_owned(),
            name: text(author, "name").to_owned(),
            dates: if dated {
                format!("{born}-{died}")
            } else {
                String::new()
            },
            role: "aut".to_owned(),
            uri: format!("https://openlibrary.org{}", text(author, "key")),
            ..Contributor::default()
        }
    });
    let numbers = [
        ("isbn", "isbn_13"),
        ("isbn", "isbn_10"),
        ("lccn", "lccn"),
        ("oclc", "oclc_numbers"),
    ];
    let id = text(&edition, "key")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_owned();
    Record {
        title,
        subtitle: text(&edition, "subtitle").to_owned(),
        contributors: contributors.collect(),
        languages: list(&edition, "languages")
            .filter_map(|language| text(language, "key").strip_prefix("/languages/"))
            .map(str::to_owned)
            .collect(),
        subjects: strings(&work, "subjects")
            .into_iter()
            .take(MAX_SUBJECTS)
            .map(|term| Subject {
                kind: "topic".to_owned(),
                scheme: "openlibrary".to_owned(),
                term,
                uri: String::new(),
            })
            .collect(),
        classifications: classes(
            first("lc_classifications"),
            first("dewey_decimal_class").replace('/', ""),
        ),
        responsibility: text(&edition, "by_statement").to_owned(),
        edition: text(&edition, "edition_name").to_owned(),
        publisher: first("publishers"),
        place: first("publish_places"),
        published: tidy_date(text(&edition, "publish_date")),
        extent: match pages {
            Some(pages) if extent.is_empty() => format!("{pages} pages"),
            _ => extent.to_owned(),
        },
        series: strings(&edition, "series")
            .into_iter()
            .map(|title| Series {
                title,
                number: String::new(),
            })
            .collect(),
        identifiers: numbers
            .into_iter()
            .flat_map(|(scheme, field)| {
                strings(&edition, field)
                    .into_iter()
                    .map(move |value| (scheme, value))
            })
            .chain((!id.is_empty()).then_some(("openlibrary", id)))
            .map(|(scheme, value)| Identifier {
                scheme: scheme.to_owned(),
                value,
                ..Identifier::default()
            })
            .collect(),
        ..Record::default()
    }
    .cleaned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::Field;

    #[test]
    fn editions_are_understood_with_their_work() {
        let original: Value =
            serde_json::from_str(include_str!("../../tests/data/openlibrary.json")).unwrap();
        let record = understand(&original);
        assert_eq!(record.title, "Emma");
        assert_eq!(
            record.get(Field::Contributors),
            "Jane Austen | aut | https://openlibrary.org/authors/OL21594A |  | 1775-1817"
        );
        assert_eq!(record.languages, ["eng"]);
        assert_eq!(record.publisher, "Penguin Classics");
        assert_eq!(record.published, "2003");
        assert_eq!(record.extent, "512 pages");
        assert_eq!(record.subjects.len(), 10);
        assert_eq!(
            record.get(Field::Identifiers),
            "isbn 9780141439587\nopenlibrary OL40233751M"
        );
        assert_eq!(understand(&Value::Null), Record::default());
    }

    #[test]
    fn only_its_own_records_are_followed() {
        assert!(is_key("/works/OL1W", "/works/"));
        for key in [
            "/works/../admin",
            "//example.com/OL1W",
            "/works/OL1W?x",
            "/authors/OL1A",
            "",
        ] {
            assert!(!is_key(key, "/works/"), "{key}");
        }
    }
}
