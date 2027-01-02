//! The address of everything that the library describes. Browsers get a page, and programs RDF.

use std::collections::HashMap;

use askama::Template;
use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use uuid::Uuid;

use super::pages::{self, Shell, pages};
use crate::{
    AppError, AppState, acquire,
    auth::User,
    catalogue::{
        collections::{self, Collection},
        export,
        mapping::Description,
        marc,
        view::{self, Work},
    },
    db::Conn,
    extract::{Path, Query},
    files::assets,
    filters,
    graph::{self, Entity, Kind, State as EntityState},
    rdf::io::{self, Format},
    sources::lookup,
    sql::sql,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/id/{id}", get(resource))
        .route("/files/{id}", get(file))
        .route("/covers/{id}", get(cover))
}

#[derive(Template)]
#[template(path = "work.html")]
struct WorkPage {
    shell: Shell,
    work: Work,
    collections: Vec<Collection>,
    staff: Option<Staff>,
}

/// What only librarians see on a work's page
struct Staff {
    /// How finding a file is going
    targets: Vec<acquire::Target>,
    /// How many things wait for a decision
    decisions: usize,
    suggestions: usize,
    all_collections: Vec<Collection>,
    has_bucket: bool,
}
pages!(WorkPage);

impl WorkPage {
    fn in_collection(&self, id: &str) -> bool {
        self.collections
            .iter()
            .any(|collection| collection.id == id)
    }
}

/// The types that `/id/` offers, as browsers and programs name them
fn wanted(headers: &HeaderMap, format: Option<&str>) -> Result<Option<Format>, AppError> {
    if let Some(name) = format {
        let known = Format::ALL
            .into_iter()
            .find(|format| format.extension() == name || format.media_type() == name);
        return known.map(Some).ok_or(AppError::NotAcceptable);
    }
    let accept: Vec<&str> = headers
        .get_all(header::ACCEPT)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect();
    let accept = accept.join(",");
    if accept.trim().is_empty() {
        return Ok(None);
    }
    let mut best: Option<(f32, usize, Option<Format>)> = None;
    for (position, range) in accept.split(',').enumerate() {
        let mut parts = range.split(';');
        let media_type = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
        let quality = parts
            .find_map(|part| part.trim().strip_prefix("q="))
            .map_or(1.0, |q| q.trim().parse().unwrap_or(0.0));
        let offer = match media_type.as_str() {
            "text/html" | "application/xhtml+xml" | "*/*" | "text/*" => Some(None),
            "application/json" | "application/*" => Some(Some(Format::JsonLd)),
            other => Format::ALL
                .into_iter()
                .find(|format| format.media_type() == other)
                .map(Some),
        };
        if let Some(offer) = offer
            && quality > 0.0
            && best.as_ref().is_none_or(|(known, ..)| quality > *known)
        {
            best = Some((quality, position, offer));
        }
    }
    best.map(|(.., offer)| offer).ok_or(AppError::NotAcceptable)
}

async fn resource(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let entity = graph::get(conn, &id).await?;
    // Retired things are gone for members, and where merged ones lead has to be visible too.
    let target = export::resolve(conn, &id).await?;
    if !export::is_visible(conn, &target, user.librarian).await? {
        return Err(AppError::NotFound);
    }
    let format = params.get("format").map(String::as_str);
    if entity.state == EntityState::Merged {
        let query = format.map_or_default(|format| format!("?format={format}"));
        return Ok((
            StatusCode::PERMANENT_REDIRECT,
            [(header::LOCATION, format!("/id/{}{query}", target.id))],
        )
            .into_response());
    }
    let mut response = if params
        .get("format")
        .is_some_and(|format| format == "marcxml")
    {
        marcxml(&state, conn, &entity).await?
    } else {
        match wanted(&headers, format)? {
            Some(format) => description(&state, conn, &entity, user.librarian, format).await?,
            None => page(&state, shell, &user, conn, &entity).await?,
        }
    };
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("Accept, Cookie"));
    Ok(response)
}

async fn description(
    state: &AppState,
    conn: &mut diesel_async::AsyncPgConnection,
    entity: &Entity,
    librarian: bool,
    format: Format,
) -> Result<Response, AppError> {
    let quads = export::describe(conn, &state.config.public_url, entity, librarian).await?;
    let content =
        io::serialize(&quads, format).map_err(|error| AppError::Validation(error.to_string()))?;
    Ok((
        [
            (header::CONTENT_TYPE, format.media_type()),
            (header::ETAG, &format!("\"{}\"", entity.revision)),
        ],
        content,
    )
        .into_response())
}

async fn marcxml(
    state: &AppState,
    conn: &mut diesel_async::AsyncPgConnection,
    entity: &Entity,
) -> Result<Response, AppError> {
    let work: Option<String> = sql("SELECT work_id FROM instances WHERE id = $1")
        .bind(&entity.id)
        .value(conn)
        .await?;
    let work = work.ok_or(AppError::NotAcceptable)?;
    let record = Description::load(conn, &state.config.public_url, &work, Some(&entity.id))
        .await?
        .record();
    let content = marc::write([(entity.id.as_str(), &record)]);
    Ok(([(header::CONTENT_TYPE, "application/marcxml+xml")], content).into_response())
}

/// Shows a page, or where the thing is shown.
async fn page(
    state: &AppState,
    shell: Shell,
    user: &User,
    conn: &mut diesel_async::AsyncPgConnection,
    entity: &Entity,
) -> Result<Response, AppError> {
    let id = &entity.id;
    let to = match entity.kind {
        Kind::Work => return work(state, shell, user, conn, id).await,
        Kind::Instance => {
            let work: Option<String> = sql("SELECT work_id FROM instances WHERE id = $1")
                .bind(id)
                .value(conn)
                .await?;
            format!("/id/{}#{id}", work.ok_or(AppError::NotFound)?)
        }
        Kind::Item => {
            let parents: Option<(String, String, bool)> = sql(
                "SELECT jsonb_build_array(work_id, instance_id, items.digital) FROM items JOIN instances ON instances.id = instance_id WHERE items.id = $1",
            )
            .bind(id)
            .value(conn)
            .await?;
            match parents.ok_or(AppError::NotFound)? {
                (.., false) if user.librarian => format!("/copies/{id}"),
                (work, instance, _) => format!("/id/{work}#{instance}"),
            }
        }
        Kind::Agent => format!("/search?creator={id}"),
        Kind::Subject => format!("/search?subject={id}"),
        Kind::Series => format!("/search?series={id}"),
        Kind::Location => format!("/search?location={id}"),
        Kind::Hub | Kind::Other if user.librarian => format!("/graph/{id}"),
        Kind::Hub | Kind::Other => return Err(AppError::NotAcceptable),
    };
    Ok(Redirect::to(&to).into_response())
}

async fn work(
    state: &AppState,
    shell: Shell,
    user: &User,
    conn: &mut diesel_async::AsyncPgConnection,
    id: &str,
) -> Result<Response, AppError> {
    let work = view::work(conn, &state.config.public_url, id, user.librarian).await?;
    let collections = collections::of_work(conn, id, user.librarian).await?;
    let staff = if user.librarian {
        Some(Staff {
            targets: acquire::targets(conn, id).await?,
            decisions: acquire::candidates(conn, id)
                .await?
                .iter()
                .filter(|candidate| candidate.decision.is_none())
                .count()
                + acquire::doubts(conn, id).await?.len(),
            suggestions: lookup::suggestions(conn, id).await?.len(),
            all_collections: collections::list(conn, true).await?,
            has_bucket: state.s3.is_some(),
        })
    } else {
        None
    };
    pages::render(&WorkPage {
        shell,
        work,
        collections,
        staff,
    })
}

/// Downloads a file, by sending the browser to the bucket.
async fn file(
    State(state): State<AppState>,
    user: User,
    method: Method,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let url = assets::link(&state, &mut conn, &id, &method, user.librarian).await?;
    Ok(super::signed(&url))
}

async fn cover(
    State(state): State<AppState>,
    user: User,
    method: Method,
    Path(id): Path<Uuid>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let (url, seconds) = assets::cover_link(&state, &mut conn, id, &method, user.librarian).await?;
    Ok(super::signed_cover(&url, seconds, "Cookie"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browsers_get_pages_and_programs_get_rdf() {
        let want = |accept: &str| {
            let headers = HeaderMap::from_iter([(header::ACCEPT, accept.parse().unwrap())]);
            wanted(&headers, None).map_err(|_error| ())
        };
        assert_eq!(
            want("text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"),
            Ok(None)
        );
        assert_eq!(want("*/*"), Ok(None));
        assert_eq!(want("text/turtle"), Ok(Some(Format::Turtle)));
        assert_eq!(
            want("text/turtle;q=0.5, application/rdf+xml"),
            Ok(Some(Format::RdfXml))
        );
        assert_eq!(
            want("application/ld+json, text/html;q=0.1"),
            Ok(Some(Format::JsonLd))
        );
        assert_eq!(want("image/png"), Err(()));
        assert_eq!(want("text/turtle;q=0"), Err(()));
        assert_eq!(
            wanted(&HeaderMap::new(), Some("ttl")).unwrap(),
            Some(Format::Turtle)
        );
        assert!(wanted(&HeaderMap::new(), Some("exe")).is_err());
    }
}
