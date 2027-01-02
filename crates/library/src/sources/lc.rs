//! The Library of Congress: its linked data, <https://id.loc.gov>, and its catalogue over SRU,
//! <https://www.loc.gov/standards/sru/>, for books that the linked data doesn't have yet.

use oxrdf::{NamedNode, NamedOrBlankNode, Quad, Term};
use url::Url;

use super::{
    Failure, Found, Level, Link, Provider, Query, basis, get, list, locate, maybe_json, text,
};
use crate::{
    AppState,
    catalogue::{Candidate, import::as_stored, mapping::Description, marc},
    rdf::{
        bf,
        io::{self, Format},
    },
};

const MAX_MATCHES: usize = 3;

pub async fn search(state: &AppState, query: &Query) -> Result<Vec<Found>, Failure> {
    let endpoints = &state.config.endpoints;
    let paths = match query {
        Query::Isbn(number) | Query::Lccn(number) => {
            let url = endpoints
                .lc
                .join(&format!("/resources/instances/identifier/{number}"));
            let url = url.map_err(Failure::malformed)?;
            let found = locate(state, Provider::Lc, url).await?;
            found
                .and_then(|url| resource(url.as_str()))
                .into_iter()
                .collect()
        }
        Query::Lc(path) => vec![path.clone()],
        Query::Title { title, creator, .. } => suggest(state, title, creator).await?,
        _ => return Ok(Vec::new()),
    };
    let mut found = Vec::new();
    for path in paths {
        found.extend(read(state, &path, query).await?);
    }
    if found.is_empty() && matches!(query, Query::Isbn(_) | Query::Lccn(_)) {
        return match catalog(state, query).await {
            // Without this optional source, the answer is that of the linked data.
            Err(Failure::Disabled) => Ok(found),
            other => other,
        };
    }
    Ok(found)
}

/// The path of a work or an edition, such as `resources/works/1234`.
fn resource(address: &str) -> Option<String> {
    let url: Url = address.parse().ok()?;
    let path = url
        .path()
        .trim_start_matches('/')
        .split('.')
        .next()?
        .to_owned();
    let id = path
        .strip_prefix("resources/works/")
        .or_else(|| path.strip_prefix("resources/instances/"))?;
    (!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric())).then(|| path.clone())
}

async fn suggest(state: &AppState, title: &str, creator: &str) -> Result<Vec<String>, Failure> {
    let mut url = state
        .config
        .endpoints
        .lc
        .join("/resources/instances/suggest2")
        .map_err(Failure::malformed)?;
    let words = format!("{title} {creator}");
    url.query_pairs_mut()
        .append_pair("q", words.trim())
        .append_pair("searchtype", "keyword")
        .append_pair("count", &MAX_MATCHES.to_string());
    let Some((_, answer)) = maybe_json(state, Provider::Lc, url).await? else {
        return Ok(Vec::new());
    };
    if answer.get("hits").is_none() {
        return Err(Failure::malformed("the search has no hits field"));
    }
    Ok(list(&answer, "hits")
        .filter_map(|hit| resource(text(hit, "uri")))
        .take(MAX_MATCHES)
        .collect())
}

async fn graph(state: &AppState, path: &str) -> Result<Option<Vec<Quad>>, Failure> {
    let url = state
        .config
        .endpoints
        .lc
        .join(&format!("/{path}.rdf"))
        .map_err(Failure::malformed)?;
    let Some(answer) = get(state, Provider::Lc, url, "application/rdf+xml").await? else {
        return Ok(None);
    };
    let base = format!("http://id.loc.gov/{path}");
    io::parse(&answer.body, Format::RdfXml, &base)
        .map(Some)
        .map_err(Failure::malformed)
}

async fn read(state: &AppState, path: &str, query: &Query) -> Result<Option<Found>, Failure> {
    let Some(mut quads) = graph(state, path).await? else {
        return Ok(None);
    };
    let is_instance = path.starts_with("resources/instances/");
    if is_instance && let Some(work) = work_of(&quads, path) {
        quads.extend(graph(state, &work).await?.unwrap_or_default());
    }
    let mut lines: Vec<String> = quads.iter().map(ToString::to_string).collect();
    lines.sort();
    lines.dedup();
    let original = lines
        .iter()
        .flat_map(|line| [line.as_str(), " .\n"])
        .collect::<String>();
    let Some(description) = description(path, &original) else {
        return Err(Failure::malformed(
            "the description doesn’t say which work it is about",
        ));
    };
    let record = description.record().cleaned();
    if record.title.is_empty() {
        return Ok(None);
    }
    Ok(Some(Found {
        level: if is_instance {
            Level::Instance
        } else {
            Level::Work
        },
        basis: basis(query, &record),
        links: vec![Link {
            provider: "lc".to_owned(),
            kind: "work".to_owned(),
            id: description.work.as_str().to_owned(),
        }],
        candidate: Candidate {
            source: Provider::Lc.key().to_owned(),
            key: path.to_owned(),
            format: "nquads".to_owned(),
            original,
            record,
        },
    }))
}

fn work_of(quads: &[Quad], path: &str) -> Option<String> {
    let instance = NamedOrBlankNode::from(NamedNode::new_unchecked(format!(
        "http://id.loc.gov/{path}"
    )));
    quads
        .iter()
        .find(|quad| quad.subject == instance && quad.predicate == bf("instanceOf"))
        .and_then(|quad| match &quad.object {
            Term::NamedNode(work) => resource(work.as_str()),
            _ => None,
        })
}

/// Reads a kept description again, to take it over as it is.
pub fn description(path: &str, original: &str) -> Option<Description> {
    let quads = io::parse(original.as_bytes(), Format::NQuads, "").ok()?;
    let node = NamedNode::new_unchecked(format!("http://id.loc.gov/{path}"));
    let (work, instance) = if path.starts_with("resources/works/") {
        (node, None)
    } else {
        (
            NamedNode::new_unchecked(format!("http://id.loc.gov/{}", work_of(&quads, path)?)),
            Some(node),
        )
    };
    Some(Description::new(work, instance, as_stored(&quads)))
}

/// Writes a query for SRU. Only numbers are looked for, which have no characters to escape.
fn catalog_url(base: &Url, query: &Query) -> Result<Url, Failure> {
    let query = match query {
        Query::Isbn(isbn) => format!("bath.isbn={isbn}"),
        Query::Lccn(lccn) => format!("bath.lccn={lccn}"),
        _ => {
            return Err(Failure::malformed(
                "the catalogue is only asked for numbers",
            ));
        }
    };
    let mut url = base.join("/sru/lcdb").map_err(Failure::malformed)?;
    url.query_pairs_mut()
        .append_pair("version", "1.1")
        .append_pair("operation", "searchRetrieve")
        .append_pair("query", &query)
        .append_pair("maximumRecords", &MAX_MATCHES.to_string())
        .append_pair("recordSchema", "marcxml");
    Ok(url)
}

async fn catalog(state: &AppState, query: &Query) -> Result<Vec<Found>, Failure> {
    let url = catalog_url(&state.config.endpoints.lc_catalog, query)?;
    let Some(answer) = get(state, Provider::LcCatalog, url, "application/xml, text/xml").await?
    else {
        return Ok(Vec::new());
    };
    let xml = std::str::from_utf8(&answer.body).map_err(Failure::malformed)?;
    Ok(marc::read(xml)
        .map_err(Failure::malformed)?
        .into_iter()
        .filter(|(record, _)| !record.title.is_empty())
        .map(|(record, original)| Found {
            level: Level::Instance,
            basis: basis(query, &record),
            links: Vec::new(),
            candidate: Candidate {
                source: Provider::LcCatalog.key().to_owned(),
                key: marc::control_number(&original),
                format: "marcxml".to_owned(),
                original,
                record,
            },
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_addresses_are_followed() {
        assert_eq!(
            resource("http://id.loc.gov/resources/instances/123.html").as_deref(),
            Some("resources/instances/123")
        );
        for other in [
            "http://id.loc.gov/authorities/names/n1",
            "http://id.loc.gov/resources/works/",
            "x",
        ] {
            assert_eq!(resource(other), None, "{other}");
        }
    }

    #[test]
    fn kept_descriptions_can_be_read_again() {
        let path = "resources/instances/13183926";
        let quads = io::parse(
            include_bytes!("../../tests/data/rdf/lc-instance.rdf"),
            Format::RdfXml,
            "",
        )
        .unwrap();
        assert_eq!(
            work_of(&quads, path).as_deref(),
            Some("resources/works/13183926")
        );
        let original = String::from_utf8(io::serialize(&quads, Format::NQuads).unwrap()).unwrap();
        let record = description(path, &original).unwrap().record();
        assert_eq!(record.identifier("isbn"), Some("9780141439587"));
        assert!(description("resources/instances/1", &original).is_none());
    }

    #[test]
    fn the_catalog_is_asked_for_numbers() {
        let base = "https://lx2.loc.gov/".parse().unwrap();
        let url = catalog_url(&base, &Query::Isbn("9780141439518".to_owned())).unwrap();
        assert!(
            url.query()
                .unwrap()
                .contains("query=bath.isbn%3D9780141439518")
        );
        assert!(catalog_url(&base, &Query::Wikidata("Q1".to_owned())).is_err());
    }
}
