//! Adding works and editions: looking them up, comparing what others say, and the form that saves.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use askama::Template;
use axum::{
    Router,
    extract::{RawQuery, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use diesel_async::{AsyncConnection, AsyncPgConnection};
use uuid::Uuid;

use super::pages::{self, Shell, message_for, pages};
use crate::{
    AppError, AppState,
    auth::User,
    catalogue::{
        Field, Record,
        edit::{self, Save, Target},
        search::{self, Scope},
        view::{self, Work},
    },
    db::Conn,
    error::FieldError,
    extract::{Fields, Path},
    filters,
    graph::{self, Kind},
    inventory::{
        copies::NewCopy,
        locations::{self, Location},
    },
    sources::{
        self, Query,
        lookup::{self, Lookup, Proposal},
    },
};

/// How long a page waits for other catalogues before it shows what there is.
const WAIT: Duration = Duration::from_secs(8);

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/add", get(start))
        .route("/lookups", post(look_up))
        .route("/lookups/{id}", get(results))
        .route("/works/new", get(new).post(create))
        .route("/works/{id}/edit", get(change).post(update))
        .route("/works/{id}/suggestions", get(suggestions))
        .route("/works/{id}/suggestions/dismiss", post(dismiss))
}

/// An address's query as a form
fn params(raw: Option<&str>) -> Fields {
    Fields(
        url::form_urlencoded::parse(raw.unwrap_or_default().as_bytes())
            .into_owned()
            .collect(),
    )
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

#[derive(Template)]
#[template(path = "add.html")]
struct Add {
    shell: Shell,
    values: Fields,
    errors: Vec<FieldError>,
}

#[derive(Template)]
#[template(path = "lookup.html")]
struct Results {
    shell: Shell,
    lookup: Lookup,
    /// Works of the library that could be the book
    ours: Vec<Work>,
    /// The work that an edition is looked up for
    work: String,
    table: Option<Table>,
}

#[derive(Template)]
#[template(path = "suggestions.html")]
struct Suggestions {
    shell: Shell,
    work: Work,
    edition: String,
    proposals: Vec<Proposal>,
    table: Option<Table>,
}

#[derive(Template)]
#[template(path = "edit.html")]
struct Edit {
    shell: Shell,
    form: Form,
    errors: Vec<FieldError>,
    /// What was found to be fine without saving
    checked: String,
}
pages!(Add, Results, Suggestions, Edit);

/// What several descriptions say about the same fields
struct Table {
    columns: Vec<Column>,
    rows: Vec<Row>,
}

struct Column {
    id: String,
    name: String,
}

struct Row {
    field: Field,
    /// For each column
    values: Vec<String>,
    /// Which column is chosen at first
    chosen: usize,
    conflict: bool,
}

impl Table {
    /// `current` is what the library says, which stays unless someone chooses another value.
    fn new(
        current: Option<&Record>,
        proposals: &[Proposal],
        locked: &BTreeSet<String>,
    ) -> Option<Self> {
        let mut columns: Vec<(Column, &Record)> = Vec::new();
        if let Some(current) = current {
            columns.push((
                Column {
                    id: String::new(),
                    name: "The library".to_owned(),
                },
                current,
            ));
        }
        for proposal in proposals.iter().take(6) {
            columns.push((
                Column {
                    id: proposal.id.to_string(),
                    name: proposal.label().to_owned(),
                },
                &proposal.record.record,
            ));
        }
        if columns.len() < 2 {
            return None;
        }
        let rows = Field::all()
            .filter(|field| !locked.contains(field.key()))
            .filter_map(|field| {
                let values: Vec<String> = columns
                    .iter()
                    .map(|(_, record)| record.get(field))
                    .collect();
                let said: BTreeSet<String> = values
                    .iter()
                    .filter(|value| !value.is_empty())
                    .map(|value| sources::enrich::fold(value))
                    .collect();
                let chosen = values.iter().position(|value| !value.is_empty())?;
                let nothing_new = current.is_some() && values.iter().skip(1).all(String::is_empty);
                (!nothing_new).then_some(Row {
                    field,
                    values,
                    chosen,
                    conflict: said.len() > 1,
                })
            });
        let rows: Vec<Row> = rows.collect();
        (!rows.is_empty()).then(|| Self {
            rows,
            columns: columns.into_iter().map(|(column, _)| column).collect(),
        })
    }
}

async fn start(shell: Shell, RawQuery(raw): RawQuery) -> Result<Response, AppError> {
    pages::render(&Add {
        shell,
        values: params(raw.as_deref()),
        errors: Vec::new(),
    })
}

/// Reads what to look for. The error belongs to one of the form's fields.
fn query(fields: &Fields) -> Result<Query, AppError> {
    let (text, by) = (fields.get("q"), fields.get("by"));
    if !by.is_empty() && by != "title" {
        return Query::new(by, text).map_err(|message| AppError::field("q", message));
    }
    if by.is_empty()
        && let Some(found) = Query::detect(text)
    {
        return Ok(found);
    }
    Query::title(text, fields.get("creator"), fields.get("language"))
        .ok_or_else(|| AppError::field("q", "Enter a number or a title."))
}

async fn look_up(
    shell: Shell,
    user: User,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let query = match query(&fields) {
        Ok(query) => query,
        Err(error) => {
            let (status, errors) = pages::form_errors(error)?;
            return pages::render_with(
                status,
                &Add {
                    shell,
                    values: fields,
                    errors,
                },
            );
        }
    };
    let id = conn
        .transaction(async |conn| lookup::start(conn, user.id, &query, None).await)
        .await?;
    let work = local(fields.get("work"));
    let work = if work.is_empty() {
        String::new()
    } else {
        format!("?work={work}")
    };
    Ok(Redirect::to(&format!("/lookups/{id}{work}")).into_response())
}

async fn results(
    State(state): State<AppState>,
    shell: Shell,
    Path(id): Path<Uuid>,
    RawQuery(raw): RawQuery,
) -> Result<Response, AppError> {
    let values = params(raw.as_deref());
    // Scripts ask for changes often, so they don't wait.
    let wait = if values.has("now") {
        Duration::ZERO
    } else {
        WAIT
    };
    let lookup = lookup::wait(&state, id, wait).await?;
    let mut conn = state.db.get().await?;
    let scope = Scope {
        librarian: true,
        digital: false,
        size: 5,
        facets: false,
    };
    let text = match &lookup.query {
        Query::Title { title, .. } => search::Query {
            title: title.clone(),
            ..search::Query::default()
        },
        query => search::Query {
            text: query.value(),
            ..search::Query::default()
        },
    };
    let mut ours = Vec::new();
    for hit in search::search(&mut conn, &text, scope).await?.hits {
        ours.push(view::work(&mut conn, &state.config.public_url, &hit.work_id, true).await?);
    }
    let table = Table::new(None, &lookup.proposals, &BTreeSet::new());
    pages::render(&Results {
        shell,
        ours,
        work: local(values.get("work")).to_owned(),
        table,
        lookup,
    })
}

async fn suggestions(
    State(state): State<AppState>,
    shell: Shell,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let work = view::work(conn, &state.config.public_url, &id, true).await?;
    let proposals = lookup::suggestions(conn, &id).await?;
    let (edition, current) = match work.editions.first() {
        Some(edition) => (edition.entity.id.clone(), &edition.record),
        None => (String::new(), &work.record),
    };
    let locked = edit::locks(conn, &[&id, &edition]).await?;
    let table = Table::new(Some(current), &proposals, &locked);
    pages::render(&Suggestions {
        shell,
        work,
        edition,
        proposals,
        table,
    })
}

async fn dismiss(Path(id): Path<String>, Conn(mut conn): Conn) -> Result<Response, AppError> {
    lookup::resolve(&mut conn, &id).await?;
    Ok(Redirect::to(&format!("/id/{id}")).into_response())
}

/// The form for a work and one of its editions, with what was entered
#[derive(Default)]
struct Form {
    /// Empty for a new work
    work: String,
    /// The title of that work
    work_title: String,
    /// Empty for a new edition
    edition: String,
    /// Whether the form is for an existing work, and not only adds an edition to it
    exists: bool,
    record: Record,
    /// What was typed, if it can't be read
    typed: BTreeMap<&'static str, String>,
    locks: BTreeSet<String>,
    expected: BTreeMap<String, i64>,
    proposal: String,
    sources: Vec<String>,
    digital: bool,
    draft: bool,
    copy: Option<NewCopy>,
    locations: Vec<Location>,
    explanation: String,
}

impl Form {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "templates pass references"
    )]
    fn value(&self, field: &Field) -> String {
        self.typed
            .get(field.key())
            .cloned()
            .unwrap_or_else(|| self.record.get(*field))
    }

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "templates pass references"
    )]
    fn has_code(&self, field: &Field, code: &str) -> bool {
        self.value(field).split(' ').any(|known| known == code)
    }

    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "templates pass references"
    )]
    fn is_locked(&self, field: &Field) -> bool {
        self.locks.contains(field.key())
    }

    /// Groups of fields. Only the first are needed for most books.
    fn groups(&self) -> Vec<(&'static str, bool, Vec<Field>)> {
        use Field as F;
        let mut groups = Vec::new();
        if self.work.is_empty() || self.exists {
            groups.push((
                "The work",
                true,
                vec![
                    F::Title,
                    F::Subtitle,
                    F::Contributors,
                    F::Languages,
                    F::Contents,
                    F::Summary,
                ],
            ));
            groups.push((
                "More about the work",
                false,
                vec![
                    F::TitleLanguage,
                    F::PartNumber,
                    F::PartName,
                    F::VariantTitles,
                    F::Hub,
                    F::Subjects,
                    F::Classifications,
                    F::Relations,
                ],
            ));
        }
        if !self.exists || !self.edition.is_empty() {
            groups.push((
                "This edition",
                true,
                vec![
                    F::Publisher,
                    F::Place,
                    F::Published,
                    F::Edition,
                    F::Identifiers,
                    F::Carriers,
                    F::Extent,
                ],
            ));
            groups.push((
                "More about this edition",
                false,
                vec![
                    F::EditionTitle,
                    F::EditionSubtitle,
                    F::EditionContributors,
                    F::Responsibility,
                    F::Copyright,
                    F::Provisions,
                    F::Series,
                ],
            ));
        }
        groups
    }

    fn fields(&self) -> Vec<Field> {
        self.groups()
            .into_iter()
            .flat_map(|(.., fields)| fields)
            .collect()
    }

    fn heading(&self) -> &'static str {
        match (self.exists, self.work.is_empty()) {
            (true, _) => "Edit",
            (_, true) => "Add a book",
            _ => "Add an edition",
        }
    }
}

impl Edit {
    /// Groups that have something in them aren't hidden.
    fn is_open(&self, group: &(&'static str, bool, Vec<Field>)) -> bool {
        let used = |field: &Field| {
            !self.form.value(field).is_empty() || !message_for(&self.errors, field.key()).is_empty()
        };
        group.1 || group.2.iter().any(used)
    }
}

/// Takes each field from the description that was chosen for it.
async fn chosen(
    conn: &mut AsyncPgConnection,
    fields: &Fields,
    mut record: Record,
) -> Result<(Record, Vec<String>), AppError> {
    let mut known: BTreeMap<Uuid, Proposal> = BTreeMap::new();
    for field in Field::all() {
        if let Ok(id) = fields.get(&format!("from-{}", field.key())).parse::<Uuid>() {
            if let std::collections::btree_map::Entry::Vacant(entry) = known.entry(id) {
                entry.insert(lookup::proposal(conn, id).await?);
            }
            if let Some(proposal) = known.get(&id) {
                record.copy(field, &proposal.record.record);
            }
        }
    }
    let mut names: Vec<String> = known
        .values()
        .map(|proposal| proposal.label().to_owned())
        .collect();
    names.dedup();
    Ok((record, names))
}

/// Fills in what a form needs besides its values.
async fn complete(conn: &mut AsyncPgConnection, form: &mut Form) -> Result<(), AppError> {
    if !form.exists {
        form.locations = locations::tree(conn).await?;
        form.locations.retain(|location| location.active);
    }
    if !form.work.is_empty() {
        let work = graph::get_active(conn, &form.work, Kind::Work).await?;
        form.work_title = crate::sql::sql("SELECT title FROM search_documents WHERE work_id = $1")
            .bind(&work.id)
            .value(conn)
            .await?
            .unwrap_or_else(|| work.id.clone());
        form.draft = work.state == graph::State::Draft;
    }
    if !form.edition.is_empty() {
        form.draft |= graph::get_active(conn, &form.edition, Kind::Instance)
            .await?
            .state
            == graph::State::Draft;
    }
    Ok(())
}

async fn new(
    shell: Shell,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let values = params(raw.as_deref());
    let mut form = Form {
        work: local(values.get("work")).to_owned(),
        digital: values.has("digital"),
        draft: true,
        copy: Some(NewCopy::default()),
        ..Form::default()
    };
    if let Ok(id) = values.get("proposal").parse() {
        let proposal = lookup::proposal(conn, id).await?;
        form.proposal = id.to_string();
        form.sources = vec![proposal.label().to_owned()];
        form.record = proposal.record.record;
        form.digital |= form.record.carriers.iter().any(|carrier| carrier == "cr");
    } else {
        // Keeps what someone looked for in vain.
        let isbn = crate::catalogue::record::normalize_isbn(values.get("q"));
        let (field, text) = match &isbn {
            Some(isbn) => (Field::Identifiers, format!("isbn {isbn}")),
            None => (Field::Title, values.get("q").to_owned()),
        };
        let _ = form.record.set(field, &text);
    }
    let (record, sources) = chosen(conn, &values, form.record).await?;
    form.record = record;
    form.sources.extend(sources);
    form.sources.dedup();
    complete(conn, &mut form).await?;
    pages::render(&Edit {
        shell,
        form,
        errors: Vec::new(),
        checked: String::new(),
    })
}

async fn change(
    State(state): State<AppState>,
    shell: Shell,
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
    Conn(mut conn): Conn,
) -> Result<Response, AppError> {
    let conn = &mut *conn;
    let values = params(raw.as_deref());
    let mut form = existing(&state, conn, &id, local(values.get("edition"))).await?;
    let (record, sources) = chosen(conn, &values, form.record).await?;
    form.record = record;
    form.sources = sources;
    form.proposal = Field::all()
        .map(|field| values.get(&format!("from-{}", field.key())))
        .find(|id| !id.is_empty())
        .unwrap_or("")
        .to_owned();
    complete(conn, &mut form).await?;
    pages::render(&Edit {
        shell,
        form,
        errors: Vec::new(),
        checked: String::new(),
    })
}

/// The form as it is before anyone changes anything
async fn existing(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    work: &str,
    edition: &str,
) -> Result<Form, AppError> {
    let shown = view::work(conn, &state.config.public_url, work, true).await?;
    let mut expected = BTreeMap::from([(work.to_owned(), shown.entity.revision)]);
    let record = if edition.is_empty() {
        shown.record
    } else {
        let edition = shown.edition(edition).ok_or(AppError::NotFound)?;
        expected.insert(edition.entity.id.clone(), edition.entity.revision);
        edition.record.clone()
    };
    let locks = edit::locks(conn, &[work, edition]).await?;
    Ok(Form {
        work: work.to_owned(),
        edition: edition.to_owned(),
        exists: true,
        record,
        locks,
        expected,
        ..Form::default()
    })
}

/// Reads what was entered over what the form showed.
fn read(form: &mut Form, fields: &Fields) -> Vec<FieldError> {
    let shown = form.fields();
    let text = |field: Field| {
        shown.contains(&field).then(|| {
            fields
                .all(field.key())
                .collect::<Vec<_>>()
                .join(if field.is_codes() { " " } else { "\n" })
        })
    };
    let (record, mut errors) = edit::read(text, std::mem::take(&mut form.record));
    form.record = record;
    for error in &errors {
        if let Some(field) = Field::all().find(|field| field.key() == error.path) {
            form.typed
                .insert(field.key(), text(field).unwrap_or_default());
        }
    }
    form.locks = fields.all("lock").map(str::to_owned).collect();
    fields.get("proposal").clone_into(&mut form.proposal);
    form.sources = fields.all("source").map(str::to_owned).collect();
    fields.get("explanation").clone_into(&mut form.explanation);
    form.digital = fields.has("digital");
    for (name, value) in &fields.0 {
        if let Some(id) = name.strip_prefix("revision-")
            && let Ok(revision) = value.parse()
        {
            form.expected.insert(id.to_owned(), revision);
        }
    }
    form.copy = (!form.exists).then(|| NewCopy {
        barcode: fields.get("barcode").to_owned(),
        location: fields.get("location").to_owned(),
        shelf_mark: fields.get("shelfMark").to_owned(),
        condition: fields.get("condition").to_owned(),
        ..NewCopy::default()
    });
    if form.record.title.is_empty()
        && form.typed.is_empty()
        && form.work.is_empty()
        && fields.get("action") == "publish"
    {
        errors.push(FieldError::new(
            "title",
            "Enter a title, or save this as a draft.",
        ));
    }
    errors
}

async fn create(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let mut form = Form {
        work: local(fields.get("work")).to_owned(),
        ..Form::default()
    };
    let errors = read(&mut form, &fields);
    let target = if form.work.is_empty() {
        Target::NewWork
    } else {
        Target::NewEdition(form.work.clone())
    };
    let with_copy = fields.has("with_copy") && !form.digital;
    save(
        &state, shell, &user, &mut conn, &fields, form, target, with_copy, errors,
    )
    .await
}

async fn update(
    State(state): State<AppState>,
    shell: Shell,
    user: User,
    Path(id): Path<String>,
    Conn(mut conn): Conn,
    fields: Fields,
) -> Result<Response, AppError> {
    let edition = local(fields.get("edition")).to_owned();
    let mut form = existing(&state, &mut conn, &id, &edition).await?;
    let errors = read(&mut form, &fields);
    let target = Target::Existing {
        work: id,
        instance: (!edition.is_empty()).then_some(edition),
    };
    save(
        &state, shell, &user, &mut conn, &fields, form, target, false, errors,
    )
    .await
}

#[expect(
    clippy::too_many_arguments,
    reason = "these are the parts of two similar requests"
)]
async fn save(
    state: &AppState,
    shell: Shell,
    user: &User,
    conn: &mut AsyncPgConnection,
    fields: &Fields,
    mut form: Form,
    target: Target,
    with_copy: bool,
    mut errors: Vec<FieldError>,
) -> Result<Response, AppError> {
    let action = fields.get("action");
    let mut status = StatusCode::UNPROCESSABLE_ENTITY;
    let mut checked = String::new();
    if errors.is_empty() {
        let save = Save {
            record: form.record.clone(),
            target,
            digital: form.digital,
            publish: action == "publish",
            expected: form.expected.clone(),
            proposal: form.proposal.parse().ok(),
            copy: form.copy.clone().filter(|_| with_copy),
            locks: form.exists.then(|| form.locks.clone()),
            explanation: form.explanation.clone(),
        };
        // Enter in any field only checks the form, so that a scanner can't save half a record.
        let saving = matches!(action, "publish" | "draft");
        match run(state, conn, user, save, saving).await {
            Ok(Some(saved)) => {
                let place = saved.instance.map_or_default(|id| format!("#{id}"));
                let to = match saved.copy {
                    Some(copy) => format!("/copies/{}?added", copy.id),
                    None => format!("/id/{}{place}", saved.work),
                };
                return Ok(Redirect::to(&to).into_response());
            }
            Ok(None) => {
                "Everything fits. Nothing was saved yet.".clone_into(&mut checked);
                status = StatusCode::OK;
            }
            Err(AppError::Stale(message)) => {
                status = StatusCode::PRECONDITION_FAILED;
                errors = conflicts(state, conn, &mut form, message).await?;
            }
            Err(error) => (status, errors) = pages::form_errors(error)?,
        }
    }
    complete(conn, &mut form).await?;
    let page = Edit {
        shell,
        form,
        errors,
        checked,
    };
    if status == StatusCode::OK {
        pages::render_draft(&page)
    } else {
        pages::render_with(status, &page)
    }
}

/// Saves, or finds out whether saving would work.
async fn run(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    user: &User,
    save: Save,
    saving: bool,
) -> Result<Option<edit::Saved>, AppError> {
    enum Ended {
        Checked,
        Error(AppError),
    }
    impl From<diesel::result::Error> for Ended {
        fn from(error: diesel::result::Error) -> Self {
            Self::Error(error.into())
        }
    }
    let result = conn
        .transaction(async |conn| {
            let saved = edit::save(conn, &state.config, user.id, save)
                .await
                .map_err(Ended::Error)?;
            if saving {
                Ok(saved)
            } else {
                Err(Ended::Checked)
            }
        })
        .await;
    match result {
        Ok(saved) => Ok(Some(saved)),
        Err(Ended::Checked) => Ok(None),
        Err(Ended::Error(error)) => Err(error),
    }
}

/// Explains what someone else changed, next to what was entered. Sending the form again replaces it.
async fn conflicts(
    state: &AppState,
    conn: &mut AsyncPgConnection,
    form: &mut Form,
    message: String,
) -> Result<Vec<FieldError>, AppError> {
    let now = existing(state, conn, &form.work, &form.edition).await?;
    let mut errors = vec![FieldError::new(
        "",
        format!(
            "{message} What you entered is still here. Compare it, then save again to replace theirs."
        ),
    )];
    for field in form.fields() {
        let theirs = now.record.get(field);
        if theirs != form.record.get(field) {
            let theirs = if theirs.is_empty() {
                "Now it is empty.".to_owned()
            } else {
                format!("Now it says: {theirs}")
            };
            errors.push(FieldError::new(field.key(), theirs));
        }
    }
    form.expected = now.expected;
    Ok(errors)
}
