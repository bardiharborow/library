//! People and organizations, apart from the works they contributed to.
//!
//! Functions that change something make several queries, so call them in a transaction.

use diesel::{prelude::*, sql_query, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use uuid::Uuid;

use super::store;
use crate::{
    AppError,
    schema::{agents, contributions, hubs},
};

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = agents, check_for_backend(diesel::pg::Pg))]
pub struct Agent {
    pub id: Uuid,
    /// With the dates
    pub name: String,
    pub dates: String,
    pub uri: String,
    /// What a librarian chose to show. Empty to make it from the name.
    pub preferred_name: String,
    pub display_name: String,
    merged_into: Option<Uuid>,
}

/// Another agent that may be the same one.
#[derive(Debug, Clone, QueryableByName)]
pub struct Alike {
    #[diesel(sql_type = sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = sql_types::Text)]
    pub name: String,
    #[diesel(sql_type = sql_types::BigInt)]
    pub works: i64,
}

/// The contribution that is left of two that became the same.
#[derive(QueryableByName)]
struct Merged {
    #[diesel(sql_type = sql_types::Uuid)]
    id: Uuid,
    /// Whether the other one was the primary one
    #[diesel(sql_type = sql_types::Bool)]
    is_primary: bool,
}

impl Agent {
    /// For the agent's own page.
    pub fn title(&self) -> String {
        with_dates(&self.display_name, &self.dates)
    }
}

pub fn with_dates(name: &str, dates: &str) -> String {
    if dates.is_empty() {
        name.to_owned()
    } else {
        format!("{name}, {dates}")
    }
}

/// Finds an agent, or the one that it was merged into.
pub async fn find(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Agent, AppError> {
    let agent: Agent = agents::table
        .find(id)
        .select(Agent::as_select())
        .first(conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    let Some(id) = agent.merged_into else {
        return Ok(agent);
    };
    Ok(agents::table
        .find(id)
        .select(Agent::as_select())
        .first(conn)
        .await?)
}

/// Lists agents with the same authority record, or with the same name and nothing that tells them
/// apart.
pub async fn alike(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Vec<Alike>, AppError> {
    Ok(sql_query(
        "WITH known AS (
            SELECT *, lower(unaccent(display_name)) AS plain,
                split_part(uri, '/', 3) AS host, regexp_replace(uri, '^https?://', '') AS record
            FROM agents WHERE merged_into IS NULL)
        SELECT other.id, other.name, (
            SELECT count(DISTINCT work_id) FROM contributions WHERE agent_id = other.id) AS works
        FROM known AS this JOIN known AS other ON other.id <> this.id AND other.kind = this.kind
        WHERE this.id = $1
            AND EXISTS (SELECT FROM contributions WHERE agent_id = other.id)
            AND ((this.uri <> '' AND this.record = other.record)
                OR (this.plain = other.plain
                    AND (this.dates = '' OR other.dates = '' OR this.dates = other.dates)
                    -- One authority has one record for each agent.
                    AND (this.uri = '' OR other.uri = '' OR this.host <> other.host)))
        ORDER BY other.name, other.id",
    )
    .bind::<sql_types::Uuid, _>(id)
    .load(conn)
    .await?)
}

/// Lists the agents that were merged into this one.
pub async fn merged(
    conn: &mut AsyncPgConnection,
    id: Uuid,
) -> Result<Vec<(Uuid, String)>, AppError> {
    Ok(agents::table
        .filter(agents::merged_into.eq(id))
        .order((agents::name, agents::id))
        .select((agents::id, agents::name))
        .load(conn)
        .await?)
}

/// Chooses the name to show, or none to make it from the heading.
pub async fn rename(conn: &mut AsyncPgConnection, id: Uuid, name: &str) -> Result<(), AppError> {
    diesel::update(agents::table.find(id))
        .set(agents::preferred_name.eq(name))
        .execute(conn)
        .await?;
    index(conn, id).await
}

/// Moves everything from another agent to this one. The other must be [`alike`].
pub async fn merge(conn: &mut AsyncPgConnection, id: Uuid, other: Uuid) -> Result<(), AppError> {
    // Saving a work also locks its agents, so none is added to the other one meanwhile.
    agents::table
        .filter(agents::id.eq_any([id, other]))
        .order(agents::id)
        .select(agents::id)
        .for_update()
        .load::<Uuid>(conn)
        .await?;
    if !alike(conn, id).await?.iter().any(|alike| alike.id == other) {
        return Err(AppError::Conflict(
            "These no longer look like the same person. Go back and reload the page.".to_owned(),
        ));
    }
    let gone: Vec<Merged> = sql_query(
        "DELETE FROM contributions AS extra USING contributions AS kept
        WHERE extra.agent_id = $2 AND kept.agent_id = $1
            AND extra.work_id = kept.work_id AND extra.role = kept.role
            AND extra.instance_id IS NOT DISTINCT FROM kept.instance_id
        RETURNING kept.id, extra.is_primary",
    )
    .bind::<sql_types::Uuid, _>(id)
    .bind::<sql_types::Uuid, _>(other)
    .load(conn)
    .await?;
    // The works are still listed under the same person.
    let primary = gone
        .iter()
        .filter(|gone| gone.is_primary)
        .map(|gone| gone.id);
    diesel::update(contributions::table.filter(contributions::id.eq_any(primary)))
        .set(contributions::is_primary.eq(true))
        .execute(conn)
        .await?;
    diesel::update(contributions::table.filter(contributions::agent_id.eq(other)))
        .set(contributions::agent_id.eq(id))
        .execute(conn)
        .await?;
    // Hubs with the same title are now the same.
    sql_query(
        "UPDATE works SET hub_id = kept.id FROM hubs AS extra JOIN hubs AS kept USING (title)
        WHERE extra.agent_id = $2 AND kept.agent_id = $1 AND hub_id = extra.id",
    )
    .bind::<sql_types::Uuid, _>(id)
    .bind::<sql_types::Uuid, _>(other)
    .execute(conn)
    .await?;
    sql_query(
        "DELETE FROM hubs AS extra USING hubs AS kept
        WHERE extra.agent_id = $2 AND kept.agent_id = $1 AND extra.title = kept.title",
    )
    .bind::<sql_types::Uuid, _>(id)
    .bind::<sql_types::Uuid, _>(other)
    .execute(conn)
    .await?;
    diesel::update(hubs::table.filter(hubs::agent_id.eq(other)))
        .set(hubs::agent_id.eq(id))
        .execute(conn)
        .await?;
    sql_query(
        "UPDATE agents SET uri = other.uri FROM agents AS other
        WHERE agents.id = $1 AND other.id = $2 AND agents.uri = ''",
    )
    .bind::<sql_types::Uuid, _>(id)
    .bind::<sql_types::Uuid, _>(other)
    .execute(conn)
    .await?;
    diesel::update(agents::table.filter(agents::id.eq(other).or(agents::merged_into.eq(other))))
        .set(agents::merged_into.eq(id))
        .execute(conn)
        .await?;
    index(conn, id).await
}

/// Lets later imports use a merged agent again. Works that were already moved stay.
pub async fn separate(conn: &mut AsyncPgConnection, id: Uuid, other: Uuid) -> Result<(), AppError> {
    let changed = diesel::update(
        agents::table
            .filter(agents::id.eq(other))
            .filter(agents::merged_into.eq(id)),
    )
    .set(agents::merged_into.eq(None::<Uuid>))
    .execute(conn)
    .await?;
    if changed == 0 {
        return Err(AppError::NotFound);
    }
    index(conn, id).await
}

/// Updates searches for all of the agent's works.
async fn index(conn: &mut AsyncPgConnection, id: Uuid) -> Result<(), AppError> {
    let works: Vec<Uuid> = contributions::table
        .filter(contributions::agent_id.eq(id))
        .select(contributions::work_id)
        .distinct()
        .order(contributions::work_id)
        .load(conn)
        .await?;
    for work in works {
        store::index(conn, work).await?;
    }
    Ok(())
}
