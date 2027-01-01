//! Keeps records in the database.
//!
//! Functions that change something make several queries, so call them in a transaction.

use std::collections::{BTreeMap, HashMap};

use diesel::{dsl::sql, prelude::*, sql_query, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{Candidate, Contributor, Field, Identifier, Record, Subject, record};
use crate::{
    AppError,
    schema::{
        agents, contributions, covers, identifiers, instances, items, source_records, subjects,
        work_subjects, works,
    },
};

/// The source of values that a librarian typed.
pub const MANUAL: &str = "manual";

/// Where each field's value came from, by [`Field::key`].
pub type Sources = BTreeMap<String, String>;

/// A record with its place in the database.
#[derive(Debug, Clone)]
pub struct Stored {
    pub instance_id: i64,
    pub work_id: i64,
    /// For links
    pub instance_uuid: Uuid,
    pub work_uuid: Uuid,
    /// The UUID of its picture
    pub cover: Option<Uuid>,
    pub record: Record,
    pub sources: Sources,
}

#[derive(Queryable, Selectable, Identifiable, Insertable, AsChangeset)]
#[diesel(table_name = works, check_for_backend(diesel::pg::Pg))]
struct WorkRow {
    #[diesel(skip_insertion)]
    id: i64,
    title: String,
    subtitle: String,
    language: String,
    summary: String,
    lcc: String,
    ddc: String,
    sources: Value,
}

#[derive(Queryable, Selectable, Identifiable, Insertable, AsChangeset)]
#[diesel(table_name = instances, check_for_backend(diesel::pg::Pg))]
struct InstanceRow {
    #[diesel(skip_insertion)]
    id: i64,
    work_id: i64,
    responsibility: String,
    edition: String,
    publisher: String,
    place: String,
    published: String,
    extent: String,
    carrier: String,
    series: String,
    sources: Value,
}

impl WorkRow {
    fn new(id: i64, record: &Record, sources: &Sources) -> Self {
        let record = record.clone();
        Self {
            id,
            title: record.title,
            subtitle: record.subtitle,
            language: record.language,
            summary: record.summary,
            lcc: record.lcc,
            ddc: record.ddc,
            sources: sources_of(&Field::WORK, sources),
        }
    }
}

impl InstanceRow {
    fn new(id: i64, work_id: i64, record: &Record, sources: &Sources) -> Self {
        let record = record.clone();
        Self {
            id,
            work_id,
            responsibility: record.responsibility,
            edition: record.edition,
            publisher: record.publisher,
            place: record.place,
            published: record.published,
            extent: record.extent,
            carrier: record.carrier,
            series: record.series,
            sources: sources_of(&Field::INSTANCE, sources),
        }
    }
}

fn sources_of(fields: &[Field], sources: &Sources) -> Value {
    fields
        .iter()
        .filter_map(|field| Some((field.key(), sources.get(field.key())?)))
        .collect::<BTreeMap<_, _>>()
        .into_iter()
        .map(|(key, source)| (key.to_owned(), json!(source)))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Says that every field with a value came from one source.
pub fn all_from(record: &Record, source: &str) -> Sources {
    Field::all()
        .filter(|field| !record.get(*field).is_empty())
        .map(|field| (field.key().to_owned(), source.to_owned()))
        .collect()
}

/// Adds an instance, and a work for it unless one is given. Returns the instance's ID.
///
/// With an existing work, only the fields of the instance are used.
pub async fn create(
    conn: &mut AsyncPgConnection,
    record: &Record,
    sources: &Sources,
    work_id: Option<i64>,
) -> Result<i64, AppError> {
    let work_id = if let Some(id) = work_id {
        lock_work(conn, id).await?;
        id
    } else {
        let id = diesel::insert_into(works::table)
            .values(WorkRow::new(0, record, sources))
            .returning(works::id)
            .get_result(conn)
            .await?;
        write_lists(conn, id, record).await?;
        id
    };
    let instance_id = diesel::insert_into(instances::table)
        .values(InstanceRow::new(0, work_id, record, sources))
        .returning(instances::id)
        .get_result(conn)
        .await?;
    write_identifiers(conn, instance_id, record).await?;
    index(conn, work_id).await?;
    Ok(instance_id)
}

/// Replaces an instance and the work that it shares with other instances.
pub async fn update(conn: &mut AsyncPgConnection, stored: &Stored) -> Result<(), AppError> {
    let Stored {
        instance_id,
        work_id,
        record,
        sources,
        ..
    } = stored;
    diesel::update(works::table.find(work_id))
        .set((
            WorkRow::new(*work_id, record, sources),
            works::updated_at.eq(diesel::dsl::now),
        ))
        .execute(conn)
        .await?;
    diesel::update(instances::table.find(instance_id))
        .set((
            InstanceRow::new(*instance_id, *work_id, record, sources),
            instances::updated_at.eq(diesel::dsl::now),
        ))
        .execute(conn)
        .await?;
    write_lists(conn, *work_id, record).await?;
    write_identifiers(conn, *instance_id, record).await?;
    index(conn, *work_id).await
}

/// Loads an instance. Lock it to change it, so that concurrent edits aren't lost.
pub async fn load(
    conn: &mut AsyncPgConnection,
    instance_id: i64,
    lock: bool,
) -> Result<Stored, AppError> {
    if lock {
        let work_id = instances::table
            .find(instance_id)
            .select(instances::work_id)
            .first(conn)
            .await
            .optional()?
            .ok_or(AppError::NotFound)?;
        lock_work(conn, work_id).await?;
    }
    load_many(conn, &[instance_id])
        .await?
        .pop()
        .ok_or(AppError::NotFound)
}

/// Loads instances in the order given, leaving out any that don't exist.
pub async fn load_many(conn: &mut AsyncPgConnection, ids: &[i64]) -> Result<Vec<Stored>, AppError> {
    let rows: Vec<(InstanceRow, Uuid, WorkRow, Uuid, Option<Uuid>)> = instances::table
        .inner_join(works::table)
        .left_join(covers::table)
        .filter(instances::id.eq_any(ids))
        .select((
            InstanceRow::as_select(),
            instances::uuid,
            WorkRow::as_select(),
            works::uuid,
            covers::uuid.nullable(),
        ))
        .load(conn)
        .await?;
    let work_ids: Vec<i64> = rows.iter().map(|(_, _, work, ..)| work.id).collect();
    let contributors = contributors(conn, &work_ids).await?;
    let mut subjects: HashMap<i64, Vec<Subject>> = HashMap::new();
    for (work_id, scheme, term, uri) in work_subjects::table
        .inner_join(subjects::table)
        .filter(work_subjects::work_id.eq_any(&work_ids))
        .order(work_subjects::id)
        .select((
            work_subjects::work_id,
            subjects::scheme,
            subjects::term,
            subjects::uri,
        ))
        .load::<(i64, String, String, String)>(conn)
        .await?
    {
        subjects
            .entry(work_id)
            .or_default()
            .push(Subject { scheme, term, uri });
    }
    let mut found: HashMap<i64, Vec<Identifier>> = HashMap::new();
    for (id, scheme, value) in identifiers::table
        .filter(identifiers::instance_id.eq_any(ids))
        .order(identifiers::id)
        .select((
            identifiers::instance_id,
            identifiers::scheme,
            identifiers::value,
        ))
        .load::<(i64, String, String)>(conn)
        .await?
    {
        found
            .entry(id)
            .or_default()
            .push(Identifier { scheme, value });
    }

    let mut stored: Vec<Stored> = rows
        .into_iter()
        .map(|(instance, instance_uuid, work, work_uuid, cover)| {
            let mut sources = Sources::new();
            for value in [work.sources, instance.sources] {
                sources.extend(serde_json::from_value::<Sources>(value).unwrap_or_default());
            }
            Stored {
                instance_id: instance.id,
                work_id: work.id,
                instance_uuid,
                work_uuid,
                cover,
                sources,
                record: Record {
                    title: work.title,
                    subtitle: work.subtitle,
                    contributors: contributors.get(&work.id).cloned().unwrap_or_default(),
                    language: work.language,
                    summary: work.summary,
                    subjects: subjects.get(&work.id).cloned().unwrap_or_default(),
                    lcc: work.lcc,
                    ddc: work.ddc,
                    responsibility: instance.responsibility,
                    edition: instance.edition,
                    publisher: instance.publisher,
                    place: instance.place,
                    published: instance.published,
                    extent: instance.extent,
                    carrier: instance.carrier,
                    series: instance.series,
                    identifiers: found.remove(&instance.id).unwrap_or_default(),
                },
            }
        })
        .collect();
    stored.sort_by_key(|stored| ids.iter().position(|id| *id == stored.instance_id));
    Ok(stored)
}

async fn contributors(
    conn: &mut AsyncPgConnection,
    work_ids: &[i64],
) -> Result<HashMap<i64, Vec<Contributor>>, AppError> {
    let mut found: HashMap<i64, Vec<Contributor>> = HashMap::new();
    for (work_id, role, kind, name, dates, uri, display_name) in contributions::table
        .inner_join(agents::table)
        .filter(contributions::work_id.eq_any(work_ids))
        .order(contributions::id)
        .select((
            contributions::work_id,
            contributions::role,
            agents::kind,
            agents::short_name,
            agents::dates,
            agents::uri,
            agents::display_name,
        ))
        .load::<(i64, String, String, String, String, String, String)>(conn)
        .await?
    {
        found.entry(work_id).or_default().push(Contributor {
            kind,
            name,
            dates,
            role,
            uri,
            display_name,
        });
    }
    Ok(found)
}

/// Keeps a record from elsewhere, replacing an older version of it.
pub async fn keep_original(
    conn: &mut AsyncPgConnection,
    instance_id: i64,
    candidate: &Candidate,
) -> Result<(), AppError> {
    // Postgres can't store this character.
    let body = candidate.original.replace('\0', "");
    let values = (
        source_records::format.eq(&candidate.format),
        source_records::body.eq(&body),
        source_records::fetched_at.eq(diesel::dsl::now),
    );
    diesel::insert_into(source_records::table)
        .values((
            source_records::instance_id.eq(instance_id),
            source_records::source.eq(&candidate.source),
            source_records::source_key.eq(record::clean(&candidate.key, false)),
            values,
        ))
        .on_conflict((
            source_records::instance_id,
            source_records::source,
            source_records::source_key,
        ))
        .do_update()
        .set(values)
        .execute(conn)
        .await?;
    Ok(())
}

/// Finds instances that share an ISBN or LCCN with a record.
pub async fn matching(conn: &mut AsyncPgConnection, record: &Record) -> Result<Vec<i64>, AppError> {
    let mut found = Vec::new();
    for scheme in ["isbn", "lccn"] {
        let values: Vec<_> = record
            .identifiers
            .iter()
            .filter(|identifier| identifier.scheme == scheme)
            .map(|identifier| &identifier.value)
            .collect();
        found.extend(
            identifiers::table
                .filter(identifiers::scheme.eq(scheme))
                .filter(identifiers::value.eq_any(values))
                .select(identifiers::instance_id)
                .load::<i64>(conn)
                .await?,
        );
    }
    found.sort_unstable();
    found.dedup();
    Ok(found)
}

/// Deletes an instance, and its work if that was the only one.
pub async fn delete(conn: &mut AsyncPgConnection, instance_id: i64) -> Result<(), AppError> {
    let stored = load(conn, instance_id, true).await?;
    if !delete_instances(conn, &[instance_id]).await? {
        return Err(AppError::Conflict(
            "This edition has copies. Delete them first, or mark them as withdrawn instead."
                .to_owned(),
        ));
    }
    let others: i64 = instances::table
        .filter(instances::work_id.eq(stored.work_id))
        .count()
        .get_result(conn)
        .await?;
    if others > 0 {
        return index(conn, stored.work_id).await;
    }
    diesel::delete(works::table.find(stored.work_id))
        .execute(conn)
        .await?;
    Ok(())
}

/// Deletes a work and all its instances.
pub async fn delete_work(conn: &mut AsyncPgConnection, work_id: i64) -> Result<(), AppError> {
    lock_work(conn, work_id).await?;
    let ids: Vec<i64> = instances::table
        .filter(instances::work_id.eq(work_id))
        .select(instances::id)
        .load(conn)
        .await?;
    if !delete_instances(conn, &ids).await? {
        return Err(AppError::Conflict(
            "This work has copies. Delete them first, or mark them as withdrawn instead."
                .to_owned(),
        ));
    }
    diesel::delete(works::table.find(work_id))
        .execute(conn)
        .await?;
    Ok(())
}

/// Does nothing and returns false if there are copies, which may be on loan. Lock the work first.
async fn delete_instances(conn: &mut AsyncPgConnection, ids: &[i64]) -> Result<bool, AppError> {
    // Otherwise, a copy could be added after they are counted. See `circulation`.
    instances::table
        .filter(instances::id.eq_any(ids))
        .order(instances::id)
        .select(instances::id)
        .for_update()
        .load::<i64>(conn)
        .await?;
    let copies: i64 = items::table
        .filter(items::instance_id.eq_any(ids))
        .count()
        .get_result(conn)
        .await?;
    if copies > 0 {
        return Ok(false);
    }
    diesel::delete(instances::table.filter(instances::id.eq_any(ids)))
        .execute(conn)
        .await?;
    Ok(true)
}

async fn lock_work(conn: &mut AsyncPgConnection, id: i64) -> Result<(), AppError> {
    works::table
        .find(id)
        .select(works::id)
        .for_update()
        .first::<i64>(conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    Ok(())
}

async fn write_lists(
    conn: &mut AsyncPgConnection,
    work_id: i64,
    record: &Record,
) -> Result<(), AppError> {
    diesel::delete(contributions::table.filter(contributions::work_id.eq(work_id)))
        .execute(conn)
        .await?;
    for contributor in &record.contributors {
        let agent_id: i64 = diesel::insert_into(agents::table)
            .values((
                agents::kind.eq(&contributor.kind),
                agents::name.eq(contributor.heading()),
                agents::dates.eq(&contributor.dates),
                agents::uri.eq(&contributor.uri),
            ))
            .on_conflict((agents::kind, agents::name))
            .do_update()
            // Several works share an agent, so one without a URI doesn't remove it. The dates are
            // missing if someone typed them as part of the name.
            .set((
                agents::uri.eq(sql("COALESCE(NULLIF(excluded.uri, ''), agents.uri)")),
                agents::dates.eq(sql("COALESCE(NULLIF(excluded.dates, ''), agents.dates)")),
            ))
            .returning(sql::<sql_types::BigInt>(
                "COALESCE(agents.merged_into, agents.id)",
            ))
            .get_result(conn)
            .await?;
        diesel::insert_into(contributions::table)
            .values((
                contributions::work_id.eq(work_id),
                contributions::agent_id.eq(agent_id),
                contributions::role.eq(&contributor.role),
            ))
            .on_conflict_do_nothing()
            .execute(conn)
            .await?;
    }

    diesel::delete(work_subjects::table.filter(work_subjects::work_id.eq(work_id)))
        .execute(conn)
        .await?;
    for subject in &record.subjects {
        let subject_id: i64 = diesel::insert_into(subjects::table)
            .values((
                subjects::scheme.eq(&subject.scheme),
                subjects::term.eq(&subject.term),
                subjects::uri.eq(&subject.uri),
            ))
            .on_conflict((subjects::scheme, subjects::term))
            .do_update()
            .set(subjects::uri.eq(sql("COALESCE(NULLIF(excluded.uri, ''), subjects.uri)")))
            .returning(subjects::id)
            .get_result(conn)
            .await?;
        diesel::insert_into(work_subjects::table)
            .values((
                work_subjects::work_id.eq(work_id),
                work_subjects::subject_id.eq(subject_id),
            ))
            .on_conflict_do_nothing()
            .execute(conn)
            .await?;
    }
    Ok(())
}

async fn write_identifiers(
    conn: &mut AsyncPgConnection,
    instance_id: i64,
    record: &Record,
) -> Result<(), AppError> {
    diesel::delete(identifiers::table.filter(identifiers::instance_id.eq(instance_id)))
        .execute(conn)
        .await?;
    let rows: Vec<_> = record
        .identifiers
        .iter()
        .map(|identifier| {
            (
                identifiers::instance_id.eq(instance_id),
                identifiers::scheme.eq(&identifier.scheme),
                identifiers::value.eq(&identifier.value),
            )
        })
        .collect();
    diesel::insert_into(identifiers::table)
        .values(rows)
        .execute(conn)
        .await?;
    Ok(())
}

/// Updates what searches find. Matches in the title rank highest.
pub(super) async fn index(conn: &mut AsyncPgConnection, work_id: i64) -> Result<(), AppError> {
    sql_query(
        "INSERT INTO work_search (work_id, document)
        SELECT id,
            setweight(to_tsvector('simple', unaccent(title || ' ' || subtitle)), 'A')
            || setweight(to_tsvector('simple', unaccent(coalesce((
                SELECT string_agg(concat_ws(' ', name, NULLIF(display_name, name)), ' ')
                FROM contributions
                -- Also by the names of duplicates
                JOIN agents ON agents.id = agent_id OR agents.merged_into = agent_id
                WHERE work_id = works.id), ''))), 'B')
            || setweight(to_tsvector('simple', unaccent(coalesce((
                SELECT string_agg(term, ' ') FROM work_subjects
                JOIN subjects ON subjects.id = subject_id WHERE work_id = works.id), ''))), 'C')
            || setweight(to_tsvector('simple', unaccent(coalesce((
                SELECT string_agg(concat_ws(' ', publisher, series, published), ' ')
                FROM instances WHERE work_id = works.id), ''))), 'C')
            || setweight(to_tsvector('simple', coalesce((
                SELECT string_agg(value, ' ') FROM identifiers
                JOIN instances ON instances.id = instance_id WHERE work_id = works.id), '')), 'C')
            || setweight(to_tsvector('simple', unaccent(left(summary, 100000))), 'D')
        FROM works WHERE id = $1
        ON CONFLICT (work_id) DO UPDATE SET document = excluded.document",
    )
    .bind::<sql_types::BigInt, _>(work_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Which works to list.
#[derive(Debug, Clone)]
pub enum Filter {
    All,
    Search(String),
    Agent(i64),
    Subject(i64),
}

/// A line in a list of works.
#[derive(Debug, Clone)]
pub struct Summary {
    pub uuid: Uuid,
    pub title: String,
    pub subtitle: String,
    pub contributors: Vec<Contributor>,
    /// From the first edition that has one
    pub cover: Option<Uuid>,
}

pub struct Page {
    pub works: Vec<Summary>,
    pub total: i64,
}

/// Fills whole rows of two, three, four or six covers.
pub const PAGE_SIZE: i64 = 24;

/// Lists works, best match or newest first. The first page is 1.
pub async fn list(
    conn: &mut AsyncPgConnection,
    filter: &Filter,
    page: i64,
) -> Result<Page, AppError> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = sql_types::BigInt)]
        id: i64,
        #[diesel(sql_type = sql_types::Uuid)]
        uuid: Uuid,
        #[diesel(sql_type = sql_types::Text)]
        title: String,
        #[diesel(sql_type = sql_types::Text)]
        subtitle: String,
        #[diesel(sql_type = sql_types::BigInt)]
        total: i64,
        #[diesel(sql_type = sql_types::Nullable<sql_types::Uuid>)]
        cover: Option<Uuid>,
    }

    // $1 is text and $2 an ID, whichever the filter needs.
    let (condition, text, id) = match filter {
        Filter::All => ("$1 = '' AND $2 = 0", String::new(), 0),
        Filter::Search(query) => (
            "$2 = 0 AND id IN (SELECT work_id FROM work_search
                WHERE document @@ websearch_to_tsquery('simple', unaccent($1)))",
            search_text(query),
            0,
        ),
        Filter::Agent(id) => (
            "$1 = '' AND id IN (SELECT work_id FROM contributions WHERE agent_id = $2)",
            String::new(),
            *id,
        ),
        Filter::Subject(id) => (
            "$1 = '' AND id IN (SELECT work_id FROM work_subjects WHERE subject_id = $2)",
            String::new(),
            *id,
        ),
    };
    let order = if matches!(filter, Filter::Search(_)) {
        "(SELECT ts_rank(document, websearch_to_tsquery('simple', unaccent($1)))
            FROM work_search WHERE work_id = works.id) DESC, id DESC"
    } else {
        "id DESC"
    };
    let offset = page.max(1).saturating_sub(1).saturating_mul(PAGE_SIZE);
    let rows: Vec<Row> = sql_query(format!(
        "SELECT id, uuid, title, subtitle, count(*) OVER () AS total,
            (SELECT covers.uuid FROM instances JOIN covers ON covers.id = cover_id
                WHERE work_id = works.id ORDER BY instances.id LIMIT 1) AS cover
        FROM works
        WHERE {condition} ORDER BY {order} LIMIT {PAGE_SIZE} OFFSET $3"
    ))
    .bind::<sql_types::Text, _>(text)
    .bind::<sql_types::BigInt, _>(id)
    .bind::<sql_types::BigInt, _>(offset)
    .load(conn)
    .await?;

    let ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
    let mut contributors = contributors(conn, &ids).await?;
    Ok(Page {
        total: rows.first().map_or(0, |row| row.total),
        works: rows
            .into_iter()
            .map(|row| Summary {
                contributors: contributors.remove(&row.id).unwrap_or_default(),
                uuid: row.uuid,
                title: row.title,
                subtitle: row.subtitle,
                cover: row.cover,
            })
            .collect(),
    })
}

/// ISBNs are found with or without hyphens, and in either length.
fn search_text(query: &str) -> String {
    let query = record::clean(query, false);
    record::normalize_isbn(&query).unwrap_or(query)
}
