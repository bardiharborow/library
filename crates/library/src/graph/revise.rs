//! Undoing, merging, splitting and retiring. Each is a new revision, so nothing is ever lost.

use std::collections::BTreeMap;

use diesel_async::AsyncPgConnection;
use oxrdf::{NamedNode, Term, Triple};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{
    Addition, Author, ChangeSet, Committed, Kind, State, changes, commit, entity_iri, get_active,
    load, references,
};
use crate::{
    AppError,
    rdf::{bf, rdf_type},
    sql::sql,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Revision {
    pub id: i64,
    pub created_at: String,
    pub author: Option<String>,
    pub origin: String,
    pub action: String,
    pub explanation: String,
    pub undoes: Option<i64>,
    pub state_after: String,
}

/// An entity's revisions, newest first.
pub async fn history(conn: &mut AsyncPgConnection, id: &str) -> Result<Vec<Revision>, AppError> {
    sql("SELECT revisions.id, revisions.created_at, users.name AS author, origin, action,
            explanation, undoes, state_after
        FROM entity_revisions JOIN revisions ON revisions.id = revision_id
        LEFT JOIN users ON users.id = author WHERE entity_id = $1 ORDER BY revisions.id DESC LIMIT 500")
    .bind(id)
    .all(conn)
    .await
}

/// Reverses a revision, unless later ones built on it.
pub async fn undo(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    revision: i64,
    explanation: &str,
) -> Result<Committed, AppError> {
    #[derive(Deserialize)]
    struct Entry {
        entity_id: String,
        state_before: Option<State>,
        state_after: State,
        state: State,
        kind: Kind,
        /// Whether the row in `copies` has to be changed as well
        managed: bool,
    }
    let entries: Vec<Entry> = sql(
        "SELECT entity_id, state_before, state_after, entities.state, kind,
            entity_id IN (SELECT id FROM copies) OR entity_id IN (SELECT id FROM locations) AS managed
        FROM entity_revisions JOIN entities ON entities.id = entity_id WHERE revision_id = $1",
    )
    .bind(revision)
    .all(conn)
    .await?;
    if entries.is_empty() {
        return Err(AppError::NotFound);
    }
    if entries.iter().any(|entry| entry.managed) {
        return Err(AppError::Conflict(
            "Copies and shelves are changed under Inventory, which keeps its own history."
                .to_owned(),
        ));
    }
    if entries
        .iter()
        .any(|entry| entry.state_after == State::Merged)
    {
        return Err(AppError::Conflict(
            "A merge can’t be undone. Split the edition instead.".to_owned(),
        ));
    }
    let later =
        || AppError::Conflict("Later changes depend on this one. Undo those first.".to_owned());
    let mut change = ChangeSet::new("undo");
    change.undoes = Some(revision);
    explanation.clone_into(&mut change.explanation);
    for stored in changes(conn, revision, true).await? {
        change.remove.insert(stored.id);
    }
    // Those that are gone by now were replaced since.
    let current: i64 = sql("SELECT count(*) FROM quads WHERE added_in = $1 AND removed_in IS NULL")
        .bind(revision)
        .value(conn)
        .await?
        .unwrap_or_default();
    if i64::try_from(change.remove.len()).is_ok_and(|all| all != current) {
        return Err(later());
    }
    for stored in changes(conn, revision, false).await? {
        let triple = stored.triple();
        change.add.push(Addition {
            owner: stored.owner,
            graph: match stored.quad.graph_name {
                oxrdf::GraphName::NamedNode(name) => Some(name.into_string()),
                _ => None,
            },
            triple,
        });
    }
    for entry in entries {
        if entry.state != entry.state_after {
            return Err(later());
        }
        match entry.state_before {
            // IDs are never used again, so what was created is retired instead of deleted. Its
            // description stays as well.
            None => {
                if matches!(entry.kind, Kind::Work | Kind::Instance) {
                    refuse_in_use(conn, &entry.entity_id).await?;
                }
                let owned = load(conn, std::slice::from_ref(&entry.entity_id)).await?;
                for stored in owned {
                    change.remove.remove(&stored.id);
                }
                change.states.insert(entry.entity_id, State::Retired);
            }
            Some(before) if before != entry.state_after => {
                change.states.insert(entry.entity_id, before);
            }
            Some(_) => {}
        }
    }
    commit(conn, origin, author, &change).await
}

/// Works and editions can't go while the library has copies or files of them.
async fn refuse_in_use(conn: &mut AsyncPgConnection, id: &str) -> Result<(), AppError> {
    let held: i64 = sql(
        "SELECT count(*) FROM items JOIN instances ON instances.id = instance_id
            LEFT JOIN copies ON copies.id = items.id LEFT JOIN assets ON assets.item_id = items.id
        WHERE (instances.id = $1 OR work_id = $1)
            AND (copies.state <> 'withdrawn' OR assets.state = 'active')",
    )
    .bind(id)
    .value(conn)
    .await?
    .unwrap_or_default();
    if held > 0 {
        return Err(AppError::Conflict(format!(
            "The library still has {held} copies or files of this. Withdraw them first."
        )));
    }
    Ok(())
}

/// Hides something that the library no longer needs to describe.
pub async fn retire(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    id: &str,
    revision: Option<i64>,
    explanation: &str,
) -> Result<Committed, AppError> {
    let entity = super::get(conn, id).await?;
    match entity.kind {
        Kind::Item | Kind::Location => {
            return Err(AppError::Conflict(
                "Change copies and shelves under Inventory.".to_owned(),
            ));
        }
        Kind::Work | Kind::Instance => refuse_in_use(conn, id).await?,
        _ => {
            let uses = references(conn, &entity.iri, 1).await?;
            if !uses.is_empty() {
                return Err(AppError::Conflict(
                    "Other descriptions still refer to this. Merge it into another one instead."
                        .to_owned(),
                ));
            }
        }
    }
    let mut change = ChangeSet::new("retire");
    explanation.clone_into(&mut change.explanation);
    change.states.insert(id.to_owned(), State::Retired);
    change
        .expected
        .extend(revision.map(|revision| (id.to_owned(), revision)));
    if entity.kind == Kind::Work {
        let instances: Vec<String> =
            sql("SELECT instances.id FROM instances JOIN entities USING (id)
            WHERE work_id = $1 AND state IN ('draft', 'published')")
            .bind(id)
            .values(conn)
            .await?;
        change
            .states
            .extend(instances.into_iter().map(|id| (id, State::Retired)));
    }
    commit(conn, origin, author, &change).await
}

/// What merging would do, to show before it happens.
#[derive(Debug, Clone, Serialize)]
pub struct MergePreview {
    /// Statements elsewhere that will refer to the other one
    pub links: usize,
    /// Editions or copies that will move
    pub children: Vec<String>,
    /// Collections that the result will be in as well
    pub collections: Vec<String>,
}

pub async fn preview_merge(
    conn: &mut AsyncPgConnection,
    from: &str,
    into: &str,
) -> Result<MergePreview, AppError> {
    let source = check_merge(conn, from, into).await?;
    Ok(MergePreview {
        links: references(conn, &source.iri, 100_000).await?.len(),
        children: children(conn, from).await?,
        collections: sql(
            "SELECT name FROM collections JOIN collection_works ON collection_id = id
            WHERE work_id = $1 ORDER BY name",
        )
        .bind(from)
        .values(conn)
        .await?,
    })
}

async fn children(conn: &mut AsyncPgConnection, id: &str) -> Result<Vec<String>, AppError> {
    sql("SELECT id FROM instances WHERE work_id = $1
        UNION ALL SELECT id FROM items WHERE instance_id = $1 ORDER BY id")
    .bind(id)
    .values(conn)
    .await
}

async fn check_merge(
    conn: &mut AsyncPgConnection,
    from: &str,
    into: &str,
) -> Result<super::Entity, AppError> {
    if from == into {
        return Err(AppError::Validation(
            "Choose another record to merge this into.".to_owned(),
        ));
    }
    let source = super::get(conn, from).await?;
    if matches!(source.kind, Kind::Item | Kind::Location) {
        return Err(AppError::Conflict(
            "Copies and shelves are real things, so they can’t be merged.".to_owned(),
        ));
    }
    get_active(conn, from, source.kind).await?;
    match get_active(conn, into, source.kind).await {
        Ok(target) if target.state != State::Retired => Ok(source),
        Ok(_) => Err(AppError::Conflict(
            "The other record is retired.".to_owned(),
        )),
        Err(AppError::NotFound) => Err(AppError::Validation(format!(
            "There is no {} with the ID {into}.",
            source.kind.label().to_lowercase()
        ))),
        Err(error) => Err(error),
    }
}

/// Turns a duplicate into another name for the record to keep. What is only in the duplicate's own
/// description stays in its history.
pub async fn merge(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    from: &str,
    into: &str,
    expected: BTreeMap<String, i64>,
    explanation: &str,
) -> Result<Committed, AppError> {
    let source = check_merge(conn, from, into).await?;
    let target = NamedNode::new_unchecked(entity_iri(origin, into));
    let mut change = ChangeSet::new("merge");
    explanation.clone_into(&mut change.explanation);
    change.expected = expected;
    change.merge.insert(from.to_owned(), into.to_owned());
    // Its own statements aren't current any more.
    for stored in load(conn, &[from.to_owned()]).await? {
        let triple = stored.triple();
        change.remove.insert(stored.id);
        // A link that only this end states mustn't be lost.
        if let Some(moved) = moved_link(&triple, &source.node(), &target)
            && let Term::NamedNode(object) = &moved.object
            && super::local_id(origin, object.as_str()).is_some_and(|id| id != into)
        {
            change.state(into, [moved]);
        }
    }
    for stored in references(conn, &source.iri, 100_000).await? {
        // Links between the two would point from the target to itself.
        if stored.owner.as_deref() == Some(from) {
            continue;
        }
        change.remove.insert(stored.id);
        let mut triple = stored.triple();
        if triple.subject == target.clone().into() {
            continue;
        }
        triple.object = target.clone().into();
        change.add.push(Addition {
            owner: stored.owner,
            graph: None,
            triple,
        });
    }
    for child in children(conn, from).await? {
        change.reparent.insert(child, into.to_owned());
    }
    // Decisions about the duplicate apply to what it became. In particular, restrictions stay.
    for query in [
        "INSERT INTO collection_works (collection_id, work_id)
            SELECT collection_id, $2 FROM collection_works WHERE work_id = $1 ON CONFLICT DO NOTHING",
        "INSERT INTO suppressions (scope, work_id, reason, version, starts_at, ends_at, created_by)
            SELECT scope, $2, reason, version, starts_at, ends_at, created_by
            FROM current_suppressions WHERE work_id = $1",
        "DELETE FROM identity_links AS old WHERE entity_id = $1 AND EXISTS (SELECT FROM identity_links
            WHERE entity_id = $2 AND provider = old.provider AND kind = old.kind AND external_id = old.external_id)",
        "UPDATE identity_links SET entity_id = $2 WHERE entity_id = $1",
    ] {
        sql(query).bind(from).bind(into).run(conn).await?;
    }
    sql("UPDATE targets SET state = 'suppressed', reason = 'The work was merged into ' || $2 WHERE work_id = $1")
        .bind(from)
        .bind(into)
        .run(conn)
        .await?;
    commit(conn, origin, author, &change).await
}

/// A statement of the duplicate's that links it to another of the library's entities, restated for
/// the record to keep.
fn moved_link(triple: &Triple, from: &NamedNode, into: &NamedNode) -> Option<Triple> {
    let moved = triple.subject == from.clone().into()
        && triple.predicate != rdf_type()
        && [
            bf("hasInstance"),
            bf("hasItem"),
            bf("hasExpression"),
            bf("hasPart"),
        ]
        .contains(&triple.predicate);
    moved.then(|| {
        Triple::new(
            into.clone(),
            triple.predicate.clone(),
            triple.object.clone(),
        )
    })
}

/// Gives an edition that was grouped by mistake a work of its own. `title` describes the new work.
pub async fn split_work(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    instance: &str,
    title: Vec<Triple>,
    into: Option<&str>,
    explanation: &str,
) -> Result<(String, Committed), AppError> {
    let entity = get_active(conn, instance, Kind::Instance).await?;
    let old: String = sql("SELECT work_id FROM instances WHERE id = $1")
        .bind(instance)
        .value(conn)
        .await?
        .ok_or(AppError::NotFound)?;
    let mut change = ChangeSet::new("split");
    explanation.clone_into(&mut change.explanation);
    let work = if let Some(into) = into {
        get_active(conn, into, Kind::Work).await?;
        into.to_owned()
    } else {
        let work = change.entity(Kind::Work, entity.state, None);
        let node = NamedNode::new_unchecked(entity_iri(origin, &work));
        let title = title.into_iter().map(|mut triple| {
            // The caller doesn't know the address of the new work yet.
            if triple.subject == placeholder().into() {
                triple.subject = node.clone().into();
            }
            triple
        });
        change.state(&work, title);
        work
    };
    if work == old {
        return Err(AppError::Validation(
            "The edition already belongs to that work.".to_owned(),
        ));
    }
    change.reparent.insert(instance.to_owned(), work.clone());
    let old_node = NamedNode::new_unchecked(entity_iri(origin, &old));
    for stored in load(conn, &[instance.to_owned(), old.clone()]).await? {
        let (subject, object) = (&stored.quad.subject, &stored.quad.object);
        let forward = *subject == entity.node().into()
            && stored.quad.predicate == bf("instanceOf")
            && *object == old_node.clone().into();
        let backward = *subject == old_node.clone().into()
            && stored.quad.predicate == bf("hasInstance")
            && *object == entity.node().into();
        if forward || backward {
            change.remove.insert(stored.id);
        }
    }
    let node = NamedNode::new_unchecked(entity_iri(origin, &work));
    change.state(
        instance,
        [Triple::new(entity.node(), bf("instanceOf"), node)],
    );
    let committed = commit(conn, origin, author, &change).await?;
    Ok((work, committed))
}

/// Stands for an entity that doesn't have an address yet.
pub fn placeholder() -> NamedNode {
    NamedNode::new_unchecked("urn:library:new")
}

/// Moves copies to another edition of the library's.
pub async fn move_items(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    items: &[String],
    into: &str,
    explanation: &str,
) -> Result<Committed, AppError> {
    get_active(conn, into, Kind::Instance).await?;
    let mut change = ChangeSet::new("reassign copies");
    explanation.clone_into(&mut change.explanation);
    let target = NamedNode::new_unchecked(entity_iri(origin, into));
    for item in items {
        let entity = get_active(conn, item, Kind::Item).await?;
        for stored in references(conn, &entity.iri, 1000).await? {
            if stored.quad.predicate == bf("hasItem") {
                change.remove.insert(stored.id);
            }
        }
        for stored in load(conn, std::slice::from_ref(item)).await? {
            if stored.quad.predicate == bf("itemOf") {
                change.remove.insert(stored.id);
            }
        }
        change.state(
            item,
            [Triple::new(entity.node(), bf("itemOf"), target.clone())],
        );
        change.reparent.insert(item.clone(), into.to_owned());
    }
    commit(conn, origin, author, &change).await
}
