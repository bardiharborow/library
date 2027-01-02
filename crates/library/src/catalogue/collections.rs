//! Lists of works that librarians put together. One that is only for librarians hides its works from
//! everyone else, whatever other collections they are in.

use diesel_async::AsyncPgConnection;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use super::record::clean;
use crate::{AppError, auth::change_event, graph::random_id, sql::sql};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub description: String,
    pub librarians_only: bool,
    /// How many works are in it that this person may see
    pub works: i64,
}

/// Collections that someone may know about, by name.
pub async fn list(
    conn: &mut AsyncPgConnection,
    librarian: bool,
) -> Result<Vec<Collection>, AppError> {
    sql("SELECT id, name, description, librarians_only, (SELECT count(*) FROM collection_works
            WHERE collection_id = id AND ($1 OR work_id IN (SELECT work_id FROM member_works))) AS works
        FROM collections WHERE $1 OR NOT librarians_only ORDER BY search_key(name), id")
    .bind(librarian)
    .all(conn)
    .await
}

pub async fn get(
    conn: &mut AsyncPgConnection,
    id: &str,
    librarian: bool,
) -> Result<Collection, AppError> {
    let all = list(conn, librarian).await?;
    all.into_iter()
        .find(|collection| collection.id == id)
        .ok_or(AppError::NotFound)
}

/// The collections of a work that someone may know about.
pub async fn of_work(
    conn: &mut AsyncPgConnection,
    work: &str,
    librarian: bool,
) -> Result<Vec<Collection>, AppError> {
    let ids: Vec<String> = sql("SELECT collection_id FROM collection_works WHERE work_id = $1")
        .bind(work)
        .values(conn)
        .await?;
    let mut all = list(conn, librarian).await?;
    all.retain(|collection| ids.contains(&collection.id));
    Ok(all)
}

/// Adds a collection, or changes the one with this ID. Must run in a transaction.
pub async fn save(
    conn: &mut AsyncPgConnection,
    user: Uuid,
    id: Option<&str>,
    name: &str,
    description: &str,
    librarians_only: bool,
) -> Result<String, AppError> {
    let (name, description) = (clean(name, false), clean(description, true));
    if name.is_empty() || name.chars().count() > 200 {
        return Err(AppError::field(
            "name",
            "Enter a name with up to 200 characters.",
        ));
    }
    let id = id.map_or_else(|| format!("k{}", random_id(11)), str::to_owned);
    sql(
        "INSERT INTO collections (id, name, description, librarians_only) VALUES ($1, $2, $3, $4)
        ON CONFLICT (id) DO UPDATE SET (name, description, librarians_only) =
            (excluded.name, excluded.description, excluded.librarians_only)",
    )
    .bind(&id)
    .bind(name)
    .bind(description)
    .bind(librarians_only)
    .run(conn)
    .await?;
    let detail = json!({ "collection": id, "librariansOnly": librarians_only });
    change_event(conn, user, "collection saved", detail).await?;
    Ok(id)
}

/// Deletes a collection. Its works stay. Must run in a transaction.
pub async fn delete(conn: &mut AsyncPgConnection, user: Uuid, id: &str) -> Result<(), AppError> {
    let hidden: Option<bool> = sql("DELETE FROM collections WHERE id = $1 AND NOT (librarians_only
        AND EXISTS (SELECT FROM collection_works WHERE collection_id = id)) RETURNING librarians_only")
        .bind(id)
        .value(conn)
        .await?;
    if hidden.is_none() {
        get(conn, id, true).await?;
        return Err(AppError::Conflict(
            "This collection hides its works from members. Take them out of it first, so that you see which ones they will find.".to_owned(),
        ));
    }
    change_event(
        conn,
        user,
        "collection deleted",
        json!({ "collection": id }),
    )
    .await
}

/// Puts a work in exactly these collections. Must run in a transaction.
pub async fn assign(
    conn: &mut AsyncPgConnection,
    user: Uuid,
    work: &str,
    ids: &[String],
) -> Result<(), AppError> {
    sql("SELECT id FROM entities WHERE id = $1 AND kind = 'work' FOR UPDATE")
        .bind(work)
        .value_locked::<String>(conn)
        .await?
        .ok_or(AppError::NotFound)?;
    let removed =
        sql("DELETE FROM collection_works WHERE work_id = $1 AND collection_id <> ALL ($2)")
            .bind(work)
            .bind(ids)
            .run(conn)
            .await?;
    let added = sql("INSERT INTO collection_works (work_id, collection_id)
        SELECT $1, id FROM collections WHERE id = ANY ($2) ON CONFLICT DO NOTHING")
    .bind(work)
    .bind(ids)
    .run(conn)
    .await?;
    if added + removed > 0 {
        change_event(
            conn,
            user,
            "collections changed",
            json!({ "work": work, "collections": ids }),
        )
        .await?;
    }
    Ok(())
}
