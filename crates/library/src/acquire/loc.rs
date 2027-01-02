//! Open Access Books at the Library of Congress, over its JSON interface,
//! <https://www.loc.gov/apis/json-and-yaml/>.

use serde_json::Value;
use url::Url;

use super::matching::{Facts, Offer, Ours, Person, title_key};
use crate::{
    AppState,
    catalogue::{language, mapping::split_dates},
    sources::enrich::fold,
    sources::{Failure, Provider, get},
};

/// Each needs a request of its own.
const MAX_ITEMS: usize = 5;

async fn ask(state: &AppState, url: Url) -> Result<Option<Value>, Failure> {
    let Some(answer) = get(state, Provider::LcOpenAccess, url, "application/json").await? else {
        return Ok(None);
    };
    serde_json::from_slice(&answer.body)
        .map(Some)
        .map_err(Failure::malformed)
}

/// Items that could be the work, with the files that they have.
pub async fn candidates(state: &AppState, ours: &Ours) -> Result<Vec<Facts>, Failure> {
    let base = &state.config.endpoints.lc_collections;
    let Some(title) = ours.titles.first() else {
        return Ok(Vec::new());
    };
    let mut url = base
        .join("/collections/open-access-books/")
        .map_err(Failure::malformed)?;
    let creator = ours
        .creator
        .as_ref()
        .map_or("", |creator| creator.name.as_str());
    url.query_pairs_mut()
        .append_pair("fo", "json")
        .append_pair("q", format!("{title} {creator}").trim())
        .append_pair("c", "25");
    let Some(answer) = ask(state, url).await? else {
        return Ok(Vec::new());
    };
    let results = answer
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| Failure::malformed("the search has no results field"))?;
    let keys = ours.keys();
    let ids: Vec<String> = results
        .iter()
        .filter(|result| {
            result
                .get("title")
                .and_then(Value::as_str)
                .is_some_and(|title| {
                    keys.contains(&title_key(title)) || keys.contains(&fold(title))
                })
        })
        .filter_map(|result| item_id(result.get("id")?.as_str()?))
        .take(MAX_ITEMS)
        .collect();
    let mut found = Vec::new();
    for id in ids {
        let mut url = base
            .join(&format!("/item/{id}/"))
            .map_err(Failure::malformed)?;
        url.query_pairs_mut().append_pair("fo", "json");
        if let Some(answer) = ask(state, url).await? {
            found.extend(understand(&id, &answer, base));
        }
    }
    Ok(found)
}

pub fn page(id: &str) -> String {
    format!("https://www.loc.gov/item/{id}/")
}

/// Such as `2020718192` in `http://www.loc.gov/item/2020718192/`
fn item_id(address: &str) -> Option<String> {
    let url: Url = address.parse().ok()?;
    let id = url.path().strip_prefix("/item/")?.trim_end_matches('/');
    (url.host_str() == Some("www.loc.gov")
        && !id.is_empty()
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
    .then(|| id.to_owned())
}

/// The hosts that have the library's files
fn is_file_host(url: &Url, base: &Url) -> bool {
    url.origin() == base.origin()
        || (url.scheme() == "https"
            && matches!(
                url.host_str(),
                Some("tile.loc.gov" | "www.loc.gov" | "cdn.loc.gov")
            ))
}

/// Checks the address of a file again, before it is fetched.
pub fn route(base: &Url, offer: &Offer) -> Option<Url> {
    offer
        .address
        .parse()
        .ok()
        .filter(|url| is_file_host(url, base))
}

fn understand(id: &str, answer: &Value, base: &Url) -> Option<Facts> {
    let item = answer.get("item")?;
    let text = |field: &str| match item.get(field) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(values)) => values
            .first()
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        _ => String::new(),
    };
    let texts = |field: &str| -> Vec<String> {
        match item.get(field) {
            Some(Value::String(text)) => vec![text.clone()],
            Some(Value::Array(values)) => values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        }
    };
    let mut files: Vec<Offer> = Vec::new();
    let resources = answer.get("resources").and_then(Value::as_array);
    for resource in resources.into_iter().flatten() {
        // Each group has the same page or book in several formats. Several groups are pages, and not a
        // whole book in one file.
        let groups: Vec<&Value> = resource
            .get("files")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .collect();
        let [group] = groups.as_slice() else { continue };
        for file in group.as_array().into_iter().flatten() {
            let field = |name: &str| file.get(name).and_then(Value::as_str).unwrap_or("");
            let Ok(url) = field("url").parse::<Url>() else {
                continue;
            };
            if matches!(
                field("mimetype"),
                "application/epub+zip" | "application/epub" | "application/pdf" | "text/plain"
            ) && is_file_host(&url, base)
            {
                files.push(Offer {
                    media_type: field("mimetype")
                        .replace("application/epub+zip", "application/epub")
                        .replace("application/epub", "application/epub+zip"),
                    address: url.into(),
                    size: file.get("size").and_then(Value::as_u64),
                    revision: item
                        .get("timestamp")
                        .or_else(|| item.get("_version_"))
                        .map_or_default(ToString::to_string),
                });
            }
        }
    }
    let names = if item.get("contributor_names").is_some() {
        texts("contributor_names")
    } else {
        texts("contributors")
    };
    Some(Facts {
        provider: Provider::LcOpenAccess.key().to_owned(),
        edition: id.to_owned(),
        title: text("title"),
        creators: names.iter().map(|name| person(name)).collect(),
        languages: texts("language")
            .iter()
            .map(|name| language::from_name(name))
            .filter(|code| !code.is_empty())
            .collect(),
        issued: text("date"),
        files,
    })
}

/// Such as `Austen, Jane, 1775-1817, author.`
fn person(text: &str) -> Person {
    const ROLES: [(&str, &str); 5] = [
        ("author", "aut"),
        ("translator", "trl"),
        ("editor", "edt"),
        ("illustrator", "ill"),
        ("creator", "aut"),
    ];
    let text = text.trim().trim_end_matches('.');
    let (name, role) = match text.rsplit_once([',', ' ']) {
        Some((name, last)) => match ROLES
            .iter()
            .find(|(word, _)| *word == last.trim().to_lowercase())
        {
            Some((_, role)) => (name.trim_end_matches([',', ' ']), *role),
            None => (text, "ctb"),
        },
        None => (text, "ctb"),
    };
    let (name, dates) = split_dates(name);
    Person {
        name: name.to_owned(),
        dates: dates.to_owned(),
        role: role.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_whole_books_from_the_library_are_offered() {
        let base = "https://www.loc.gov/".parse().unwrap();
        let answer = json!({
            "item": {
                "title": "Emma", "language": ["english"], "date": "2019", "_version_": 7,
                "contributor_names": ["Austen, Jane, 1775-1817, author.", "Roe, Ann, translator."],
            },
            "resources": [
                {"files": [[
                    {"mimetype": "application/epub", "url": "https://tile.loc.gov/storage-services/master/a.epub", "size": 5},
                    {"mimetype": "application/pdf", "url": "https://example.com/a.pdf"},
                    {"mimetype": "image/jpeg", "url": "https://tile.loc.gov/a.jpg"},
                ]]},
                {"files": [[{"mimetype": "application/pdf", "url": "https://tile.loc.gov/1.pdf"}], [{"mimetype": "application/pdf", "url": "https://tile.loc.gov/2.pdf"}]]},
            ],
        });
        let facts = understand("123", &answer, &base).unwrap();
        assert_eq!(facts.languages, ["eng"]);
        assert_eq!(
            facts.creators[0],
            Person {
                name: "Austen, Jane".to_owned(),
                dates: "1775-1817".to_owned(),
                role: "aut".to_owned()
            }
        );
        assert_eq!(facts.creators[1].role, "trl");
        let [file] = facts.files.as_slice() else {
            panic!("{facts:?}")
        };
        assert_eq!(
            (file.media_type.as_str(), file.size, file.revision.as_str()),
            ("application/epub+zip", Some(5), "7")
        );
        assert!(route(&base, file).is_some());
        assert!(
            route(
                &base,
                &Offer {
                    address: "http://tile.loc.gov/a".to_owned(),
                    ..Offer::default()
                }
            )
            .is_none()
        );
    }

    #[test]
    fn item_numbers_are_checked() {
        assert_eq!(
            item_id("http://www.loc.gov/item/2020718192/").as_deref(),
            Some("2020718192")
        );
        for address in [
            "http://www.loc.gov/item/a/b/",
            "http://example.com/item/1/",
            "http://www.loc.gov/item/",
        ] {
            assert_eq!(item_id(address), None);
        }
    }
}
