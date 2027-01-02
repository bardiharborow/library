//! Searches, whose addresses say everything about them, so that they can be kept and shared.

use askama::Template;
use axum::{
    Router,
    extract::RawQuery,
    response::{IntoResponse, Redirect, Response},
    routing::get,
};

use super::pages::{self, Shell, pages};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::search::{self, Facet, Filter, Hit, Query, Scope, Sort, value_label},
    db::Conn,
    inventory::copies,
    sql::sql,
};

/// Works per page
const PAGE: i64 = 30;

pub fn router() -> Router<AppState> {
    Router::new().route("/search", get(results))
}

/// A filter that is on, with the same search without it
struct Selected {
    label: String,
    without: String,
}

#[derive(Template)]
#[template(path = "search.html")]
struct Results {
    shell: Shell,
    query: Query,
    hits: Vec<Hit>,
    total: i64,
    next: Option<String>,
    facets: Vec<Facet>,
    selected: Vec<Selected>,
    sorts: Vec<(Sort, &'static str)>,
    /// What is wrong with the address
    problem: String,
}
pages!(Results);

impl Results {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "templates pass references"
    )]
    fn with_sort(&self, sort: &Sort) -> String {
        self.query.with_sort(*sort).write()
    }

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "templates pass references"
    )]
    fn toggle(&self, filter: &Filter, value: &str) -> String {
        self.query.toggle(*filter, value).write()
    }

    /// The filters as hidden fields, to keep them when the words change
    fn kept(&self) -> Vec<(&'static str, &String)> {
        self.query
            .filters
            .iter()
            .map(|(filter, value)| (filter.key(), value))
            .collect()
    }

    fn heading(&self) -> String {
        if self.query.has_text() {
            format!("Search: {}", self.query.text)
        } else {
            "Books".to_owned()
        }
    }
}

/// What each selected filter is called, in the same way as in the list of filters
async fn selected(
    conn: &mut diesel_async::AsyncPgConnection,
    query: &Query,
    librarian: bool,
) -> Result<Vec<Selected>, AppError> {
    let mut selected = Vec::new();
    for (filter, value) in &query.filters {
        let name: Option<Option<String>> = match filter {
            Filter::Collection => {
                sql("SELECT name FROM collections WHERE id = $1 AND ($2 OR NOT librarians_only)")
                    .bind(value)
                    .bind(librarian)
                    .value(conn)
                    .await?
            }
            Filter::Location => {
                sql("SELECT location_path(id) FROM locations WHERE id = $1")
                    .bind(value)
                    .value(conn)
                    .await?
            }
            Filter::Creator | Filter::Subject | Filter::Series => {
                // A hidden work's subjects aren't named to others.
                let ids = [value.clone()];
                if !librarian
                    && crate::catalogue::export::visible(conn, &ids)
                        .await?
                        .is_empty()
                {
                    None
                } else {
                    sql("SELECT CASE kind WHEN 'agent' THEN agent_name(resource_id) ELSE resource_name(resource_id) END FROM entities WHERE id = $1")
                        .bind(value)
                        .value(conn)
                        .await?
                }
            }
            _ => None,
        };
        let name = name.flatten().unwrap_or_else(|| value.clone());
        selected.push(Selected {
            label: format!("{}: {}", filter.label(), value_label(*filter, value, &name)),
            without: query.toggle(*filter, value).write(),
        });
    }
    for (label, year, without) in [
        (
            "From",
            query.from,
            Query {
                from: None,
                cursor: String::new(),
                ..query.clone()
            },
        ),
        (
            "Until",
            query.to,
            Query {
                to: None,
                cursor: String::new(),
                ..query.clone()
            },
        ),
    ] {
        if let Some(year) = year {
            selected.push(Selected {
                label: format!("{label} {year}"),
                without: without.write(),
            });
        }
    }
    Ok(selected)
}

async fn results(
    shell: Shell,
    user: User,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let query = Query::parse(raw.as_deref().unwrap_or_default());
    // A scanned label leads straight to its book.
    if user.librarian
        && query.filters.is_empty()
        && !query.text.is_empty()
        && let Some(copy) = copies::by_barcode(conn, &query.text).await?
    {
        return Ok(Redirect::to(&format!("/copies/{}", copy.id)).into_response());
    }
    let scope = Scope {
        librarian: user.librarian,
        digital: false,
        size: PAGE,
        facets: true,
    };
    let (page, problem) = match search::search(conn, &query, scope).await {
        Ok(page) => (page, String::new()),
        Err(AppError::BadRequest(problem)) => {
            let first = Query {
                cursor: String::new(),
                ..query.clone()
            };
            (search::search(conn, &first, scope).await?, problem)
        }
        Err(error) => return Err(error),
    };
    let mut sorts = vec![(Sort::Title, "Title"), (Sort::Added, "Newest first")];
    if query.has_text() {
        sorts.insert(0, (Sort::Relevance, "Best match"));
    }
    pages::render(&Results {
        selected: selected(conn, &query, user.librarian).await?,
        next: page.next.map(|cursor| {
            Query {
                cursor,
                ..query.clone()
            }
            .write()
        }),
        hits: page.hits,
        total: page.total,
        facets: page.facets,
        sorts,
        problem,
        query,
        shell,
    })
}
