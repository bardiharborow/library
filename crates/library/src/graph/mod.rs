//! The dataset of descriptions. Every change is a revision that adds and removes statements, in one
//! transaction with everything that follows from it.

pub mod project;
pub mod revise;
pub mod validate;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::Context;
use diesel_async::AsyncPgConnection;
use oxrdf::{BlankNode, GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term, Triple};
use serde::{Deserialize, Serialize};
use serde_json::json;
use url::Url;
use uuid::Uuid;

use crate::{AppError, catalogue::search, jobs, rdf::vocabulary, sql::sql};

pub const ACCEPTED: &str = "urn:library:graph:accepted";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Work,
    Instance,
    Item,
    Hub,
    Series,
    Agent,
    Subject,
    Location,
    Other,
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Instance => "instance",
            Self::Item => "item",
            Self::Hub => "hub",
            Self::Series => "series",
            Self::Agent => "agent",
            Self::Subject => "subject",
            Self::Location => "location",
            Self::Other => "other",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Work => "Work",
            Self::Instance => "Edition",
            Self::Item => "Copy",
            Self::Hub => "Hub",
            Self::Series => "Series",
            Self::Agent => "Person or organization",
            Self::Subject => "Subject",
            Self::Location => "Location",
            Self::Other => "Resource",
        }
    }

    fn letter(self) -> char {
        match self {
            Self::Work => 'w',
            Self::Instance => 'i',
            Self::Item => 'c',
            Self::Hub => 'h',
            Self::Series => 'r',
            Self::Agent => 'a',
            Self::Subject => 't',
            Self::Location => 's',
            Self::Other => 'x',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Draft,
    Published,
    Retired,
    Merged,
}

impl State {
    pub fn key(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Published => "published",
            Self::Retired => "retired",
            Self::Merged => "merged",
        }
    }
}

/// A new ID. It says nothing about how many there are, and is easy to read out.
pub fn new_id(prefix: char) -> String {
    format!("{prefix}{}", random_id(11))
}

/// Random letters and digits that are hard to confuse with each other, worth five bits each.
pub fn random_id(length: usize) -> String {
    const LETTERS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let random = std::iter::repeat_with(|| usize::from(rand::random::<u8>() % 32));
    random
        .take(length)
        .filter_map(|index| LETTERS.get(index))
        .copied()
        .map(char::from)
        .collect()
}

/// The address of an entity. It stays the same forever, so `PUBLIC_URL` has to as well.
pub fn entity_iri(origin: &Url, id: &str) -> String {
    format!("{}/id/{id}", origin.as_str().trim_end_matches('/'))
}

/// The ID in an address below `/id/`.
pub fn local_id<'a>(origin: &Url, iri: &'a str) -> Option<&'a str> {
    let id = iri
        .strip_prefix(origin.as_str().trim_end_matches('/'))?
        .strip_prefix("/id/")?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(id)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Entity {
    pub id: String,
    pub iri: String,
    pub kind: Kind,
    pub state: State,
    pub merged_into: Option<String>,
    pub revision: i64,
    pub resource_id: Option<i64>,
}

impl Entity {
    pub fn node(&self) -> NamedNode {
        NamedNode::new_unchecked(&self.iri)
    }
}

const ENTITY: &str =
    "SELECT id, iri, kind, state, merged_into, revision, resource_id FROM entities";

pub async fn find(conn: &mut AsyncPgConnection, id: &str) -> Result<Option<Entity>, AppError> {
    sql(format!("{ENTITY} WHERE id = $1"))
        .bind(id)
        .optional(conn)
        .await
}

pub async fn get(conn: &mut AsyncPgConnection, id: &str) -> Result<Entity, AppError> {
    find(conn, id).await?.ok_or(AppError::NotFound)
}

/// Gets an entity of one kind that can still be changed.
pub async fn get_active(
    conn: &mut AsyncPgConnection,
    id: &str,
    kind: Kind,
) -> Result<Entity, AppError> {
    let entity = get(conn, id).await?;
    if entity.kind != kind {
        return Err(AppError::NotFound);
    }
    if entity.state == State::Merged {
        return Err(AppError::Conflict(format!(
            "{id} was merged into {}.",
            entity.merged_into.unwrap_or_default()
        )));
    }
    Ok(entity)
}

/// A statement as it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub id: i64,
    pub owner: Option<String>,
    pub quad: Quad,
}

impl Stored {
    pub fn triple(&self) -> Triple {
        self.quad.clone().into()
    }
}

#[derive(Deserialize)]
struct QuadRow {
    id: i64,
    owner: Option<String>,
    graph: String,
    s_kind: i16,
    s: String,
    p: String,
    o_kind: i16,
    o: String,
    o_datatype: Option<String>,
    o_language: Option<String>,
}

fn node(kind: i16, value: String) -> NamedOrBlankNode {
    if kind == 2 {
        BlankNode::new_unchecked(value).into()
    } else {
        NamedNode::new_unchecked(value).into()
    }
}

fn term(kind: i16, value: String, datatype: Option<String>, language: Option<String>) -> Term {
    match (kind, datatype, language) {
        (1 | 2, ..) => node(kind, value).into(),
        (_, _, Some(language)) => {
            Literal::new_language_tagged_literal_unchecked(value, language).into()
        }
        (_, Some(datatype), _) => {
            Literal::new_typed_literal(value, NamedNode::new_unchecked(datatype)).into()
        }
        _ => Literal::new_simple_literal(value).into(),
    }
}

impl From<QuadRow> for Stored {
    fn from(row: QuadRow) -> Self {
        let graph = if row.graph == ACCEPTED {
            GraphName::DefaultGraph
        } else {
            NamedNode::new_unchecked(row.graph).into()
        };
        Self {
            id: row.id,
            owner: row.owner,
            quad: Quad::new(
                node(row.s_kind, row.s),
                NamedNode::new_unchecked(row.p),
                term(row.o_kind, row.o, row.o_datatype, row.o_language),
                graph,
            ),
        }
    }
}

/// The start of a query for statements, which ends with conditions on `quads`.
const QUADS: &str = "SELECT quads.id, quads.owner, graphs.name AS graph, s.kind AS s_kind, s.value AS s,
        p.value AS p, o.kind AS o_kind, o.value AS o, o.datatype AS o_datatype, o.language AS o_language
    FROM quads JOIN graphs ON graphs.id = quads.graph_id JOIN terms AS s ON s.id = quads.subject_id
    JOIN terms AS p ON p.id = quads.predicate_id JOIN terms AS o ON o.id = quads.object_id";

/// The current descriptions of entities, each with the blank nodes that belong to it.
pub async fn load(
    conn: &mut AsyncPgConnection,
    owners: &[String],
) -> Result<Vec<Stored>, AppError> {
    let rows: Vec<QuadRow> = sql(format!(
        "{QUADS} WHERE quads.owner = ANY ($1) AND removed_in IS NULL AND graphs.kind = 'accepted'
        ORDER BY quads.id"
    ))
    .bind(owners)
    .all(conn)
    .await?;
    Ok(rows.into_iter().map(Stored::from).collect())
}

/// Statements that a revision added or removed.
pub async fn changes(
    conn: &mut AsyncPgConnection,
    revision: i64,
    added: bool,
) -> Result<Vec<Stored>, AppError> {
    let column = if added { "added_in" } else { "removed_in" };
    let rows: Vec<QuadRow> = sql(format!(
        "{QUADS} WHERE quads.{column} = $1 ORDER BY quads.id"
    ))
    .bind(revision)
    .all(conn)
    .await?;
    Ok(rows.into_iter().map(Stored::from).collect())
}

/// Every current statement whose object is this address, in accepted descriptions.
pub async fn references(
    conn: &mut AsyncPgConnection,
    iri: &str,
    limit: i64,
) -> Result<Vec<Stored>, AppError> {
    let rows: Vec<QuadRow> = sql(format!(
        "{QUADS} WHERE o.kind = 1 AND literal_hash(o.value) = literal_hash($1) AND o.value = $1
            AND removed_in IS NULL AND graphs.kind = 'accepted' ORDER BY quads.id LIMIT $2"
    ))
    .bind(iri)
    .bind(limit)
    .all(conn)
    .await?;
    Ok(rows.into_iter().map(Stored::from).collect())
}

/// Current statements after this one, for exporting everything in parts.
pub async fn page(
    conn: &mut AsyncPgConnection,
    after: i64,
    import: Option<Uuid>,
    limit: i64,
) -> Result<Vec<Stored>, AppError> {
    let condition = if import.is_some() {
        "graphs.import_id = $2"
    } else {
        "$2::uuid IS NULL"
    };
    let rows: Vec<QuadRow> = sql(format!(
        "{QUADS} WHERE quads.id > $1 AND removed_in IS NULL AND {condition} ORDER BY quads.id LIMIT $3"
    ))
    .bind(after)
    .bind(import)
    .bind(limit)
    .all(conn)
    .await?;
    Ok(rows.into_iter().map(Stored::from).collect())
}

type TermKey = (i16, String, Option<String>, Option<String>);

fn key(term: &Term) -> TermKey {
    match term {
        Term::NamedNode(node) => (1, node.as_str().to_owned(), None, None),
        Term::BlankNode(node) => (2, node.as_str().to_owned(), None, None),
        Term::Literal(literal) => {
            let language = literal.language().map(str::to_owned);
            let datatype = literal.datatype().as_str();
            // The datatype of plain text goes without saying.
            let plain = language.is_some() || datatype == format!("{}string", crate::rdf::XSD);
            let datatype = (!plain).then(|| datatype.to_owned());
            (3, literal.value().to_owned(), datatype, language)
        }
    }
}

/// The IDs of terms, which are added if they are new.
pub async fn intern(
    conn: &mut AsyncPgConnection,
    terms: impl IntoIterator<Item = Term>,
) -> Result<HashMap<Term, i64>, AppError> {
    // One order for every session, so that two of them can't wait for each other.
    let terms: BTreeMap<TermKey, Term> = terms.into_iter().map(|term| (key(&term), term)).collect();
    let mut ids = HashMap::new();
    let terms: Vec<_> = terms.into_iter().collect();
    for chunk in terms.chunks(5000) {
        let columns = |query: &str| {
            sql(query)
                .bind(
                    chunk
                        .iter()
                        .map(|((kind, ..), _)| *kind)
                        .collect::<Vec<i16>>(),
                )
                .bind(
                    chunk
                        .iter()
                        .map(|((_, value, ..), _)| value.clone())
                        .collect::<Vec<_>>(),
                )
                .bind(
                    chunk
                        .iter()
                        .map(|((_, _, d, _), _)| d.clone())
                        .collect::<Vec<_>>(),
                )
                .bind(
                    chunk
                        .iter()
                        .map(|((.., l), _)| l.clone())
                        .collect::<Vec<_>>(),
                )
        };
        columns(
            "INSERT INTO terms (kind, value, datatype, language)
            SELECT * FROM unnest($1, $2, $3, $4) ON CONFLICT DO NOTHING",
        )
        .run(conn)
        .await?;
        let found: Vec<(i64, i64)> = columns(
            "SELECT jsonb_build_array(wanted.n, terms.id) FROM unnest($1, $2, $3, $4)
                WITH ORDINALITY AS wanted (kind, value, datatype, language, n)
            JOIN terms ON literal_hash(terms.value) = literal_hash(wanted.value)
                AND terms.kind = wanted.kind AND terms.datatype IS NOT DISTINCT FROM wanted.datatype
                AND terms.language IS NOT DISTINCT FROM wanted.language",
        )
        .values(conn)
        .await?;
        for (n, id) in found {
            let index = usize::try_from(n - 1).context("bad position")?;
            let (_, term) = chunk.get(index).context("bad position")?;
            ids.insert(term.clone(), id);
        }
    }
    Ok(ids)
}

/// The ID of a term, if it is used anywhere.
pub async fn term_id(conn: &mut AsyncPgConnection, term: &Term) -> Result<Option<i64>, AppError> {
    let (kind, value, datatype, language) = key(term);
    sql(
        "SELECT id FROM terms WHERE literal_hash(value) = literal_hash($1) AND kind = $2::smallint
        AND datatype IS NOT DISTINCT FROM $3 AND language IS NOT DISTINCT FROM $4",
    )
    .bind(value)
    .bind(i32::from(kind))
    .bind(datatype)
    .bind(language)
    .value(conn)
    .await
}

pub async fn term_by_id(conn: &mut AsyncPgConnection, id: i64) -> Result<Term, AppError> {
    let (kind, value, datatype, language): TermKey =
        sql("SELECT jsonb_build_array(kind, value, datatype, language) FROM terms WHERE id = $1")
            .bind(id)
            .value(conn)
            .await?
            .context("unknown term")?;
    Ok(term(kind, value, datatype, language))
}

/// Who makes a change, and on what grounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Author {
    pub user: Option<Uuid>,
    /// `staff`, `import`, `enrichment`, `acquisition` or `system`
    pub origin: &'static str,
}

impl Author {
    pub fn staff(user: Uuid) -> Self {
        Self {
            user: Some(user),
            origin: "staff",
        }
    }

    pub fn system(origin: &'static str) -> Self {
        Self { user: None, origin }
    }
}

#[derive(Debug, Clone)]
pub struct NewEntity {
    pub id: String,
    pub kind: Kind,
    pub state: State,
    /// The work of an instance, or the instance of an item
    pub parent: Option<String>,
    pub digital: bool,
}

#[derive(Debug, Clone)]
pub struct Addition {
    /// Missing for statements in a source graph
    pub owner: Option<String>,
    /// The name of a source graph, or none for the accepted descriptions
    pub graph: Option<String>,
    pub triple: Triple,
}

/// Where a statement comes from.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Evidence {
    pub provider: String,
    #[serde(alias = "sourceRecord")]
    pub source_record: Option<Uuid>,
    #[serde(alias = "sourceIri")]
    pub source_iri: String,
    pub confidence: String,
    /// `accepted`, `edited`, `automatic` or `stated`
    pub decision: String,
}

/// An entity's record in another catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub entity: String,
    pub provider: String,
    pub kind: &'static str,
    pub external_id: String,
    pub source_record: Option<Uuid>,
}

/// Changes that are made together or not at all.
#[derive(Debug, Clone, Default)]
pub struct ChangeSet {
    /// What was done, in a word or two
    pub action: String,
    pub explanation: String,
    pub undoes: Option<i64>,
    pub create: Vec<NewEntity>,
    pub add: Vec<Addition>,
    /// IDs of statements
    pub remove: BTreeSet<i64>,
    pub states: BTreeMap<String, State>,
    /// Entities that become other names for another one
    pub merge: BTreeMap<String, String>,
    /// Instances that move to another work, and items that move to another instance
    pub reparent: BTreeMap<String, String>,
    /// The revisions that the changes are based on
    pub expected: BTreeMap<String, i64>,
    /// Applies to every added statement.
    pub evidence: Option<Evidence>,
    /// What other catalogues call the entities
    pub identities: Vec<Identity>,
    /// Don't ask other catalogues about it.
    pub local_only: bool,
}

impl ChangeSet {
    pub fn new(action: &str) -> Self {
        Self {
            action: action.to_owned(),
            ..Self::default()
        }
    }

    /// Adds statements to an entity's description.
    pub fn state(&mut self, owner: &str, triples: impl IntoIterator<Item = Triple>) {
        self.add.extend(triples.into_iter().map(|triple| Addition {
            owner: Some(owner.to_owned()),
            graph: None,
            triple,
        }));
    }

    /// Creates an entity and returns its ID.
    pub fn entity(&mut self, kind: Kind, state: State, parent: Option<&str>) -> String {
        let id = new_id(kind.letter());
        self.create.push(NewEntity {
            id: id.clone(),
            kind,
            state,
            parent: parent.map(str::to_owned),
            digital: false,
        });
        id
    }

    pub fn is_empty(&self) -> bool {
        self.create.is_empty()
            && self.add.is_empty()
            && self.remove.is_empty()
            && self.states.is_empty()
            && self.merge.is_empty()
            && self.reparent.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Committed {
    pub revision: i64,
    /// Works whose pages or search results may differ now
    pub works: Vec<String>,
}

/// Saves changes. Must run in a transaction, which the caller rolls back on an error.
#[expect(
    clippy::too_many_lines,
    reason = "one step after another, in one transaction"
)]
pub async fn commit(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    change: &ChangeSet,
) -> Result<Committed, AppError> {
    let removed: Vec<i64> = change.remove.iter().copied().collect();
    let removed_owners: Vec<Option<String>> =
        sql("SELECT owner FROM quads WHERE id = ANY ($1) AND removed_in IS NULL")
            .bind(removed.clone())
            .values(conn)
            .await?;
    if removed_owners.len() != removed.len() {
        return Err(AppError::Stale(
            "Someone else has changed this in the meantime.".to_owned(),
        ));
    }
    let created: BTreeSet<&str> = change.create.iter().map(|new| new.id.as_str()).collect();
    let touched: BTreeSet<String> = change
        .add
        .iter()
        .filter_map(|addition| addition.owner.clone())
        .chain(removed_owners.into_iter().flatten())
        .chain(created.iter().map(ToString::to_string))
        .chain(change.states.keys().cloned())
        .chain(
            change
                .merge
                .iter()
                .flat_map(|(a, b)| [a.clone(), b.clone()]),
        )
        .chain(
            change
                .reparent
                .iter()
                .flat_map(|(a, b)| [a.clone(), b.clone()]),
        )
        .collect();
    let existing: Vec<String> = touched
        .iter()
        .filter(|id| !created.contains(id.as_str()))
        .cloned()
        .collect();
    let locked = lock(conn, &existing, change).await?;

    let revision: i64 = sql(
        "INSERT INTO revisions (author, origin, action, explanation, profile, undoes)
        VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(author.user)
    .bind(author.origin)
    .bind(&change.action)
    .bind(&change.explanation)
    .bind(vocabulary::profile())
    .bind(change.undoes)
    .value(conn)
    .await?
    .context("no revision")?;

    let mut first_published = BTreeSet::new();
    let mut publishing: BTreeSet<String> = BTreeSet::new();
    for new in &change.create {
        sql(
            "INSERT INTO entities (id, iri, kind, state, revision, published_at)
            VALUES ($1, $2, $3, $4, $5, CASE WHEN $4 = 'published' THEN now() END)",
        )
        .bind(&new.id)
        .bind(entity_iri(origin, &new.id))
        .bind(new.kind.key())
        .bind(new.state.key())
        .bind(revision)
        .run(conn)
        .await?;
        if new.state == State::Published {
            publishing.insert(new.id.clone());
            if new.kind == Kind::Work {
                first_published.insert(new.id.clone());
            }
        }
    }
    // Parents first, whatever the order they were added in.
    for (kind, table, column) in [
        (Kind::Instance, "instances", "work_id"),
        (Kind::Item, "items", "instance_id"),
    ] {
        for new in change.create.iter().filter(|new| new.kind == kind) {
            sql(format!(
                "INSERT INTO {table} (id, {column}, digital) VALUES ($1, $2, $3)"
            ))
            .bind(&new.id)
            .bind(
                new.parent
                    .clone()
                    .context("an instance or item needs a parent")?,
            )
            .bind(new.digital)
            .run(conn)
            .await?;
        }
    }
    for (id, parent) in &change.reparent {
        let changed = sql("UPDATE instances SET work_id = $2 WHERE id = $1")
            .bind(id)
            .bind(parent)
            .run(conn)
            .await?;
        if changed == 0 {
            sql("UPDATE items SET instance_id = $2 WHERE id = $1")
                .bind(id)
                .bind(parent)
                .run(conn)
                .await?;
        }
    }

    for identity in &change.identities {
        sql("INSERT INTO identity_links (provider, kind, external_id, entity_id, status, source_record_id, decided_by)
            VALUES ($1, $2, $3, $4, 'confirmed', $5, $6) ON CONFLICT DO NOTHING")
        .bind(&identity.provider)
        .bind(identity.kind)
        .bind(&identity.external_id)
        .bind(&identity.entity)
        .bind(identity.source_record)
        .bind(author.user)
        .run(conn)
        .await?;
    }

    let nodes = write_quads(conn, revision, author, change, &removed).await?;

    for entity in &locked {
        let state = change.states.get(&entity.id).copied();
        let merged = change.merge.get(&entity.id);
        let after = merged.map_or(state.unwrap_or(entity.state), |_| State::Merged);
        sql("UPDATE entities SET revision = $2, state = $3, merged_into = $4, updated_at = now(),
                published_at = CASE WHEN $3 = 'published' THEN coalesce(published_at, now()) ELSE published_at END
            WHERE id = $1")
        .bind(&entity.id)
        .bind(revision)
        .bind(after.key())
        .bind(merged.cloned())
        .run(conn)
        .await?;
        if after == State::Published {
            publishing.insert(entity.id.clone());
            if entity.state == State::Draft && entity.kind == Kind::Work {
                first_published.insert(entity.id.clone());
            }
        }
    }
    // Whatever was merged into something that is merged now follows it, so there are no chains.
    for (id, target) in &change.merge {
        sql("UPDATE entities SET merged_into = $2 WHERE merged_into = $1")
            .bind(id)
            .bind(target)
            .run(conn)
            .await?;
    }
    let before: HashMap<&str, &Entity> = locked.iter().map(|e| (e.id.as_str(), e)).collect();
    for id in &touched {
        let old = before.get(id.as_str());
        sql("INSERT INTO entity_revisions (entity_id, revision_id, predecessor, state_before, state_after)
            SELECT id, $2, $3, $4, state FROM entities WHERE id = $1")
        .bind(id)
        .bind(revision)
        .bind(old.map(|old| old.revision))
        .bind(old.map(|old| old.state.key()))
        .run(conn)
        .await?;
    }

    project::project(conn, &nodes).await?;
    sql("UPDATE entities SET resource_id = resource.id FROM resource
        WHERE resource.iri = entities.iri AND entities.id = ANY ($1) AND resource_id IS NULL")
    .bind(touched.iter().cloned().collect::<Vec<_>>())
    .run(conn)
    .await?;
    validate::published(conn, origin, &publishing).await?;

    let works = affected_works(conn, &touched).await?;
    follow_up(conn, author, change, revision, &works, &first_published).await?;
    Ok(Committed { revision, works })
}

/// Locks what will change, in an order that prevents deadlocks, and checks that nobody else changed
/// it first.
async fn lock(
    conn: &mut AsyncPgConnection,
    ids: &[String],
    change: &ChangeSet,
) -> Result<Vec<Entity>, AppError> {
    sql("SELECT id FROM entities WHERE id = ANY ($1) ORDER BY id FOR UPDATE")
        .bind(ids)
        .run(conn)
        .await?;
    let locked: Vec<Entity> = sql(format!("{ENTITY} WHERE id = ANY ($1) ORDER BY id"))
        .bind(ids)
        .all(conn)
        .await?;
    if locked.len() != ids.len() {
        return Err(AppError::NotFound);
    }
    for entity in &locked {
        if let Some(expected) = change.expected.get(&entity.id)
            && *expected != entity.revision
        {
            return Err(AppError::Stale(format!(
                "Someone else has changed {} in the meantime. It is at revision {} now, and your \
                 change was based on {expected}.",
                entity.id, entity.revision
            )));
        }
        if entity.state == State::Merged {
            return Err(AppError::Conflict(format!(
                "{} was merged into {}, so it can’t be changed.",
                entity.id,
                entity.merged_into.as_deref().unwrap_or_default()
            )));
        }
    }
    Ok(locked)
}

/// Returns the nodes at either end of every changed statement in accepted descriptions.
async fn write_quads(
    conn: &mut AsyncPgConnection,
    revision: i64,
    author: Author,
    change: &ChangeSet,
    removed: &[i64],
) -> Result<BTreeSet<i64>, AppError> {
    let mut nodes: BTreeSet<i64> = sql(
        "WITH removed AS (SELECT subject_id, object_id FROM quads JOIN graphs ON graphs.id = graph_id
            WHERE quads.id = ANY ($1) AND graphs.kind = 'accepted')
        SELECT subject_id FROM removed UNION SELECT object_id FROM removed",
    )
    .bind(removed.to_vec())
    .values(conn)
    .await?
    .into_iter()
    .collect();
    sql("UPDATE quads SET removed_in = $2 WHERE id = ANY ($1)")
        .bind(removed.to_vec())
        .bind(revision)
        .run(conn)
        .await?;

    let terms = change.add.iter().flat_map(|addition| {
        let triple = &addition.triple;
        [
            triple.subject.clone().into(),
            triple.predicate.clone().into(),
            triple.object.clone(),
        ]
    });
    let ids = intern(conn, terms).await?;
    let mut by_graph: BTreeMap<&str, Vec<&Addition>> = BTreeMap::new();
    for addition in &change.add {
        let graph = addition.graph.as_deref().unwrap_or(ACCEPTED);
        by_graph.entry(graph).or_default().push(addition);
    }
    let evidence = change.evidence.clone().unwrap_or_else(|| Evidence {
        provider: author.origin.to_owned(),
        confidence: "stated".to_owned(),
        decision: "stated".to_owned(),
        ..Evidence::default()
    });
    for (graph, additions) in by_graph {
        let graph_id: i64 = sql("SELECT id FROM graphs WHERE name = $1")
            .bind(graph)
            .value(conn)
            .await?
            .context("unknown graph")?;
        let id = |term: Term| ids.get(&term).copied().context("a term has no ID");
        for chunk in additions.chunks(5000) {
            let mut columns = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for addition in chunk {
                let triple = &addition.triple;
                let (subject, object) = (
                    id(triple.subject.clone().into())?,
                    id(triple.object.clone())?,
                );
                columns.0.push(subject);
                columns.1.push(id(triple.predicate.clone().into())?);
                columns.2.push(object);
                columns.3.push(addition.owner.clone());
                if graph == ACCEPTED {
                    nodes.extend([subject, object]);
                }
            }
            // In the order given, because titles and contributors are shown in the order of their IDs.
            sql(
                "INSERT INTO quads (graph_id, subject_id, predicate_id, object_id, owner, added_in)
                SELECT $1, s, p, o, owner, $6 FROM unnest($2, $3, $4, $5)
                    WITH ORDINALITY AS new (s, p, o, owner, n) ORDER BY n
                ON CONFLICT DO NOTHING",
            )
            .bind(graph_id)
            .bind(columns.0)
            .bind(columns.1)
            .bind(columns.2)
            .bind(columns.3)
            .bind(revision)
            .run(conn)
            .await?;
        }
    }
    sql("INSERT INTO assertion_evidence (quad_id, provider, source_record_id, source_iri,
            source_revision, retrieved_at, digest, mapping_version, confidence, decision, editor)
        SELECT quads.id, $2, record.id, $4, coalesce(record.source_revision, ''), record.retrieved_at,
            record.digest, $5, $6, $7, $8
        FROM quads LEFT JOIN source_records AS record ON record.id = $3 WHERE added_in = $1")
    .bind(revision)
    .bind(&evidence.provider)
    .bind(evidence.source_record)
    .bind(&evidence.source_iri)
    .bind(vocabulary::profile())
    .bind(&evidence.confidence)
    .bind(&evidence.decision)
    .bind(author.user)
    .run(conn)
    .await?;
    Ok(nodes)
}

/// The works that show something about any of these entities.
pub async fn affected_works(
    conn: &mut AsyncPgConnection,
    ids: &BTreeSet<String>,
) -> Result<Vec<String>, AppError> {
    sql(
        "SELECT id FROM entities WHERE id = ANY ($1) AND kind = 'work'
        UNION SELECT work_id FROM instances WHERE id = ANY ($1)
        UNION SELECT work_id FROM instances JOIN items ON items.instance_id = instances.id
            WHERE items.id = ANY ($1)
        UNION SELECT work_id FROM search_documents
            WHERE agents && $1 OR subjects && $1 OR series && $1",
    )
    .bind(ids.iter().cloned().collect::<Vec<_>>())
    .values(conn)
    .await
}

/// Updates search, and records what has to happen later.
async fn follow_up(
    conn: &mut AsyncPgConnection,
    author: Author,
    change: &ChangeSet,
    revision: i64,
    works: &[String],
    first_published: &BTreeSet<String>,
) -> Result<(), AppError> {
    // Renaming a popular subject can affect thousands. The rest follow within seconds.
    let (now, later) = works.split_at_checked(200).unwrap_or((works, &[]));
    search::reindex(conn, now).await?;
    for works in later.chunks(1000) {
        jobs::enqueue(conn, &jobs::New::of("reindex", json!({ "works": works }))).await?;
    }
    for id in works {
        sql(
            "INSERT INTO events (key, kind, subject, revision) VALUES ($1, $2, $3, $4)
            ON CONFLICT DO NOTHING",
        )
        .bind(format!("work:{id}:{revision}"))
        .bind(if first_published.contains(id) {
            "work.published"
        } else {
            "work.changed"
        })
        .bind(id)
        .bind(revision)
        .run(conn)
        .await?;
    }
    // What the worker adds itself must not make it look for more.
    if author.origin == "acquisition" {
        return Ok(());
    }
    let published: Vec<String> = sql(
        "SELECT id FROM entities WHERE id = ANY ($1) AND kind = 'work' AND state = 'published'",
    )
    .bind(now)
    .values(conn)
    .await?;
    for id in &published {
        jobs::enqueue(
            conn,
            &jobs::New::of("acquire", json!({ "work": id })).once(format!("acquire:{id}")),
        )
        .await?;
    }
    if !change.local_only && author.origin != "enrichment" {
        for id in first_published {
            let job = jobs::New::of("enrich", json!({ "work": id }));
            jobs::enqueue(conn, &job.once(format!("enrich:{id}"))).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_ids_match() {
        let origin: Url = "https://library.example".parse().unwrap();
        let id = new_id('w');
        assert_eq!(id.len(), 12);
        let iri = entity_iri(&origin, &id);
        assert_eq!(iri, format!("https://library.example/id/{id}"));
        assert_eq!(local_id(&origin, &iri), Some(id.as_str()));
        for other in [
            "https://library.example/id/",
            "https://library.example/id/a/b",
            "https://library.example.org/id/w1",
            "https://other.example/id/w1",
        ] {
            assert_eq!(local_id(&origin, other), None, "{other}");
        }
    }
}
