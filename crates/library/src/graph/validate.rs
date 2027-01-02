//! What has to be right before something is published. Drafts can be incomplete.

use std::collections::BTreeSet;

use diesel_async::AsyncPgConnection;
use oxrdf::{Graph, NamedNode};
use serde::Deserialize;
use url::Url;

use super::{Kind, entity_iri, load};
use crate::{
    AppError,
    error::FieldError,
    rdf::{iri, rdf_type, shacl},
    sql::sql,
};

#[derive(Deserialize)]
struct Row {
    id: String,
    kind: Kind,
    /// The work of an instance, or the instance of an item
    parent: Option<String>,
    physical: bool,
}

/// Checks entities, and returns what is wrong with them.
pub async fn check(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    ids: &BTreeSet<String>,
) -> Result<Vec<shacl::Violation>, AppError> {
    let rows: Vec<Row> = sql(
        "SELECT entities.id, kind, coalesce(work_id, instance_id) AS parent,
            items.id IS NOT NULL AND NOT items.digital AS physical
        FROM entities LEFT JOIN instances ON instances.id = entities.id
        LEFT JOIN items ON items.id = entities.id WHERE entities.id = ANY ($1)",
    )
    .bind(ids.iter().cloned().collect::<Vec<_>>())
    .all(conn)
    .await?;
    let parents = rows.iter().filter_map(|row| row.parent.clone());
    let owners: BTreeSet<String> = ids.iter().cloned().chain(parents).collect();
    let mut graph: Graph = load(conn, &owners.into_iter().collect::<Vec<_>>())
        .await?
        .iter()
        .map(super::Stored::triple)
        .collect();
    let profile = |name: &str| iri(shacl::PROFILE, name);
    for row in &rows {
        let node = NamedNode::new_unchecked(entity_iri(origin, &row.id));
        let mut add = |class: &str| {
            graph.insert(&oxrdf::Triple::new(
                node.clone(),
                rdf_type(),
                profile(class),
            ));
        };
        match row.kind {
            Kind::Work => add("ManagedWork"),
            Kind::Instance => add("ManagedInstance"),
            Kind::Item => {
                add("ManagedItem");
                if row.physical {
                    add("ManagedPhysicalItem");
                }
            }
            _ => {}
        }
        if let (Kind::Instance, Some(parent)) = (row.kind, &row.parent) {
            let parent = NamedNode::new_unchecked(entity_iri(origin, parent));
            graph.insert(&oxrdf::Triple::new(node, profile("primaryWork"), parent));
        }
    }
    Ok(shacl::LOCAL.validate(&graph))
}

/// Refuses a change that would publish something incomplete.
pub async fn published(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    ids: &BTreeSet<String>,
) -> Result<(), AppError> {
    if ids.is_empty() {
        return Ok(());
    }
    let violations = check(conn, origin, ids).await?;
    if violations.is_empty() {
        return Ok(());
    }
    Err(AppError::Invalid {
        message: "This can’t be published yet.".to_owned(),
        fields: violations
            .into_iter()
            .map(|v| FieldError {
                path: v.path,
                message: v.message,
            })
            .collect(),
    })
}
