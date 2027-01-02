//! What members see first, and lists of names to look through.

use std::collections::HashMap;

use askama::Template;
use axum::{Router, extract::State, response::Response, routing::get};
use diesel_async::AsyncPgConnection;
use serde::Deserialize;

use super::pages::{self, Shell, pages};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{
        collections::{self, Collection},
        search::{self, Hit, Query, Scope, Sort},
    },
    db::Conn,
    extract::{Path, Query as Params},
    sql::sql,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(home))
        .route("/browse/{kind}", get(browse))
}

/// A name with how many works it leads to
#[derive(Debug, Clone, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub language: String,
    pub works: i64,
    /// Whether it starts a page
    #[serde(default)]
    pub sort: String,
}

#[derive(Template)]
#[template(path = "home.html")]
struct Home {
    shell: Shell,
    recent: Vec<Hit>,
    collections: Vec<Collection>,
    authors: Vec<Entry>,
    subjects: Vec<Entry>,
    total: i64,
    digital: i64,
}

#[derive(Template)]
#[template(path = "browse.html")]
struct Browse {
    shell: Shell,
    title: &'static str,
    kind: String,
    /// The filter that an entry becomes in a search
    filter: &'static str,
    text: String,
    entries: Vec<Entry>,
    next: Option<String>,
}
pages!(Home, Browse);

/// Names that are used by works that someone may see, with those that are used most first, or in the
/// order of the alphabet after `after`.
pub async fn entries(
    conn: &mut AsyncPgConnection,
    column: &str,
    scope: Names<'_>,
) -> Result<Vec<Entry>, AppError> {
    // The column is one of ours, never what someone typed.
    sql(format!(
        "WITH used AS (
            SELECT entity, count(*) AS works FROM search_documents JOIN holdings USING (work_id), unnest({column}) AS entity
            WHERE CASE WHEN $1 THEN holdings.state IN ('draft', 'published') ELSE work_id IN (SELECT work_id FROM member_works) END
                AND (NOT $2 OR formats <> '{{}}')
            GROUP BY entity {}
        )
        SELECT id, name, works, language, sort FROM used JOIN search_names ON id = entity
        WHERE (sort, id) > ($3 COLLATE \"C\", $4)
            AND ($5 = '' OR key LIKE '%' || replace(replace(search_key($5), '%', ''), '_', '') || '%')
        ORDER BY {} LIMIT $6",
        // Only the few that are used most need their names.
        if scope.by_use {
            "ORDER BY works DESC FETCH FIRST $6 ROWS WITH TIES"
        } else {
            ""
        },
        if scope.by_use { "works DESC, sort, id" } else { "sort, id" }
    ))
    .bind(scope.librarian)
    .bind(scope.digital)
    .bind(scope.after.0)
    .bind(scope.after.1)
    .bind(scope.text)
    .bind(scope.limit)
    .all(conn)
    .await
}

/// Which names to list
#[derive(Debug, Clone, Copy, Default)]
pub struct Names<'a> {
    pub librarian: bool,
    pub digital: bool,
    pub by_use: bool,
    /// The sort key and ID of the last entry on the page before
    pub after: (&'a str, &'a str),
    pub text: &'a str,
    pub limit: i64,
}

async fn home(shell: Shell, user: User, Conn(mut conn): Conn) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let librarian = user.librarian;
    let scope = Scope {
        librarian,
        digital: false,
        size: 12,
        facets: false,
    };
    let recent = search::search(
        conn,
        &Query {
            sort: Some(Sort::Added),
            ..Query::default()
        },
        scope,
    )
    .await?;
    let digital: Option<i64> = sql("SELECT count(*) FROM holdings WHERE formats <> '{}' AND ($1 OR work_id IN (SELECT work_id FROM member_works))")
        .bind(librarian)
        .value(conn)
        .await?;
    let names = Names {
        librarian,
        by_use: true,
        limit: 12,
        ..Names::default()
    };
    let mut collections = collections::list(conn, librarian).await?;
    collections.retain(|collection| librarian || collection.works > 0);
    pages::render(&Home {
        collections,
        authors: entries(conn, "agents", names).await?,
        subjects: entries(conn, "subjects", names).await?,
        total: recent.total,
        recent: recent.hits,
        digital: digital.unwrap_or(0),
        shell,
    })
}

/// How many names a page lists
const PAGE: usize = 100;

async fn browse(
    shell: Shell,
    user: User,
    Path(kind): Path<String>,
    Params(params): Params<HashMap<String, String>>,
    Conn(mut conn): Conn,
    State(_): State<AppState>,
) -> Result<Response, AppError> {
    let (column, title, filter) = match kind.as_str() {
        "authors" => ("agents", "People and organizations", "creator"),
        "subjects" => ("subjects", "Subjects", "subject"),
        "series" => ("series", "Series", "series"),
        _ => return Err(AppError::NotFound),
    };
    let text = params.get("q").map_or_default(String::as_str);
    let after = params.get("after").map_or_default(String::as_str);
    let names = Names {
        librarian: user.librarian,
        after: after.rsplit_once('~').unwrap_or_default(),
        text,
        limit: i64::try_from(PAGE + 1).unwrap_or(i64::MAX),
        ..Names::default()
    };
    let mut entries = entries(&mut conn, column, names).await?;
    let more = entries.len() > PAGE;
    entries.truncate(PAGE);
    let next = entries.last().filter(|_| more).map(|last| {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query
            .append_pair("q", text)
            .append_pair("after", &format!("{}~{}", last.sort, last.id));
        query.finish()
    });
    pages::render(&Browse {
        title,
        filter,
        text: text.to_owned(),
        entries,
        next,
        kind,
        shell,
    })
}
