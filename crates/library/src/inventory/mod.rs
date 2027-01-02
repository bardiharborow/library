//! Copies on shelves. Each command changes the copy's description and its row here together, and adds
//! a movement to its history.

pub mod barcode;
pub mod batch;
pub mod copies;
pub mod locations;
pub mod stocktake;

use diesel_async::AsyncPgConnection;
use oxrdf::NamedNode;
use serde_json::json;
use url::Url;

use crate::{
    AppError,
    graph::{self, Author, ChangeSet, Kind, State, entity_iri},
    rdf::{bf, label, rdf_type, text, triple},
    sql::sql,
};

/// Only one change to shelves, copies or the catalogue's names happens at a time.
pub(crate) async fn take_turns(conn: &mut AsyncPgConnection) -> Result<(), AppError> {
    sql("SELECT pg_advisory_xact_lock(7236402)")
        .run(conn)
        .await?;
    Ok(())
}

/// The organization that holds the copies. It gets an address when the first copy is added.
pub async fn organization(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    name: &str,
) -> Result<NamedNode, AppError> {
    let known: Option<String> =
        sql("SELECT value #>> '{}' FROM settings WHERE key = 'organization'")
            .value(conn)
            .await?;
    if let Some(id) = known {
        return Ok(NamedNode::new_unchecked(entity_iri(origin, &id)));
    }
    let mut change = ChangeSet::new("add the library");
    let id = change.entity(Kind::Agent, State::Published, None);
    let node = NamedNode::new_unchecked(entity_iri(origin, &id));
    change.state(
        &id,
        [
            triple(node.clone(), rdf_type(), bf("Organization")),
            triple(node.clone(), label(), text(name, "")),
        ],
    );
    graph::commit(conn, origin, author, &change).await?;
    sql("INSERT INTO settings (key, value) VALUES ('organization', $1)")
        .bind(json!(id))
        .run(conn)
        .await?;
    Ok(node)
}
