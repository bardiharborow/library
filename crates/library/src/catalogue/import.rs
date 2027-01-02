//! Descriptions from files. A file is kept as it is, in graphs of its own, and someone decides which of
//! its works the catalogue takes over. Nothing that it says can move files, shelves or permissions.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Context;
use diesel_async::AsyncPgConnection;
use oxrdf::{GraphName, NamedNode, NamedOrBlankNode, Quad, Term};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

use super::mapping::{self, Description, NewWork, identifier_key};
use crate::{
    AppError,
    graph::{self, Addition, Author, ChangeSet, Evidence, Identity, State, Stored, local_id},
    jobs,
    rdf::{
        BF, bf, curie,
        io::{self, Format},
        rdf_type, vocabulary,
    },
    s3::hex,
    sql::sql,
};

/// Works to choose from at once. Larger files can be split.
const MAX_WORKS: usize = 2000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preview {
    pub statements: usize,
    pub graphs: usize,
    pub works: Vec<Found>,
    /// What to know before confirming
    pub notes: Vec<String>,
    /// Why the file can't be used
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Found {
    pub iri: String,
    pub title: String,
    pub creators: String,
    pub editions: Vec<String>,
    /// A work of the library's that is, or may be, the same
    pub existing: Option<String>,
    /// Whether the library already knows this very record
    pub confirmed: bool,
    pub problem: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Staged {
    pub id: Uuid,
    pub kind: String,
    pub format: String,
    pub state: String,
    pub preview: serde_json::Value,
    pub results: Option<serde_json::Value>,
    pub digest: String,
    pub created_at: String,
}

/// An import that is waiting for a decision, or done.
pub async fn staged(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Staged, AppError> {
    let found = sql(
        "SELECT id, kind, format, state, preview, results, encode(digest, 'hex') AS digest, created_at
        FROM staged_imports WHERE id = $1",
    )
    .bind(id)
    .optional(conn)
    .await?;
    found.ok_or(AppError::NotFound)
}

/// Checks that someone confirms what they have seen, and starts the work. Must run in a transaction.
/// `choices` says what to do with each work of a description: `new`, `draft`, or the ID of a work.
pub async fn confirm(
    conn: &mut AsyncPgConnection,
    id: Uuid,
    digest: &str,
    user: Uuid,
    choices: &BTreeMap<String, String>,
) -> Result<Uuid, AppError> {
    let import = staged(conn, id).await?;
    if import.digest != digest {
        return Err(AppError::Conflict(
            "This isn’t the file that you have seen.".to_owned(),
        ));
    }
    let changed = sql("UPDATE staged_imports SET state = 'committed', committed_at = now() WHERE id = $1 AND state = 'staged'")
        .bind(id)
        .run(conn)
        .await?;
    if changed == 0 {
        return Err(AppError::Conflict(
            "This import is already done, or was turned down.".to_owned(),
        ));
    }
    let job = jobs::New::of("import", json!({ "import": id, "choices": choices }));
    jobs::enqueue(conn, &job.once(format!("import:{id}")).by(user)).await
}

pub async fn discard(conn: &mut AsyncPgConnection, id: Uuid) -> Result<(), AppError> {
    let changed = sql("UPDATE staged_imports SET state = 'discarded' WHERE id = $1 AND state IN ('staged', 'rejected')").bind(id).run(conn).await?;
    if changed == 0 {
        Err(AppError::Conflict(
            "This import is already done.".to_owned(),
        ))
    } else {
        Ok(())
    }
}

/// Reads a file and keeps it with what was found in it. A file with mistakes is kept too, with an
/// explanation.
pub async fn stage(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    content: &[u8],
    format: &str,
    base: &str,
    actor: Option<Uuid>,
) -> Result<Uuid, AppError> {
    let format: Format = format.parse().map_err(|()| {
        AppError::field(
            "format",
            "Choose Turtle, RDF/XML, JSON-LD, TriG or N-Quads.",
        )
    })?;
    let original = std::str::from_utf8(content)
        .ok()
        .filter(|text| !text.contains('\0'))
        .ok_or_else(|| AppError::field("file", "The file isn’t UTF-8 text."))?;
    let base = if base.is_empty() {
        format!("urn:library:import:{}/", Uuid::new_v4())
    } else {
        base.to_owned()
    };
    let (state, quads, preview) = match io::parse(content, format, &base) {
        Ok(quads) => {
            let preview = preview(conn, origin, &quads).await?;
            ("staged", quads, preview)
        }
        Err(problem) => {
            let preview = Preview {
                diagnostics: vec![problem.to_string()],
                ..Preview::default()
            };
            ("rejected", Vec::new(), preview)
        }
    };
    let content = io::serialize(&quads, Format::NQuads).map_err(anyhow::Error::new)?;
    let id: Option<Uuid> = sql(
        "INSERT INTO staged_imports (kind, format, base_iri, original, digest, state, content, preview, actor)
        VALUES ('rdf', $1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(format.media_type())
    .bind(base)
    .bind(original)
    .bind(Sha256::digest(original).to_vec())
    .bind(state)
    .bind(String::from_utf8(content).map_err(anyhow::Error::new)?)
    .bind(serde_json::to_value(&preview).map_err(anyhow::Error::new)?)
    .bind(actor)
    .value(conn)
    .await?;
    Ok(id.context("no import")?)
}

/// A work in a file, with its editions.
struct Group {
    work: NamedNode,
    instances: Vec<NamedNode>,
}

fn groups(quads: &[Quad]) -> Vec<Group> {
    let mut works: BTreeSet<&str> = BTreeSet::new();
    let mut links: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut listed: BTreeSet<&str> = BTreeSet::new();
    let (instance_of, has_instance) = (bf("instanceOf"), bf("hasInstance"));
    for quad in quads {
        let (NamedOrBlankNode::NamedNode(subject), Term::NamedNode(object)) =
            (&quad.subject, &quad.object)
        else {
            continue;
        };
        if quad.predicate == rdf_type() {
            if *object == bf("Work") {
                works.insert(subject.as_str());
            } else if let Some(name) = object.as_str().strip_prefix(BF)
                && let registry = &*vocabulary::REGISTRY
                && registry.is_a(object.as_str(), bf("Work").as_str())
                && name != "Work"
            {
                works.insert(subject.as_str());
            }
        } else if quad.predicate == instance_of {
            links
                .entry(object.as_str())
                .or_default()
                .insert(subject.as_str());
            listed.insert(object.as_str());
        } else if quad.predicate == has_instance {
            links
                .entry(subject.as_str())
                .or_default()
                .insert(object.as_str());
            listed.insert(subject.as_str());
        }
    }
    // Works that are only mentioned, such as what a translation is of, have a type too. They are
    // offered as well, because only a person can tell.
    works.extend(listed);
    works
        .into_iter()
        .map(|work| Group {
            work: NamedNode::new_unchecked(work),
            instances: links
                .remove(work)
                .unwrap_or_default()
                .into_iter()
                .map(NamedNode::new_unchecked)
                .collect(),
        })
        .collect()
}

/// Statements as if they were stored, to read them with the same code.
pub(crate) fn as_stored(quads: &[Quad]) -> Vec<Stored> {
    let mut seen = BTreeSet::new();
    let mut stored = Vec::new();
    for quad in quads {
        let mut quad = quad.clone();
        quad.graph_name = GraphName::DefaultGraph;
        if seen.insert(quad.to_string()) {
            stored.push(Stored {
                id: -1 - i64::try_from(stored.len()).unwrap_or(0),
                owner: None,
                quad,
            });
        }
    }
    stored
}

async fn preview(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    quads: &[Quad],
) -> Result<Preview, AppError> {
    let graphs: BTreeSet<String> = quads
        .iter()
        .map(|quad| quad.graph_name.to_string())
        .collect();
    let mut preview = Preview {
        statements: quads.len(),
        graphs: graphs.len(),
        ..Preview::default()
    };
    let groups = groups(quads);
    if groups.len() > MAX_WORKS {
        preview.notes.push(format!(
            "The file has {} works. Only the first {MAX_WORKS} can be taken over at once.",
            groups.len()
        ));
    }
    let statements = as_stored(quads);
    for group in groups.iter().take(MAX_WORKS) {
        preview
            .works
            .push(describe(conn, origin, group, &statements).await?);
    }
    if preview.works.is_empty() {
        preview
            .notes
            .push("The file describes no works. It is kept as a source if you confirm.".to_owned());
    }
    let count = |class: &str| {
        quads
            .iter()
            .filter(|quad| quad.predicate == rdf_type() && quad.object == Term::from(bf(class)))
            .count()
    };
    if count("Item") > 0 {
        preview.notes.push(format!(
            "The file describes {} copies. They belong to another library, so they don’t become copies here.",
            count("Item")
        ));
    }
    if quads
        .iter()
        .any(|quad| quad.predicate == bf("electronicLocator"))
    {
        preview.notes.push("The file has links to other sites. They are kept as links, and nothing is fetched from them.".to_owned());
    }
    let parents = groups.iter().flat_map(|group| &group.instances).fold(
        BTreeMap::new(),
        |mut counts, instance| {
            *counts.entry(instance.as_str()).or_insert(0) += 1;
            counts
        },
    );
    if parents.values().any(|count| *count > 1) {
        preview.notes.push("An edition belongs to several works. Here, it is listed under each work that you choose.".to_owned());
    }
    let registry = &*vocabulary::REGISTRY;
    let unknown: BTreeSet<&str> = quads
        .iter()
        .map(|quad| quad.predicate.as_str())
        .filter(|predicate| predicate.starts_with(BF) && registry.get(predicate).is_none())
        .collect();
    if !unknown.is_empty() {
        let names: Vec<String> = unknown.iter().take(10).map(|name| curie(name)).collect();
        preview.notes.push(format!(
            "BIBFRAME has no properties with these names: {}. They are kept.",
            names.join(", ")
        ));
    }
    Ok(preview)
}

async fn describe(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    group: &Group,
    statements: &[Stored],
) -> Result<Found, AppError> {
    let description = Description::new(
        group.work.clone(),
        group.instances.first().cloned(),
        statements.to_vec(),
    );
    let record = description.record().cleaned();
    let mut found = Found {
        iri: group.work.as_str().to_owned(),
        title: record.full_title(),
        creators: record
            .contributors
            .iter()
            .map(|person| person.display_name().to_owned())
            .collect::<Vec<_>>()
            .join(", "),
        ..Found::default()
    };
    let mut keys = Vec::new();
    for instance in &group.instances {
        let record = Description::new(
            group.work.clone(),
            Some(instance.clone()),
            statements.to_vec(),
        )
        .record();
        let numbers: Vec<String> = record
            .identifiers
            .iter()
            .map(|id| format!("{} {}", id.scheme.to_uppercase(), id.value))
            .collect();
        found.editions.push(if numbers.is_empty() {
            instance.as_str().to_owned()
        } else {
            numbers.join(", ")
        });
        keys.extend(
            record
                .identifiers
                .iter()
                .filter(|id| !id.invalid)
                .filter_map(|id| identifier_key(&id.scheme, &id.value)),
        );
    }
    if let Some(id) = local_id(origin, &found.iri)
        && graph::find(conn, id).await?.is_some()
    {
        found.existing = Some(id.to_owned());
        found.confirmed = true;
        "This is one of the library’s own descriptions. Edit it on its page instead."
            .clone_into(&mut found.problem);
        return Ok(found);
    }
    let known: Option<String> = sql(
        "SELECT entity_id FROM identity_links WHERE external_id = $1 AND kind = 'work' AND status = 'confirmed'",
    )
    .bind(mapping::normalize_authority(&found.iri))
    .value(conn)
    .await?;
    if let Some(known) = known {
        found.existing = Some(known);
        found.confirmed = true;
        return Ok(found);
    }
    if !keys.is_empty() {
        found.existing = sql(
            "SELECT work_id FROM search_documents WHERE identifiers && $1 ORDER BY work_id LIMIT 1",
        )
        .bind(keys)
        .value(conn)
        .await?;
    }
    if found.title.is_empty() {
        "The work has no title. It can only be added as a draft.".clone_into(&mut found.problem);
    }
    Ok(found)
}

/// Where the statements of a file's graph are kept.
fn source_graph(import: Uuid, graph: &GraphName) -> String {
    match graph {
        GraphName::DefaultGraph => format!("urn:library:import:{import}"),
        GraphName::NamedNode(name) => format!("urn:library:import:{import}?{}", name.as_str()),
        GraphName::BlankNode(name) => format!("urn:library:import:{import}?_:{}", name.as_str()),
    }
}

/// The name that a graph had in its file.
pub fn original_graph(import: Uuid, name: &GraphName) -> GraphName {
    let GraphName::NamedNode(name) = name else {
        return GraphName::DefaultGraph;
    };
    let prefix = format!("urn:library:import:{import}");
    match name
        .as_str()
        .strip_prefix(&prefix)
        .and_then(|rest| rest.strip_prefix('?'))
    {
        None | Some("") => GraphName::DefaultGraph,
        Some(rest) => match rest.strip_prefix("_:") {
            Some(label) => oxrdf::BlankNode::new_unchecked(label).into(),
            None => NamedNode::new_unchecked(rest).into(),
        },
    }
}

/// What came of each work.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Outcome {
    pub iri: String,
    pub title: String,
    pub work: Option<String>,
    pub problem: String,
}

/// Keeps a confirmed file as a source, and takes over the chosen works. Must run in a transaction.
pub async fn commit(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    id: Uuid,
    choices: &BTreeMap<String, String>,
) -> Result<Vec<Outcome>, AppError> {
    use diesel_async::AsyncConnection;

    let row: Option<(String, serde_json::Value, String)> = sql(
        "SELECT jsonb_build_array(content, preview, encode(digest, 'hex')) FROM staged_imports WHERE id = $1 AND state = 'committed' AND results IS NULL",
    )
    .bind(id)
    .value(conn)
    .await?;
    let (content, preview, digest) =
        row.ok_or_else(|| AppError::Conflict("This import is already done.".to_owned()))?;
    let preview: Preview = serde_json::from_value(preview).map_err(anyhow::Error::new)?;
    let quads = io::parse(content.as_bytes(), Format::NQuads, "").map_err(anyhow::Error::new)?;
    let names: BTreeSet<String> = quads
        .iter()
        .map(|quad| source_graph(id, &quad.graph_name))
        .collect();
    for name in &names {
        sql("INSERT INTO graphs (name, kind, import_id) VALUES ($1, 'source', $2)")
            .bind(name)
            .bind(id)
            .run(conn)
            .await?;
    }
    let mut kept = ChangeSet::new("keep an import");
    kept.explanation = format!("File with the digest {digest}");
    kept.add = quads
        .iter()
        .map(|quad| Addition {
            owner: None,
            graph: Some(source_graph(id, &quad.graph_name)),
            triple: quad.clone().into(),
        })
        .collect();
    if !kept.add.is_empty() {
        graph::commit(conn, origin, author, &kept).await?;
    }

    let groups: BTreeMap<String, Group> = groups(&quads)
        .into_iter()
        .map(|group| (group.work.as_str().to_owned(), group))
        .collect();
    let statements = as_stored(&quads);
    let mut outcomes = Vec::new();
    for found in &preview.works {
        let (Some(choice), Some(group)) = (choices.get(&found.iri), groups.get(&found.iri)) else {
            continue;
        };
        if choice.is_empty() || choice == "skip" {
            continue;
        }
        // One work with a mistake doesn't stop the others.
        let result = conn
            .transaction(async |conn| {
                take_over(conn, origin, author, group, &statements, choice).await
            })
            .await;
        let (work, problem) = match result {
            Ok(work) => (Some(work), String::new()),
            Err(error) if error.status().is_client_error() => (None, error.explanation()),
            Err(error) => return Err(error),
        };
        outcomes.push(Outcome {
            iri: found.iri.clone(),
            title: found.title.clone(),
            work,
            problem,
        });
    }
    sql("UPDATE staged_imports SET results = $2 WHERE id = $1")
        .bind(id)
        .bind(serde_json::to_value(&outcomes).map_err(anyhow::Error::new)?)
        .run(conn)
        .await?;
    Ok(outcomes)
}

async fn take_over(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    group: &Group,
    statements: &[Stored],
    choice: &str,
) -> Result<String, AppError> {
    let mut work = match choice {
        "new" | "draft" => None,
        id => Some(graph::get_active(conn, id, graph::Kind::Work).await?.id),
    };
    let state = if choice == "draft" {
        State::Draft
    } else {
        State::Published
    };
    let editions: Vec<Option<&NamedNode>> = if group.instances.is_empty() {
        vec![None]
    } else {
        group.instances.iter().map(Some).collect()
    };
    for instance in editions {
        let original = Description::new(group.work.clone(), instance.cloned(), statements.to_vec());
        let record = original.record().cleaned();
        let known: Option<String> = match instance {
            Some(instance) => {
                sql("SELECT entity_id FROM identity_links WHERE external_id = $1 AND kind = 'instance' AND status = 'confirmed'")
                    .bind(mapping::normalize_authority(instance.as_str()))
                    .value(conn)
                    .await?
            }
            None => None,
        };
        if known.is_some() {
            continue;
        }
        let mut change = ChangeSet::new("import");
        change.evidence = Some(Evidence {
            provider: "import".to_owned(),
            source_iri: group.work.as_str().to_owned(),
            confidence: "stated".to_owned(),
            decision: "accepted".to_owned(),
            ..Evidence::default()
        });
        let digital = record.carriers.iter().any(|carrier| carrier == "cr");
        let new = NewWork {
            record: &record,
            state,
            digital,
            original: work.is_none().then_some(&original),
            work: work.as_deref(),
        };
        let (id, edition) = mapping::create(conn, origin, &mut change, new).await?;
        for (entity, kind, iri) in [
            (&id, "work", Some(&group.work)),
            (&edition, "instance", instance),
        ] {
            if let Some(iri) = iri {
                let external_id = mapping::normalize_authority(iri.as_str());
                let provider = mapping::provider_of(iri.as_str()).to_owned();
                change.identities.push(Identity {
                    entity: entity.clone(),
                    provider,
                    kind,
                    external_id,
                    source_record: None,
                });
            }
        }
        graph::commit(conn, origin, author, &change).await?;
        work = Some(id);
    }
    Ok(work.context("no work")?)
}

/// The statements of an imported file, as they were.
pub async fn original(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Vec<Quad>, AppError> {
    let mut quads = Vec::new();
    let mut after = 0;
    loop {
        let page = graph::page(conn, after, Some(id), 10_000).await?;
        let Some(last) = page.last() else {
            return Ok(quads);
        };
        after = last.id;
        quads.extend(page.into_iter().map(|stored| {
            let mut quad = stored.quad;
            quad.graph_name = original_graph(id, &quad.graph_name);
            quad
        }));
    }
}

/// For showing digests next to what they belong to.
pub fn digest(content: &[u8]) -> String {
    hex(&Sha256::digest(content))
}
