//! Wikidata, <https://www.wikidata.org/wiki/Wikidata:Data_access>. It describes works and their
//! editions as separate items.

use std::collections::{BTreeSet, HashMap};

use serde_json::Value;

use super::{
    Failure, Found, Level, Link, MAX_SUBJECTS, Provider, Query, basis, classes, json, list, text,
};
use crate::{
    AppState,
    catalogue::{
        Candidate, Contributor, Identifier, Record, Series, Subject, language,
        record::{clean, isbn10_check},
    },
};

type Items = HashMap<String, Value>;

/// The kinds of item that a title can belong to: literary work, written work, book, edition, novel,
/// non-fiction work, textbook, short story collection, play and graphic novel.
const BOOKS: [&str; 10] = [
    "Q7725634",
    "Q47461344",
    "Q571",
    EDITION,
    "Q8261",
    "Q20540385",
    "Q83790",
    "Q1279564",
    "Q25379",
    "Q725377",
];
const EDITION: &str = "Q3331189";
const HUMAN: &str = "Q5";
/// How many items the API returns at once
const MAX_ITEMS: usize = 50;

/// Properties for people, and their MARC relator codes. Authors are handled separately.
const PEOPLE: [(&str, &str); 4] = [
    ("P98", "edt"),
    ("P655", "trl"),
    ("P110", "ill"),
    ("P2679", "aui"),
];

async fn ask(state: &AppState, parameters: &[(&str, &str)]) -> Result<Value, Failure> {
    let mut url = state
        .config
        .endpoints
        .wikidata
        .join("/w/api.php")
        .map_err(Failure::malformed)?;
    url.query_pairs_mut()
        .append_pair("format", "json")
        .append_pair("formatversion", "2")
        .extend_pairs(parameters);
    let answer = json(state, Provider::Wikidata, url).await?;
    // These have status 200.
    match answer.get("error").map(|error| text(error, "code")) {
        None => Ok(answer),
        Some("maxlag" | "ratelimited") => Err(Failure::Throttled),
        Some(code) => Err(Failure::Unavailable(format!(
            "The server answered with “{code}”."
        ))),
    }
}

/// Fetches items, each with the requested parts.
async fn items(state: &AppState, ids: &BTreeSet<&str>, parts: &str) -> Result<Items, Failure> {
    let ids: Vec<_> = ids.iter().copied().collect();
    let mut items = Items::new();
    for ids in ids.chunks(MAX_ITEMS) {
        let parameters = [
            ("action", "wbgetentities"),
            ("ids", &ids.join("|")),
            ("props", parts),
            ("languages", "en"),
            // Many names are the same in all languages, and aren't repeated in English.
            ("languagefallback", "1"),
        ];
        let mut answer = ask(state, &parameters).await?;
        if let Some(Value::Object(found)) = answer.get_mut("entities").map(Value::take) {
            items.extend(
                found
                    .into_iter()
                    .filter(|(_, item)| item.get("missing").is_none()),
            );
        }
    }
    Ok(items)
}

pub async fn search(state: &AppState, query: &Query) -> Result<Vec<Found>, Failure> {
    let parts = "labels|claims|info";
    let found: Vec<String> = if let Query::Wikidata(id) = query {
        vec![id.clone()]
    } else {
        let Some(search) = search_text(query) else {
            return Ok(Vec::new());
        };
        let parameters = [
            ("action", "query"),
            ("list", "search"),
            ("srsearch", search.as_str()),
            ("srlimit", "5"),
            ("srprop", ""),
        ];
        let answer = ask(state, &parameters).await?;
        let matches = answer.pointer("/query/search").and_then(Value::as_array);
        matches
            .into_iter()
            .flatten()
            .map(|item| text(item, "title").to_owned())
            .collect()
    };
    let ids = found.iter().map(String::as_str).collect();
    let mut all = items(state, &ids, parts).await?;
    let works: Vec<_> = all.values().filter_map(work_of).collect();
    let missing = works.iter().map(String::as_str);
    let missing = missing.filter(|id| !all.contains_key(*id)).collect();
    let works = items(state, &missing, parts).await?;
    all.extend(works);

    // Everything else is only named by its number. What people and languages need besides a name takes
    // a separate request, because items such as cities are huge.
    let mut named = BTreeSet::new();
    let mut described = BTreeSet::new();
    for item in all.values() {
        let people = PEOPLE.iter().map(|(property, _)| *property);
        for property in people.chain(["P50", "P407"]) {
            described.extend(linked(item, property));
        }
        for property in ["P921", "P136"] {
            named.extend(linked(item, property).take(MAX_SUBJECTS));
        }
        for property in ["P123", "P291", "P179"] {
            named.extend(linked(item, property).take(1));
        }
    }
    named.extend(&described);
    let mut others = items(state, &named, "labels").await?;
    for (id, item) in items(state, &described, "claims").await? {
        if let (Some(other), Some(claims)) = (others.get_mut(&id), item.get("claims"))
            && let Some(other) = other.as_object_mut()
        {
            other.insert("claims".to_owned(), claims.clone());
        }
    }

    Ok(found
        .into_iter()
        .filter_map(|id| {
            let item = all.get(&id)?;
            let work = work_of(item).and_then(|work| all.get(&work));
            let record = from_wikidata(item, work, &others);
            Some(Found {
                level: if is_edition(item) {
                    Level::Instance
                } else {
                    Level::Work
                },
                basis: basis(query, &record),
                links: links(item, work),
                candidate: Candidate {
                    source: Provider::Wikidata.key().to_owned(),
                    key: id,
                    format: "json".to_owned(),
                    original: item.to_string(),
                    record,
                },
            })
        })
        .filter(|found| !found.candidate.record.title.is_empty())
        .collect())
}

/// What other catalogues call the same book. The best statements only, and never deprecated ones.
fn links(item: &Value, work: Option<&Value>) -> Vec<Link> {
    let mut links = Vec::new();
    for item in [Some(item), work].into_iter().flatten() {
        for id in strings(item, "P648") {
            let kind = if id.ends_with('M') {
                "instance"
            } else {
                "work"
            };
            if id.ends_with(['M', 'W']) {
                links.push(Link {
                    provider: "openlibrary".to_owned(),
                    kind: kind.to_owned(),
                    id: id.to_owned(),
                });
            }
        }
        for id in strings(item, "P2034").filter(|id| id.bytes().all(|byte| byte.is_ascii_digit())) {
            links.push(Link {
                provider: "gutenberg".to_owned(),
                kind: "instance".to_owned(),
                id: id.to_owned(),
            });
        }
    }
    links
}

fn is_edition(item: &Value) -> bool {
    linked(item, "P31").any(|kind| kind == EDITION)
        || ["P629", "P212", "P957"]
            .iter()
            .any(|property| !claims(item, property).is_empty())
}

/// Writes a query for <https://www.mediawiki.org/wiki/Help:Extension:WikibaseCirrusSearch>, unless
/// there is nothing to look for.
fn search_text(query: &Query) -> Option<String> {
    match query {
        Query::Isbn(isbn) => {
            let (prefix, rest) = isbn.split_at_checked(3)?;
            let (body, check) = rest.split_at_checked(9)?;
            let mut statements = spellings("P212=", &[prefix], body, check);
            if prefix == "978" {
                statements.extend(spellings("P957=", &[], body, &isbn10_check(body)));
            }
            Some(format!("haswbstatement:{}", statements.join("|")))
        }
        Query::Lccn(lccn) => Some(format!("haswbstatement:P1144={lccn}")),
        Query::Doi(doi) => Some(format!("haswbstatement:P356={}", doi.to_uppercase())),
        Query::OpenLibrary(id) => Some(format!("haswbstatement:P648={id}")),
        Query::Gutenberg(number) => Some(format!("haswbstatement:P2034={number}")),
        Query::Wikidata(_) | Query::Lc(_) => None,
        Query::Title { title, creator, .. } => {
            // Punctuation and words in capitals, such as OR, can be operators.
            let text = format!("{title} {creator}")
                .replace(|c: char| c.is_ascii_punctuation() && c != '\'', " ");
            let text = clean(&text, false).to_lowercase();
            let kinds = BOOKS.map(|kind| format!("P31={kind}")).join("|");
            (!text.is_empty()).then(|| format!("{text} haswbstatement:{kinds}"))
        }
    }
}

/// Wikidata only finds ISBNs as they were entered, usually with hyphens. Where those go depends on a
/// long list of publishers, so this returns every possibility.
fn spellings(start: &str, prefix: &[&str], body: &str, check: &str) -> Vec<String> {
    let spelling = |parts: &[&str], hyphen: &str| {
        let parts = [prefix, parts, &[check]].concat();
        format!("{start}{}", parts.join(hyphen))
    };
    let mut spellings = vec![spelling(&[body], "")];
    for group in 1..body.len() {
        for publisher in 1..body.len() {
            if let Some((group, rest)) = body.split_at_checked(group)
                && let Some((publisher, title)) = rest.split_at_checked(publisher)
                && !title.is_empty()
            {
                spellings.push(spelling(&[group, publisher, title], "-"));
            }
        }
    }
    spellings
}

/// The best values of a property: the preferred ones if there are any, and none that are deprecated.
fn claims<'a>(item: &'a Value, property: &str) -> Vec<&'a Value> {
    let all = item.get("claims").into_iter();
    let all: Vec<_> = all.flat_map(|claims| list(claims, property)).collect();
    let ranked = |rank| {
        let all = all.iter().copied();
        all.filter(|claim| text(claim, "rank") == rank)
            // Some only say that the value is unknown.
            .filter(|claim| value_of(claim).is_some())
            .collect::<Vec<_>>()
    };
    let preferred = ranked("preferred");
    if preferred.is_empty() {
        ranked("normal")
    } else {
        preferred
    }
}

fn value_of(claim: &Value) -> Option<&Value> {
    claim.pointer("/mainsnak/datavalue/value")
}

fn values<'a>(item: &'a Value, property: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    claims(item, property).into_iter().filter_map(value_of)
}

/// The values of a property that are text, such as numbers that identify something
fn strings<'a>(item: &'a Value, property: &str) -> impl Iterator<Item = &'a str> + use<'a> {
    values(item, property).filter_map(Value::as_str)
}

/// The numbers of the items that a property links to
fn linked<'a>(item: &'a Value, property: &str) -> impl Iterator<Item = &'a str> + use<'a> {
    values(item, property).filter_map(|value| value.get("id")?.as_str())
}

/// The work that an edition belongs to
fn work_of(item: &Value) -> Option<String> {
    linked(item, "P629").next().map(str::to_owned)
}

fn name(item: &Value) -> &str {
    let label = item.pointer("/labels/en/value").and_then(Value::as_str);
    label.unwrap_or_default()
}

/// The year of a date, if it is known that precisely
fn year(date: &Value) -> Option<String> {
    const YEAR: u64 = 9;
    if date.get("precision")?.as_u64()? < YEAR {
        return None;
    }
    // Such as +1775-12-16T00:00:00Z.
    let time = text(date, "time");
    let digits = time.get(1..)?.split('-').next()?;
    let year: u32 = digits.parse().ok()?;
    Some(if time.starts_with('-') {
        format!("{year} B.C.")
    } else {
        year.to_string()
    })
}

/// Describes an item, with what its work says about all editions.
fn from_wikidata(item: &Value, work: Option<&Value>, others: &Items) -> Record {
    // A work's publisher and numbers are those of some edition, often the first.
    let edition = if is_edition(item) { item } else { &Value::Null };
    let best = |property: &str| {
        let work = work.filter(|_| claims(item, property).is_empty());
        work.unwrap_or(item)
    };
    let name_of = |id: &str| others.get(id).map_or("", name);
    let first_name = |item: &Value, property: &str| {
        let id = linked(item, property).next();
        id.map_or("", name_of).to_owned()
    };
    let first = |item: &Value, property: &str| {
        let value = strings(item, property).next();
        value.unwrap_or_default().to_owned()
    };
    let title_of = |item, property| {
        values(item, property)
            .next()
            .map(|title| text(title, "text"))
    };
    let title = title_of(item, "P1476").unwrap_or_else(|| name(item));
    // A work's title is in its first language, so that of a translation is different.
    let original = work.and_then(|work| title_of(work, "P1476"));
    let original = original.filter(|original| original.to_lowercase() != title.to_lowercase());

    let mut contributors = wikidata_authors(item, others);
    if contributors.is_empty() {
        contributors = work.map_or_else(Vec::new, |work| wikidata_authors(work, others));
    }
    for (property, role) in PEOPLE {
        let people = linked(best(property), property);
        contributors.extend(people.map(|id| wikidata_person(id, role, others)));
    }

    let subjects = [("P921", "topic"), ("P136", "genre")]
        .into_iter()
        .flat_map(|(property, kind)| linked(best(property), property).map(move |id| (id, kind)))
        .map(|(id, kind)| Subject {
            kind: kind.to_owned(),
            scheme: "wikidata".to_owned(),
            term: name_of(id).to_owned(),
            uri: wikidata_uri(id),
        });
    let language = linked(best("P407"), "P407").next();
    let language = language.and_then(|id| others.get(id)).map(|item| {
        let mut codes = ["P219", "P218"]
            .into_iter()
            .flat_map(|property| strings(item, property))
            .map(language::from_tag);
        codes.find(|code| !code.is_empty()).unwrap_or_default()
    });
    let identifiers = [
        ("isbn", "P212"),
        ("isbn", "P957"),
        ("lccn", "P1144"),
        ("oclc", "P243"),
        ("doi", "P356"),
        ("openlibrary", "P648"),
    ];
    let pages = values(edition, "P1104").next();
    let pages = pages.map_or("", |pages| text(pages, "amount"));

    Record {
        title: title.to_owned(),
        subtitle: title_of(item, "P1680").unwrap_or_default().to_owned(),
        hub: original.unwrap_or_default().to_owned(),
        contributors,
        languages: language.into_iter().collect(),
        subjects: subjects.take(MAX_SUBJECTS).collect(),
        classifications: classes(first(best("P8360"), "P8360"), first(best("P8359"), "P8359")),
        edition: first(edition, "P393"),
        publisher: first_name(edition, "P123"),
        place: first_name(edition, "P291"),
        published: values(edition, "P577").find_map(year).unwrap_or_default(),
        extent: pages
            .strip_prefix('+')
            .map_or_default(|pages| format!("{pages} pages")),
        series: vec![Series {
            title: first_name(best("P179"), "P179"),
            number: String::new(),
        }],
        identifiers: identifiers
            .into_iter()
            .flat_map(|(scheme, property)| {
                strings(edition, property).map(move |value| Identifier {
                    scheme: scheme.to_owned(),
                    value: value.to_owned(),
                    ..Identifier::default()
                })
            })
            // Open Library's numbers for works end in W.
            .filter(|identifier| {
                identifier.scheme != "openlibrary" || identifier.value.ends_with('M')
            })
            .collect(),
        ..Record::default()
    }
    .cleaned()
}

/// Lists authors in the order of the title page. Those without an item only have a name.
fn wikidata_authors(item: &Value, others: &Items) -> Vec<Contributor> {
    let mut authors: Vec<_> = ["P50", "P2093"]
        .into_iter()
        .flat_map(|property| claims(item, property))
        .filter_map(|claim| {
            let value = value_of(claim)?;
            let author = match value.as_str() {
                Some(name) => Contributor {
                    kind: "person".to_owned(),
                    name: name.to_owned(),
                    dates: String::new(),
                    role: "aut".to_owned(),
                    uri: String::new(),
                    ..Contributor::default()
                },
                None => wikidata_person(text(value, "id"), "aut", others),
            };
            let position = claim.pointer("/qualifiers/P1545/0/datavalue/value");
            let position = position.and_then(Value::as_str);
            let position = position.and_then(|position| position.parse().ok());
            Some((position.unwrap_or(u32::MAX), author))
        })
        .collect();
    authors.sort_by_key(|(position, _)| *position);
    authors.into_iter().map(|(_, author)| author).collect()
}

fn wikidata_person(id: &str, role: &str, others: &Items) -> Contributor {
    let item = others.get(id).unwrap_or(&Value::Null);
    let mut kinds = linked(item, "P31").peekable();
    let is_person = kinds.peek().is_none() || kinds.any(|kind| kind == HUMAN);
    let date = |property| values(item, property).find_map(year).unwrap_or_default();
    let (born, died) = (date("P569"), date("P570"));
    // The same link as in records from the Library of Congress, so that duplicates are noticed.
    let authority = strings(item, "P244").find(|number| {
        number.starts_with('n') && number.bytes().all(|byte| byte.is_ascii_alphanumeric())
    });
    Contributor {
        kind: if is_person { "person" } else { "organization" }.to_owned(),
        name: name(item).to_owned(),
        dates: if is_person && !(born.is_empty() && died.is_empty()) {
            format!("{born}-{died}")
        } else {
            String::new()
        },
        role: role.to_owned(),
        uri: authority.map_or_else(
            || wikidata_uri(id),
            |number| format!("http://id.loc.gov/authorities/names/{number}"),
        ),
        ..Contributor::default()
    }
}

fn wikidata_uri(id: &str) -> String {
    format!("http://www.wikidata.org/entity/{id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::Field;

    fn wikidata_items() -> Items {
        let mut answer: Value =
            serde_json::from_str(include_str!("../../tests/data/wikidata-entities.json")).unwrap();
        serde_json::from_value(answer["entities"].take()).unwrap()
    }

    #[test]
    fn wikidata_editions_include_their_work() {
        let items = wikidata_items();
        let edition = &items["Q63565749"];
        assert_eq!(work_of(edition).as_deref(), Some("Q170583"));
        let record = from_wikidata(edition, Some(&items["Q170583"]), &items);
        assert_eq!(record.title, "Pride and Prejudice");
        assert_eq!(
            record.get(Field::Contributors),
            "Jane Austen | aut | http://id.loc.gov/authorities/names/n79032879 |  | 1775-1817\n\
             Vivien Jones | edt | http://id.loc.gov/authorities/names/n84030740 |  | 1952-"
        );
        assert_eq!(record.languages, ["eng"]);
        assert_eq!(record.get(Field::Classifications), "ddc | 823.7");
        assert_eq!(record.publisher, "Penguin Classics");
        assert_eq!(record.published, "2014");
        assert_eq!(record.subjects.len(), 10);
        assert_eq!(record.subjects[0].term, "self-knowledge");
        assert_eq!(
            record.subjects[0].uri,
            "http://www.wikidata.org/entity/Q1527275"
        );
        // The ISBN is there in both lengths.
        assert_eq!(
            record.get(Field::Identifiers),
            "isbn 9780141439518\noclc 703617314\nopenlibrary OL3700132M"
        );
    }

    #[test]
    fn wikidata_works_say_nothing_about_an_edition() {
        let items = wikidata_items();
        let record = from_wikidata(&items["Q170583"], None, &items);
        assert_eq!(record.title, "Pride and Prejudice");
        assert_eq!(record.contributors.len(), 1);
        assert_eq!(record.languages, ["eng"]);
        // Of the first edition, in 1813.
        assert_eq!(record.published, "");
        assert_eq!(record.identifiers, []);
    }

    fn titled(title: &str) -> Query {
        Query::Title {
            title: title.to_owned(),
            creator: String::new(),
            language: String::new(),
        }
    }

    /// A claim with a value, as Wikidata writes it
    fn claim(value: impl Into<Value>, rank: &str) -> Value {
        serde_json::json!({"mainsnak": {"datavalue": {"value": value.into()}}, "rank": rank})
    }

    fn link(id: &str) -> Value {
        claim(serde_json::json!({ "id": id }), "normal")
    }

    #[test]
    fn less_common_wikidata_claims_are_understood() {
        let mut second = link("Q1");
        second["qualifiers"] = serde_json::json!({"P1545": [{"datavalue": {"value": "2"}}]});
        let mut first = claim("Ann Other", "normal");
        first["qualifiers"] = serde_json::json!({"P1545": [{"datavalue": {"value": "1"}}]});
        let item = serde_json::json!({
            "labels": {"en": {"value": "A"}},
            "claims": {
                "P31": [link(EDITION)],
                "P50": [link("Q9"), second],
                "P2093": [first],
                "P1680": [claim(serde_json::json!({"text": "B"}), "normal")],
                "P393": [claim("1", "deprecated"), claim("2", "normal"), claim("3", "preferred")],
                "P1104": [claim(serde_json::json!({"amount": "+512"}), "normal")],
                "P291": [link("Q2")],
                "P179": [link("Q3")],
                "P407": [link("Q4")],
                "P8360": [claim("PR1", "normal")],
                "P1144": [{"mainsnak": {"snaktype": "somevalue"}, "rank": "preferred"},
                    claim("2003265779", "normal")],
                "P648": [claim("OL1W", "normal"), claim("OL1M", "normal")],
            },
        });
        let others: Items = serde_json::from_value(serde_json::json!({
            "Q1": {"labels": {"en": {"value": "A Society"}}, "claims": {
                "P31": [link("Q43229")],
                "P569": [claim(serde_json::json!({"time": "+1900-00-00T00:00:00Z", "precision": 9}), "normal")],
                "P244": [claim("sh1", "normal")],
            }},
            "Q2": {"labels": {"en": {"value": "London"}}},
            "Q3": {"labels": {"en": {"value": "Classics"}}},
            "Q4": {"claims": {"P219": [claim("deu", "normal")]}},
            "Q9": {"labels": {"en": {"value": "Una Known"}}},
        }))
        .unwrap();
        let record = from_wikidata(&item, None, &others);
        assert_eq!(record.title, "A");
        assert_eq!(record.subtitle, "B");
        assert_eq!(
            record.get(Field::Contributors),
            "Ann Other | aut\n\
             A Society | aut | http://www.wikidata.org/entity/Q1 | organization\n\
             Una Known | aut | http://www.wikidata.org/entity/Q9"
        );
        assert_eq!(record.edition, "3");
        assert_eq!(record.extent, "512 pages");
        assert_eq!(record.place, "London");
        assert_eq!(record.get(Field::Series), "Classics");
        assert_eq!(record.languages, ["ger"]);
        assert_eq!(record.get(Field::Classifications), "lcc | PR1");
        assert_eq!(
            record.get(Field::Identifiers),
            "lccn 2003265779\nopenlibrary OL1M"
        );
        assert_eq!(
            from_wikidata(&Value::Null, None, &others),
            Record::default()
        );
    }

    #[test]
    fn translations_have_the_title_of_their_work() {
        let titled = |title: &str| {
            let title = claim(serde_json::json!({ "text": title }), "normal");
            serde_json::json!({"claims": {"P1476": [title], "P136": [link("Q1")]}})
        };
        let others: Items = serde_json::from_value(
            serde_json::json!({"Q1": {"labels": {"en": {"value": "novel"}}}}),
        )
        .unwrap();
        let work = titled("Cien años de soledad");
        for (title, hub) in [
            ("One Hundred Years of Solitude", "Cien años de soledad"),
            ("Cien Años de Soledad", ""),
        ] {
            let record = from_wikidata(&titled(title), Some(&work), &others);
            assert_eq!(record.hub, hub);
            assert_eq!(record.subjects[0].kind, "genre");
        }
    }

    #[test]
    fn years_are_only_used_if_they_are_known() {
        for (time, precision, expected) in [
            ("+1775-12-16T00:00:00Z", 11, Some("1775")),
            ("+2014-00-00T00:00:00Z", 9, Some("2014")),
            ("-0070-10-15T00:00:00Z", 11, Some("70 B.C.")),
            ("+1770-00-00T00:00:00Z", 8, None),
        ] {
            let date = serde_json::json!({"time": time, "precision": precision});
            assert_eq!(year(&date).as_deref(), expected, "{time}");
        }
    }

    #[test]
    fn wikidata_is_asked_for_every_spelling_of_an_isbn() {
        let search = |query: Query| search_text(&query);
        let isbn = search(Query::Isbn("9780141439518".to_owned())).unwrap();
        let statements: Vec<_> = isbn
            .strip_prefix("haswbstatement:")
            .unwrap()
            .split('|')
            .collect();
        // One without hyphens and 28 with them, in both lengths.
        assert_eq!(statements.len(), 58);
        assert_eq!(statements.iter().collect::<BTreeSet<_>>().len(), 58);
        for statement in [
            "P212=9780141439518",
            "P212=978-0-14-143951-8",
            "P957=0141439513",
            "P957=0-14-143951-3",
        ] {
            assert!(statements.contains(&statement), "{statement}");
        }
        // These have no shorter form.
        let isbn = search(Query::Isbn("9791032305690".to_owned())).unwrap();
        assert!(isbn.contains("P212=979-10-323-0569-0"));
        assert!(!isbn.contains("P957"));

        assert_eq!(
            search(Query::Lccn("77028983".to_owned())).as_deref(),
            Some("haswbstatement:P1144=77028983")
        );
        let title = search(titled("Ender's Game: -this OR \"that\"")).unwrap();
        assert!(title.starts_with("ender's game this or that haswbstatement:P31=Q7725634|P31="));
        assert_eq!(search(titled("?!")), None);
    }
}
