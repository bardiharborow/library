//! Everything that is stated about a resource: an editor for any class and property, its history, and
//! merging, splitting and retiring.

use std::collections::{BTreeMap, BTreeSet};

use askama::Template;
use axum::{
    Router,
    extract::{RawQuery, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel_async::{AsyncConnection, AsyncPgConnection};
use oxrdf::{BlankNode, Literal, NamedNode, NamedOrBlankNode, Term, Triple};

use super::pages::{self, Shell, pages};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{
        changeset::{self, New, Request},
        view::{self, Work},
    },
    db::Conn,
    error::FieldError,
    extract::{Fields, Path},
    filters,
    graph::{
        self, Author, Entity, Kind, State as EntityState,
        revise::{self, MergePreview, Revision},
    },
    inventory::{copies, take_turns},
    rdf::{
        self, bf,
        query::{self, Answer},
        rdf_type,
        shacl::Violation,
        vocabulary::{REGISTRY, TermInfo},
    },
    sql::sql,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/graph/new", get(new).post(create))
        .route("/graph/{id}", get(edit).post(save))
        .route("/graph/{id}/history", get(history))
        .route("/graph/{id}/merge", get(merge).post(do_merge))
        .route("/graph/{id}/retire", get(retire).post(do_retire))
        .route("/revisions/{id}/undo", post(undo))
        .route("/instances/{id}/split", get(split).post(do_split))
        .route("/instances/{id}/reassign", post(reassign))
        .route("/vocabulary", get(vocabulary))
        .route("/query", get(ask).post(answer))
}

/// One statement as the editor shows it
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Row {
    /// An address, or `_:` and a label
    subject: String,
    property: String,
    /// `text`, `address` or `node`
    kind: String,
    value: String,
    /// A language tag, or the address of a datatype
    detail: String,
}

impl Row {
    fn of(triple: &Triple) -> Self {
        let subject = match &triple.subject {
            NamedOrBlankNode::NamedNode(node) => node.as_str().to_owned(),
            NamedOrBlankNode::BlankNode(node) => node.to_string(),
        };
        let (kind, value, detail) = match &triple.object {
            Term::NamedNode(node) => ("address", rdf::curie(node.as_str()), String::new()),
            Term::BlankNode(node) => ("node", node.to_string(), String::new()),
            Term::Literal(literal) => {
                let detail = match (literal.language(), literal.datatype().as_str()) {
                    (Some(language), _) => language.to_owned(),
                    (None, "http://www.w3.org/2001/XMLSchema#string") => String::new(),
                    (None, datatype) => rdf::curie(datatype),
                };
                ("text", literal.value().to_owned(), detail)
            }
        };
        Self {
            subject,
            property: rdf::curie(triple.predicate.as_str()),
            kind: kind.to_owned(),
            value,
            detail,
        }
    }

    /// Reads a row back. The errors name the part of the row that is wrong.
    fn triple(&self) -> Result<Triple, (&'static str, String)> {
        let blank = |label: &str| {
            BlankNode::new(label.trim_start_matches("_:"))
                .map_err(|error| ("value", error.to_string()))
        };
        let subject: NamedOrBlankNode = if self.subject.starts_with("_:") {
            blank(&self.subject)?.into()
        } else {
            NamedNode::new(&self.subject)
                .map_err(|error| ("value", error.to_string()))?
                .into()
        };
        let property = rdf::expand(&self.property).ok_or_else(|| {
            (
                "property",
                format!(
                    "“{}” isn’t a property. Use a name such as bf:title, or a full address.",
                    self.property
                ),
            )
        })?;
        let object: Term = match self.kind.as_str() {
            "address" => rdf::expand(&self.value)
                .ok_or_else(|| {
                    (
                        "value",
                        format!(
                            "“{}” isn’t an address. Use a full one, or a name such as bf:Work.",
                            self.value
                        ),
                    )
                })?
                .into(),
            "node" => blank(&self.value)?.into(),
            _ => match self.detail.trim() {
                "" => Literal::new_simple_literal(&self.value),
                detail if detail.contains(':') => {
                    let datatype = rdf::expand(detail)
                        .ok_or_else(|| ("detail", format!("“{detail}” isn’t a datatype.")))?;
                    Literal::new_typed_literal(&self.value, datatype)
                }
                tag => {
                    Literal::new_language_tagged_literal(&self.value, tag).map_err(|_error| {
                        (
                            "detail",
                            format!("“{tag}” isn’t a language tag, such as en or zh-Hant."),
                        )
                    })?
                }
            }
            .into(),
        };
        Ok(Triple::new(subject, property, object))
    }

    fn property_label(&self) -> String {
        rdf::expand(&self.property)
            .and_then(|node| REGISTRY.get(node.as_str()))
            .map_or_else(String::new, |term| term.label.clone())
    }

    fn is_list_item(&self) -> bool {
        self.property == "rdf:first"
    }
}

/// The statements about one thing, which is the resource itself or a part of its description
struct Section {
    subject: String,
    title: String,
    rows: Vec<(usize, Row)>,
}

#[derive(Template)]
#[template(path = "graph.html")]
struct Editor {
    shell: Shell,
    entity: Entity,
    title: String,
    revision: i64,
    rows: Vec<Row>,
    explanation: String,
    errors: Vec<FieldError>,
    problems: Vec<Violation>,
    /// What the last action did
    notice: String,
    properties: Vec<&'static TermInfo>,
    classes: Vec<&'static TermInfo>,
}

#[derive(Template)]
#[template(path = "graph_new.html")]
struct NewResource {
    shell: Shell,
    errors: Vec<FieldError>,
    kind: String,
    class: String,
    name: String,
}

#[derive(Template)]
#[template(path = "history.html")]
struct History {
    shell: Shell,
    entity: Entity,
    title: String,
    revisions: Vec<(Revision, Vec<Row>, Vec<Row>)>,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "merge.html")]
struct Merge {
    shell: Shell,
    entity: Entity,
    title: String,
    from: String,
    /// The duplicate, and what merging it would do
    other: Option<(Entity, MergePreview)>,
    other_title: String,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "retire.html")]
struct Retire {
    shell: Shell,
    entity: Entity,
    title: String,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "split.html")]
struct Split {
    shell: Shell,
    work: Work,
    id: String,
    title: String,
    into: String,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "vocabulary.html")]
struct Vocabulary {
    shell: Shell,
    text: String,
    found: Vec<&'static TermInfo>,
    total: usize,
}

#[derive(Template)]
#[template(path = "query.html")]
struct Queries {
    shell: Shell,
    text: String,
    errors: Vec<FieldError>,
    answer: Option<Answer>,
}
pages!(
    Editor,
    NewResource,
    History,
    Merge,
    Retire,
    Split,
    Vocabulary,
    Queries
);

impl Editor {
    /// The resource first, then each part after what leads to it
    fn sections(&self) -> Vec<Section> {
        let mut order = vec![self.entity.iri.clone()];
        let mut next = 0;
        while let Some(subject) = order.get(next).cloned() {
            for row in self
                .rows
                .iter()
                .filter(|row| row.subject == subject && row.kind == "node")
            {
                if !order.contains(&row.value) {
                    order.push(row.value.clone());
                }
            }
            next += 1;
        }
        for row in &self.rows {
            if !order.contains(&row.subject) {
                order.push(row.subject.clone());
            }
        }
        order
            .into_iter()
            .map(|subject| {
                let leads = self
                    .rows
                    .iter()
                    .find(|row| row.kind == "node" && row.value == subject);
                let title = match leads {
                    Some(row) if row.property_label().is_empty() => row.property.clone(),
                    Some(row) => row.property_label(),
                    None if subject == self.entity.iri => "The resource itself".to_owned(),
                    None => rdf::curie(&subject),
                };
                let rows = self
                    .rows
                    .iter()
                    .cloned()
                    .enumerate()
                    .filter(|(_, row)| row.subject == subject)
                    .collect();
                Section {
                    subject,
                    title,
                    rows,
                }
            })
            .collect()
    }

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "templates pass references"
    )]
    fn error(&self, row: &usize, part: &str) -> &str {
        pages::message_for(&self.errors, &format!("{part}-{row}"))
    }
}

/// What to call something in a heading
async fn name(conn: &mut AsyncPgConnection, entity: &Entity) -> Result<String, AppError> {
    let name: Option<Option<String>> = sql(
        "SELECT coalesce((SELECT title FROM search_documents WHERE work_id = id),
            (SELECT coalesce(main_title, label) FROM title_detail WHERE title_detail.resource_id = entities.resource_id LIMIT 1),
            resource_name(resource_id)) FROM entities WHERE id = $1",
    )
    .bind(&entity.id)
    .value(conn)
    .await?;
    Ok(name
        .flatten()
        .filter(|name| !name.starts_with("http"))
        .unwrap_or_else(|| format!("{} {}", entity.kind.label(), entity.id)))
}

async fn current(conn: &mut AsyncPgConnection, entity: &Entity) -> Result<Vec<Row>, AppError> {
    let mut rows: Vec<Row> = graph::load(conn, std::slice::from_ref(&entity.id))
        .await?
        .iter()
        .map(|stored| Row::of(&stored.triple()))
        .collect();
    rows.sort_by_key(|row| (row.property != "rdf:type", row.property.clone()));
    Ok(rows)
}

fn show(shell: Shell, entity: Entity, title: String, rows: Vec<Row>) -> Editor {
    let revision = entity.revision;
    let usable = |accept: fn(&TermInfo) -> bool| {
        REGISTRY
            .terms
            .values()
            .filter(|term| accept(term) && !term.deprecated)
            .collect()
    };
    Editor {
        shell,
        entity,
        title,
        revision,
        rows,
        explanation: String::new(),
        errors: Vec::new(),
        problems: Vec::new(),
        notice: String::new(),
        properties: usable(TermInfo::is_property),
        classes: usable(TermInfo::is_class),
    }
}

async fn edit(
    State(state): State<AppState>,
    shell: Shell,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let entity = graph::get(conn, &id).await?;
    if entity.state == EntityState::Merged {
        return Ok(Redirect::to(&format!(
            "/graph/{}",
            entity.merged_into.unwrap_or_default()
        ))
        .into_response());
    }
    let (title, rows) = (name(conn, &entity).await?, current(conn, &entity).await?);
    let mut page = show(shell, entity, title, rows);
    page.problems =
        graph::validate::check(conn, &state.config.public_url, &BTreeSet::from([id])).await?;
    pages::render(&page)
}

/// The rows of a form, in their order
fn rows(fields: &Fields) -> Vec<Row> {
    let all = |name: &'static str| {
        fields
            .all(name)
            .map(|value| value.replace("\r\n", "\n"))
            .collect::<Vec<_>>()
    };
    let (subjects, properties, kinds, values, details) = (
        all("subject"),
        all("property"),
        all("kind"),
        all("value"),
        all("detail"),
    );
    let at = |values: &[String], index: usize| values.get(index).cloned().unwrap_or_default();
    (0..subjects.len().min(5000))
        .map(|index| Row {
            subject: at(&subjects, index),
            property: at(&properties, index).trim().to_owned(),
            kind: at(&kinds, index),
            value: at(&values, index),
            detail: at(&details, index).trim().to_owned(),
        })
        .collect()
}

/// Changes the draft that is in the form, without saving anything. Returns what happened.
fn act(rows: &mut Vec<Row>, action: &str) -> Option<String> {
    let (verb, target) = action.split_once(' ')?;
    let index = target
        .parse::<usize>()
        .ok()
        .filter(|index| *index < rows.len());
    match (verb, index) {
        ("add", _) => {
            rows.push(Row {
                subject: target.to_owned(),
                kind: "text".to_owned(),
                ..Row::default()
            });
            Some("An empty statement was added at the end of its section.".to_owned())
        }
        ("nest", _) => {
            let label = BlankNode::default().to_string();
            rows.push(Row {
                subject: target.to_owned(),
                kind: "node".to_owned(),
                value: label.clone(),
                ..Row::default()
            });
            rows.push(Row {
                subject: label,
                property: "rdf:type".to_owned(),
                kind: "address".to_owned(),
                ..Row::default()
            });
            Some("A part with a section of its own was added. Choose what leads to it, and its class.".to_owned())
        }
        ("remove", Some(index)) => {
            let removed = rows.remove(index);
            if removed.kind == "node" {
                remove_part(rows, &removed.value);
            }
            Some("The statement was removed from this draft.".to_owned())
        }
        ("up", Some(index)) => {
            let list = rows.get(index)?.subject.clone();
            let before = rows
                .iter()
                .find(|row| row.property == "rdf:rest" && row.value == list)?
                .subject
                .clone();
            let other = rows
                .iter()
                .position(|row| row.subject == before && row.is_list_item())?;
            let take =
                |rows: &mut Vec<Row>, index: usize| rows.get(index).cloned().unwrap_or_default();
            let (one, two) = (take(rows, index), take(rows, other));
            if let Some(row) = rows.get_mut(index) {
                *row = Row {
                    subject: one.subject.clone(),
                    ..two.clone()
                };
            }
            if let Some(row) = rows.get_mut(other) {
                *row = Row {
                    subject: two.subject,
                    ..one
                };
            }
            Some("The value was moved up in its list.".to_owned())
        }
        _ => None,
    }
}

/// Removes the statements about a part that nothing leads to any more.
fn remove_part(rows: &mut Vec<Row>, node: &str) {
    if rows
        .iter()
        .any(|row| row.kind == "node" && row.value == node)
    {
        return;
    }
    let (own, rest): (Vec<Row>, Vec<Row>) = rows.drain(..).partition(|row| row.subject == node);
    *rows = rest;
    for row in own.iter().filter(|row| row.kind == "node") {
        remove_part(rows, &row.value);
    }
}

async fn save(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let entity = graph::get(conn, &id).await?;
    let title = name(conn, &entity).await?;
    let mut page = show(shell, entity, title, rows(&fields));
    fields.get("explanation").clone_into(&mut page.explanation);
    page.revision = fields
        .get("revision")
        .parse()
        .map_err(|_error| AppError::BadRequest("The form has no revision.".to_owned()))?;
    let action = fields.get("action");
    if !matches!(action, "save" | "check") {
        // Enter in a field only checks.
        if let Some(notice) = act(&mut page.rows, action) {
            page.notice = notice;
            return pages::render(&page);
        }
    }

    // Rows that nobody filled in
    page.rows.retain(|row| {
        row.kind == "node"
            || !(row.property.is_empty() && row.value.is_empty() && row.detail.is_empty())
    });
    let mut triples = BTreeSet::new();
    for (index, row) in page.rows.iter().enumerate() {
        match row.triple() {
            Ok(triple) => {
                triples.insert(triple.to_string());
            }
            Err((part, message)) => page
                .errors
                .push(FieldError::new(format!("{part}-{index}"), message)),
        }
    }
    if !page.errors.is_empty() {
        return pages::render_with(StatusCode::UNPROCESSABLE_ENTITY, &page);
    }
    let known: BTreeSet<String> = graph::load(conn, std::slice::from_ref(&id))
        .await?
        .iter()
        .map(|stored| stored.triple().to_string())
        .collect();
    let lines = |one: &BTreeSet<String>, other: &BTreeSet<String>| {
        one.difference(other)
            .flat_map(|line| [line.as_str(), " .\n"])
            .collect::<String>()
    };
    let request = Request {
        resources: BTreeMap::from([(id.clone(), page.revision)]),
        add: lines(&triples, &known),
        remove: lines(&known, &triples),
        explanation: page.explanation.clone(),
        validate_only: action != "save",
        ..Request::default()
    };
    match changeset::apply(
        conn,
        &state.config.public_url,
        Author::staff(user.id),
        &request,
    )
    .await
    {
        Ok(_) if action == "save" => Ok(Redirect::to(&format!("/graph/{id}")).into_response()),
        Ok(applied) => {
            page.problems = applied.problems;
            "Everything can be saved. Nothing was saved yet.".clone_into(&mut page.notice);
            pages::render(&page)
        }
        Err(AppError::Stale(message)) => {
            let now = current(conn, &page.entity).await?;
            page.errors.push(FieldError::new(
                "",
                format!("{message} What you entered is still here. Statements that aren’t in both versions: see the history. Save again to replace theirs."),
            ));
            for row in now.iter().filter(|row| !page.rows.contains(row)) {
                page.errors.push(FieldError::new(
                    "",
                    format!("Only in theirs: {} {}", row.property, row.value),
                ));
            }
            page.revision = page.entity.revision;
            pages::render_with(StatusCode::PRECONDITION_FAILED, &page)
        }
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            page.errors = errors
                .into_iter()
                .map(|error| FieldError::new("", error.message))
                .collect();
            pages::render_with(status, &page)
        }
    }
}

const KINDS: [(Kind, &str); 5] = [
    (Kind::Hub, "bf:Hub"),
    (Kind::Series, "bf:Series"),
    (Kind::Agent, "bf:Person"),
    (Kind::Subject, "bf:Topic"),
    (Kind::Other, "bf:Resource"),
];

async fn new(shell: Shell) -> Result<Response, AppError> {
    pages::render(&NewResource {
        shell,
        errors: Vec::new(),
        kind: "other".to_owned(),
        class: String::new(),
        name: String::new(),
    })
}

async fn create(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let (kind, default) = KINDS
        .into_iter()
        .find(|(kind, _)| kind.key() == fields.get("kind"))
        .ok_or_else(|| AppError::field("kind", "Choose a kind."))?;
    let class = Some(fields.get("class"))
        .filter(|class| !class.trim().is_empty())
        .unwrap_or(default);
    let result = match rdf::expand(class) {
        None => Err(AppError::field(
            "class",
            "Enter a class, such as bf:Person.",
        )),
        Some(_) if fields.get("name").trim().is_empty() => {
            Err(AppError::field("name", "Enter a name."))
        }
        Some(class) => {
            let node = NamedNode::new_unchecked("urn:new:it");
            let label = Triple::new(
                node.clone(),
                rdf::label(),
                Literal::new_simple_literal(fields.get("name").trim()),
            );
            let request = Request {
                create: BTreeMap::from([(
                    "it".to_owned(),
                    New {
                        kind,
                        parent: None,
                        publish: true,
                    },
                )]),
                add: format!("{} .\n{label} .\n", Triple::new(node, rdf_type(), class)),
                ..Request::default()
            };
            changeset::apply(
                &mut conn,
                &state.config.public_url,
                Author::staff(user.id),
                &request,
            )
            .await
        }
    };
    match result {
        Ok(applied) => Ok(Redirect::to(&format!(
            "/graph/{}",
            applied.created.get("it").map_or("", String::as_str)
        ))
        .into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            let value = |name| fields.get(name).to_owned();
            pages::render_with(
                status,
                &NewResource {
                    shell,
                    errors,
                    kind: value("kind"),
                    class: value("class"),
                    name: value("name"),
                },
            )
        }
    }
}

async fn history_page(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: &str,
) -> Result<History, AppError> {
    let entity = graph::get(conn, id).await?;
    let mut revisions = Vec::new();
    for revision in revise::history(conn, id).await?.into_iter().take(50) {
        let mut rows = [Vec::new(), Vec::new()];
        for (rows, added) in rows.iter_mut().zip([true, false]) {
            let changes = graph::changes(conn, revision.id, added).await?;
            rows.extend(
                changes
                    .iter()
                    .filter(|stored| stored.owner.as_deref() == Some(id))
                    .map(|stored| Row::of(&stored.triple())),
            );
        }
        let [added, removed] = rows;
        revisions.push((revision, added, removed));
    }
    Ok(History {
        title: name(conn, &entity).await?,
        entity,
        revisions,
        errors: Vec::new(),
        shell,
    })
}

async fn history(
    shell: Shell,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    pages::render(&history_page(&mut conn, shell, &id).await?)
}

async fn undo(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(revision): Path<i64>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let id = fields.get("entity");
    let origin = &state.config.public_url;
    let result = conn
        .transaction(async |conn| {
            take_turns(conn).await?;
            let undone = revise::undo(
                conn,
                origin,
                Author::staff(user.id),
                revision,
                fields.get("explanation"),
            )
            .await?;
            // Shelves and barcodes are changed where they are.
            let touched: Vec<String> =
                sql("SELECT entity_id FROM entity_revisions WHERE revision_id = $1")
                    .bind(undone.revision)
                    .values(conn)
                    .await?;
            copies::unchanged(conn, origin, &touched).await
        })
        .await;
    match result {
        Ok(()) => Ok(Redirect::to(&format!("/graph/{id}/history")).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            pages::render_with(
                status,
                &History {
                    errors,
                    ..history_page(conn, shell, id).await?
                },
            )
        }
    }
}

/// The ID in an address, or an ID
fn local(text: &str) -> &str {
    text.trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .split(['?', '#'])
        .next()
        .unwrap_or("")
}

async fn merge_page(
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: &str,
    from: &str,
) -> Result<(StatusCode, Merge), AppError> {
    let entity = graph::get(conn, id).await?;
    let mut page = Merge {
        title: name(conn, &entity).await?,
        entity,
        from: from.to_owned(),
        other: None,
        other_title: String::new(),
        errors: Vec::new(),
        shell,
    };
    let mut status = StatusCode::OK;
    if !from.is_empty() {
        match revise::preview_merge(conn, from, id).await {
            Ok(preview) => {
                let other = graph::get(conn, from).await?;
                page.other_title = name(conn, &other).await?;
                page.other = Some((other, preview));
            }
            Err(AppError::NotFound) => {
                status = StatusCode::UNPROCESSABLE_ENTITY;
                page.errors.push(FieldError::new(
                    "from",
                    "The library has nothing with this ID.",
                ));
            }
            Err(error) => {
                (status, page.errors) = pages::form_errors(error)?;
            }
        }
    }
    Ok((status, page))
}

async fn merge(
    shell: Shell,
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let raw = raw.unwrap_or_default();
    let from = url::form_urlencoded::parse(raw.as_bytes())
        .find(|(key, _)| key == "from")
        .map(|(_, value)| value.into_owned());
    let (status, page) =
        merge_page(&mut conn, shell, &id, local(&from.unwrap_or_default())).await?;
    pages::render_with(status, &page)
}

async fn do_merge(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let from = local(fields.get("from"));
    let revision = |name: &str| {
        fields
            .get(name)
            .parse::<i64>()
            .map_err(|_error| AppError::BadRequest("The form has no revision.".to_owned()))
    };
    let expected = BTreeMap::from([
        (from.to_owned(), revision("revision-from")?),
        (id.clone(), revision("revision-into")?),
    ]);
    let result = conn
        .transaction(async |conn| {
            take_turns(conn).await?;
            revise::merge(
                conn,
                &state.config.public_url,
                Author::staff(user.id),
                from,
                &id,
                expected,
                fields.get("explanation"),
            )
            .await
        })
        .await;
    match result {
        Ok(_) => Ok(Redirect::to(&format!("/id/{id}")).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            let (_, mut page) = merge_page(conn, shell, &id, from).await?;
            page.errors.extend(errors);
            pages::render_with(status, &page)
        }
    }
}

async fn retire(
    shell: Shell,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let entity = graph::get(&mut conn, &id).await?;
    pages::render(&Retire {
        title: name(&mut conn, &entity).await?,
        entity,
        errors: Vec::new(),
        shell,
    })
}

async fn do_retire(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let result = conn
        .transaction(async |conn| {
            take_turns(conn).await?;
            revise::retire(
                conn,
                &state.config.public_url,
                Author::staff(user.id),
                &id,
                fields.get("revision").parse().ok(),
                fields.get("explanation"),
            )
            .await
        })
        .await;
    match result {
        Ok(_) => Ok(Redirect::to(&format!("/graph/{id}/history")).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            let entity = graph::get(conn, &id).await?;
            pages::render_with(
                status,
                &Retire {
                    title: name(conn, &entity).await?,
                    entity,
                    errors,
                    shell,
                },
            )
        }
    }
}

async fn split_page(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    shell: Shell,
    id: &str,
) -> Result<Split, AppError> {
    let work: Option<String> = sql("SELECT work_id FROM instances WHERE id = $1")
        .bind(id)
        .value(conn)
        .await?;
    let work = view::work(
        conn,
        &state.config.public_url,
        &work.ok_or(AppError::NotFound)?,
        true,
    )
    .await?;
    let title = work.edition(id).ok_or(AppError::NotFound)?.title();
    Ok(Split {
        shell,
        work,
        id: id.to_owned(),
        title,
        into: String::new(),
        errors: Vec::new(),
    })
}

async fn split(
    State(state): State<AppState>,
    shell: Shell,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    pages::render(&split_page(&state, &mut conn, shell, &id).await?)
}

async fn do_split(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let (title, into) = (fields.get("title").trim(), local(fields.get("into")));
    let result = conn
        .transaction(async |conn| {
            take_turns(conn).await?;
            if title.is_empty() && into.is_empty() {
                return Err(AppError::field(
                    "title",
                    "Enter a title for the new work, or the ID of another one.",
                ));
            }
            let (work, node) = (revise::placeholder(), BlankNode::default());
            let statements = vec![
                Triple::new(work.clone(), rdf_type(), bf("Work")),
                Triple::new(work, bf("title"), node.clone()),
                Triple::new(node.clone(), rdf_type(), bf("Title")),
                Triple::new(node, bf("mainTitle"), Literal::new_simple_literal(title)),
            ];
            let into = Some(into).filter(|into| !into.is_empty());
            let author = Author::staff(user.id);
            revise::split_work(
                conn,
                &state.config.public_url,
                author,
                &id,
                statements,
                into,
                fields.get("explanation"),
            )
            .await
        })
        .await;
    match result {
        // A new work has nothing but its title.
        Ok((work, _)) if into.is_empty() => {
            Ok(Redirect::to(&format!("/works/{work}/edit?edition={id}")).into_response())
        }
        Ok((work, _)) => Ok(Redirect::to(&format!("/id/{work}#{id}")).into_response()),
        Err(error) => {
            let error = if matches!(error, AppError::NotFound) {
                AppError::field("into", "The library has no work with this ID.")
            } else {
                error
            };
            let (status, errors) = pages::form_errors(error)?;
            let page = split_page(&state, conn, shell, &id).await?;
            pages::render_with(
                status,
                &Split {
                    errors,
                    title: title.to_owned(),
                    into: into.to_owned(),
                    ..page
                },
            )
        }
    }
}

/// Moves copies between editions.
async fn reassign(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let (items, to) = (
        fields.all("copy").map(str::to_owned).collect::<Vec<_>>(),
        local(fields.get("edition")),
    );
    let result = conn
        .transaction(async |conn| {
            take_turns(conn).await?;
            if items.is_empty() {
                return Err(AppError::field("copies", "Choose the copies to move."));
            }
            let printed: Option<bool> = sql("SELECT NOT digital FROM instances WHERE id = $1")
                .bind(to)
                .value(conn)
                .await?;
            if printed != Some(true) {
                return Err(AppError::field(
                    "edition",
                    "The library has no printed edition with this ID.",
                ));
            }
            revise::move_items(
                conn,
                &state.config.public_url,
                Author::staff(user.id),
                &items,
                to,
                fields.get("explanation"),
            )
            .await
        })
        .await;
    match result {
        Ok(_) => Ok(Redirect::to(&format!("/id/{to}")).into_response()),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            pages::render_with(
                status,
                &Split {
                    errors,
                    ..split_page(&state, conn, shell, &id).await?
                },
            )
        }
    }
}

async fn vocabulary(shell: Shell, RawQuery(raw): RawQuery) -> Result<Response, AppError> {
    let raw = raw.unwrap_or_default();
    let text = url::form_urlencoded::parse(raw.as_bytes())
        .find(|(key, _)| key == "q")
        .map_or_default(|(_, value)| value.into_owned());
    let mut found = REGISTRY.search(&text, |_| true);
    let total = found.len();
    found.truncate(60);
    pages::render(&Vocabulary {
        shell,
        text,
        found,
        total,
    })
}

async fn ask(shell: Shell) -> Result<Response, AppError> {
    let text = "SELECT ?work ?title WHERE {\n  ?work a bf:Work ; bf:title/bf:mainTitle ?title .\n} ORDER BY ?title LIMIT 50".to_owned();
    pages::render(&Queries {
        shell,
        text,
        errors: Vec::new(),
        answer: None,
    })
}

async fn answer(shell: Shell, Conn(conn): Conn, fields: Fields) -> Result<Response, AppError> {
    let text = fields.get("query").to_owned();
    let result = match query::parse(&text) {
        Ok(query) => query::run(conn, query).await,
        Err(error) => Err(error),
    };
    match result {
        Ok(answer) => pages::render(&Queries {
            shell,
            text,
            errors: Vec::new(),
            answer: Some(answer),
        }),
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            pages::render_with(
                status,
                &Queries {
                    shell,
                    text,
                    errors,
                    answer: None,
                },
            )
        }
    }
}

impl Queries {
    /// A value in a table of results
    #[expect(
        clippy::ref_option,
        clippy::unused_self,
        reason = "called from a template"
    )]
    fn cell(&self, term: &Option<Term>) -> String {
        match term {
            Some(Term::NamedNode(node)) => rdf::curie(node.as_str()),
            Some(Term::Literal(literal)) => literal.value().to_owned(),
            Some(Term::BlankNode(node)) => node.to_string(),
            _ => String::new(),
        }
    }

    /// The ID of a resource of the library's, to link to it
    #[expect(clippy::ref_option, reason = "templates pass references")]
    fn own(&self, term: &Option<Term>) -> Option<String> {
        let Some(Term::NamedNode(node)) = term else {
            return None;
        };
        node.as_str()
            .strip_prefix(&self.shell.origin)?
            .strip_prefix("/id/")
            .map(str::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(subject: &str, property: &str, kind: &str, value: &str) -> Row {
        Row {
            subject: subject.to_owned(),
            property: property.to_owned(),
            kind: kind.to_owned(),
            value: value.to_owned(),
            detail: String::new(),
        }
    }

    #[test]
    fn rows_can_hold_any_statement() {
        let node = NamedNode::new_unchecked("http://library.test/id/w1");
        let typed = |value, datatype: &str| {
            Literal::new_typed_literal(value, NamedNode::new_unchecked(datatype))
        };
        for object in [
            Term::from(bf("Work")),
            BlankNode::new_unchecked("b1").into(),
            Literal::new_simple_literal("two\nlines ").into(),
            Literal::new_language_tagged_literal_unchecked("Эмма", "ru").into(),
            typed("2003-02", "http://www.w3.org/2001/XMLSchema#gYearMonth").into(),
            typed("150X/15XX", "http://id.loc.gov/datatypes/edtf").into(),
        ] {
            let triple = Triple::new(node.clone(), bf("title"), object);
            assert_eq!(Row::of(&triple).triple().unwrap(), triple);
        }
        assert_eq!(
            row("http://a.test/", "title", "text", "")
                .triple()
                .unwrap_err()
                .0,
            "property"
        );
        assert_eq!(
            row("http://a.test/", "bf:title", "address", "x y")
                .triple()
                .unwrap_err()
                .0,
            "value"
        );
    }

    #[test]
    fn drafts_change_without_scripts() {
        let iri = "http://library.test/id/w1";
        let mut rows = vec![
            row(iri, "bf:title", "node", "_:t"),
            row("_:t", "bf:mainTitle", "text", "Emma"),
            row(iri, "bf:x", "node", "_:one"),
        ];
        rows.extend([
            row("_:one", "rdf:first", "text", "1"),
            row("_:one", "rdf:rest", "node", "_:two"),
            row("_:two", "rdf:first", "text", "2"),
        ]);
        assert!(act(&mut rows, "up 5").is_some());
        assert_eq!((rows[3].value.as_str(), rows[5].value.as_str()), ("2", "1"));
        assert_eq!(rows[3].subject, "_:one");
        assert!(act(&mut rows, "up 3").is_none(), "it is the first");
        act(&mut rows, "remove 0").unwrap();
        assert!(
            !rows.iter().any(|row| row.subject == "_:t"),
            "nothing leads to the part any more"
        );
        act(&mut rows, &format!("nest {iri}")).unwrap();
        let [.., link, class] = rows.as_slice() else {
            panic!("too few rows")
        };
        assert_eq!(
            (&link.value, class.property.as_str()),
            (&class.subject, "rdf:type")
        );
        assert!(act(&mut rows, "remove 99").is_none() && act(&mut rows, "").is_none());
    }
}
