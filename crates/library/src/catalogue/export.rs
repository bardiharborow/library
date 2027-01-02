//! Descriptions for other programs. Members only get what they may see on pages.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use diesel_async::AsyncPgConnection;
use oxrdf::{NamedNode, NamedOrBlankNode, Quad, Term};
use url::Url;

use crate::{
    AppError,
    graph::{self, Entity, Kind, State, Stored, local_id},
    rdf::{bf, iri, rdf_type},
    sql::sql,
};

/// Whether someone may know about a resource.
pub async fn is_visible(
    conn: &mut AsyncPgConnection,
    entity: &Entity,
    librarian: bool,
) -> Result<bool, AppError> {
    if librarian {
        return Ok(true);
    }
    Ok(visible(conn, std::slice::from_ref(&entity.id))
        .await?
        .contains(&entity.id))
}

/// Those of the resources that members may know about. Names and subjects are only known through the
/// works that use them.
pub async fn visible(
    conn: &mut AsyncPgConnection,
    ids: &[String],
) -> Result<BTreeSet<String>, AppError> {
    let ids: Vec<String> = sql(
        "SELECT id FROM entities WHERE id = ANY ($1) AND state = 'published' AND CASE kind
            WHEN 'work' THEN id IN (SELECT work_id FROM member_works)
            WHEN 'instance' THEN EXISTS (SELECT FROM instances JOIN member_works USING (work_id) WHERE instances.id = entities.id)
            WHEN 'item' THEN EXISTS (SELECT FROM items JOIN instances ON instances.id = instance_id
                JOIN entities AS edition ON edition.id = instance_id AND edition.state = 'published'
                JOIN member_works USING (work_id) WHERE items.id = entities.id)
            WHEN 'location' THEN true
            ELSE EXISTS (SELECT FROM search_documents JOIN member_works USING (work_id)
                    WHERE ARRAY[entities.id] && agents OR ARRAY[entities.id] && subjects OR ARRAY[entities.id] && series)
                OR entities.id = (SELECT value #>> '{}' FROM settings WHERE key = 'organization')
        END",
    )
    .bind(ids)
    .values(conn)
    .await?;
    Ok(ids.into_iter().collect())
}

/// The description of a resource with everything that only exists for it.
pub async fn describe(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    entity: &Entity,
    librarian: bool,
) -> Result<Vec<Quad>, AppError> {
    let stored = graph::load(conn, std::slice::from_ref(&entity.id)).await?;
    if librarian {
        return Ok(stored.into_iter().map(|stored| stored.quad).collect());
    }
    for_members(conn, origin, stored).await
}

/// Leaves out what members may not know: links to hidden things, and numbers that staff work with.
async fn for_members(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    stored: Vec<Stored>,
) -> Result<Vec<Quad>, AppError> {
    let linked: BTreeSet<String> = stored
        .iter()
        .flat_map(|stored| {
            let subject = match &stored.quad.subject {
                NamedOrBlankNode::NamedNode(node) => local_id(origin, node.as_str()),
                NamedOrBlankNode::BlankNode(_) => None,
            };
            let object = match &stored.quad.object {
                Term::NamedNode(node) => local_id(origin, node.as_str()),
                _ => None,
            };
            [subject.map(str::to_owned), object.map(str::to_owned)]
        })
        .flatten()
        .collect();
    let visible = visible(conn, &linked.iter().cloned().collect::<Vec<_>>()).await?;
    let hidden =
        |node: &NamedNode| local_id(origin, node.as_str()).is_some_and(|id| !visible.contains(id));
    // Barcodes, and notes with a type of their own, such as on where a book was bought
    let private: HashSet<Term> = stored
        .iter()
        .filter(|stored| {
            stored.quad.predicate == rdf_type()
                && ["Barcode", "ImmediateAcquisition", "AdminMetadata"]
                    .iter()
                    .any(|class| stored.quad.object == Term::from(bf(class)))
        })
        .map(|stored| stored.quad.subject.clone().into())
        .collect();
    let mut dropped = private;
    // What hangs on something that is left out is left out too.
    loop {
        let before = dropped.len();
        for stored in &stored {
            if dropped.contains(&Term::from(stored.quad.subject.clone()))
                && matches!(stored.quad.object, Term::BlankNode(_))
            {
                dropped.insert(stored.quad.object.clone());
            }
        }
        if dropped.len() == before {
            break;
        }
    }
    let kept = stored.into_iter().map(|stored| stored.quad).filter(|quad| {
        let about_hidden =
            matches!(&quad.subject, NamedOrBlankNode::NamedNode(node) if hidden(node));
        let to_hidden = matches!(&quad.object, Term::NamedNode(node) if hidden(node));
        !about_hidden
            && !to_hidden
            && !dropped.contains(&Term::from(quad.subject.clone()))
            && !dropped.contains(&quad.object)
    });
    Ok(kept.collect())
}

/// A work with its editions, copies and everything that they refer to, for exporting one book.
pub async fn book(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    work: &str,
) -> Result<Vec<Quad>, AppError> {
    let mut owners: Vec<String> = sql(
        "SELECT $1 UNION SELECT id FROM instances WHERE work_id = $1
        UNION SELECT items.id FROM items JOIN instances ON instances.id = instance_id WHERE work_id = $1",
    )
    .bind(work)
    .values(conn)
    .await?;
    let stored = graph::load(conn, &owners).await?;
    let linked: BTreeSet<String> = stored
        .iter()
        .filter_map(|stored| match &stored.quad.object {
            Term::NamedNode(node) => local_id(origin, node.as_str()).map(str::to_owned),
            _ => None,
        })
        .filter(|id| !owners.contains(id))
        .collect();
    owners = linked.into_iter().collect();
    let more = graph::load(conn, &owners).await?;
    // Other works are only named by their addresses.
    let others: BTreeMap<String, Kind> = {
        let mut kinds = BTreeMap::new();
        for id in &owners {
            if let Some(entity) = graph::find(conn, id).await? {
                kinds.insert(id.clone(), entity.kind);
            }
        }
        kinds
    };
    let more = more.into_iter().filter(|stored| {
        stored
            .owner
            .as_ref()
            .and_then(|owner| others.get(owner))
            .is_some_and(|kind| !matches!(kind, Kind::Work | Kind::Instance | Kind::Item))
    });
    Ok(stored
        .into_iter()
        .chain(more)
        .map(|stored| stored.quad)
        .collect())
}

/// Where an address leads after merges.
pub async fn resolve(conn: &mut AsyncPgConnection, id: &str) -> Result<Entity, AppError> {
    let entity = graph::get(conn, id).await?;
    match (&entity.state, &entity.merged_into) {
        (State::Merged, Some(target)) => graph::get(conn, target).await,
        _ => Ok(entity),
    }
}

/// How a derived file states where it comes from.
pub fn derived_from(subject: &NamedNode, source: &str) -> Option<oxrdf::Triple> {
    let source = NamedNode::new(source).ok()?;
    Some(oxrdf::Triple::new(
        subject.clone(),
        iri("http://www.w3.org/ns/prov#", "wasDerivedFrom"),
        source,
    ))
}

/// Which records of other catalogues the library's descriptions are based on, in a graph of its own.
pub async fn provenance(conn: &mut AsyncPgConnection) -> Result<Vec<Quad>, AppError> {
    let pairs: Vec<(String, String)> = sql(
        "SELECT DISTINCT jsonb_build_array(iri, source_iri) FROM assertion_evidence e JOIN quads ON quads.id = quad_id
        JOIN entities ON entities.id = quads.owner WHERE source_iri <> '' AND removed_in IS NULL",
    )
    .values(conn)
    .await?;
    let graph = NamedNode::new_unchecked("urn:library:graph:evidence");
    Ok(pairs
        .into_iter()
        .filter_map(|(entity, source)| {
            Some(derived_from(&NamedNode::new(entity).ok()?, &source)?.in_graph(graph.clone()))
        })
        .collect())
}
