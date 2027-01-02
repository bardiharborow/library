//! Physical copies: adding them, moving them, and what state they are in.

use std::collections::{BTreeMap, HashSet};

use anyhow::Context;
use diesel_async::{AsyncConnection, AsyncPgConnection};
use oxrdf::{BlankNode, Literal, NamedNode, NamedOrBlankNode, Term, Triple};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use super::{
    barcode,
    locations::{self, Location},
    organization, take_turns,
};
use crate::{
    AppError,
    catalogue::record::clean,
    graph::{self, Author, ChangeSet, Kind, State, Stored, entity_iri, get_active, load},
    rdf::{RDF, bf, iri, label, rdf_type, text, triple},
    sql::sql,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Copy {
    pub id: String,
    pub instance_id: String,
    pub work_id: String,
    pub title: String,
    pub barcode: String,
    pub state: String,
    pub condition: String,
    pub location_id: String,
    pub location: String,
    pub location_code: String,
    pub shelf_mark: String,
    pub staff_note: String,
    pub version: i32,
}

impl Copy {
    pub fn state_label(&self) -> &'static str {
        state_label(&self.state)
    }
}

pub const STATES: &[(&str, &str)] = &[
    ("intake", "Being prepared"),
    ("shelved", "On the shelf"),
    ("missing", "Missing"),
    ("repair", "Under repair"),
    ("withdrawn", "Withdrawn"),
];

pub fn state_label(state: &str) -> &'static str {
    STATES
        .iter()
        .find(|(key, _)| *key == state)
        .map_or("", |(_, label)| label)
}

pub const COLUMNS: &str = "SELECT copies.*, items.instance_id, instances.work_id,
    coalesce(search_documents.title, '') AS title, location_path(location_id) AS location,
    locations.scan_code AS location_code
    FROM copies JOIN items ON items.id = copies.id JOIN instances ON instances.id = instance_id
    JOIN locations ON locations.id = location_id
    LEFT JOIN search_documents ON search_documents.work_id = instances.work_id";

pub async fn get(conn: &mut AsyncPgConnection, id: &str) -> Result<Copy, AppError> {
    let copy = sql(format!("{COLUMNS} WHERE copies.id = $1"))
        .bind(id)
        .optional(conn)
        .await?;
    copy.ok_or(AppError::NotFound)
}

/// Finds a copy by its current barcode.
pub async fn by_barcode(
    conn: &mut AsyncPgConnection,
    code: &str,
) -> Result<Option<Copy>, AppError> {
    sql(format!("{COLUMNS} WHERE copies.barcode = $1"))
        .bind(barcode::normalize(code))
        .optional(conn)
        .await
}

/// The copies of a work's editions.
pub async fn of_work(conn: &mut AsyncPgConnection, work: &str) -> Result<Vec<Copy>, AppError> {
    sql(format!(
        "{COLUMNS} WHERE instances.work_id = $1 ORDER BY shelf_mark, copies.barcode"
    ))
    .bind(work)
    .all(conn)
    .await
}

/// A location and everything in it.
pub async fn in_location(
    conn: &mut AsyncPgConnection,
    location: &str,
) -> Result<Vec<Copy>, AppError> {
    sql(format!(
        "{COLUMNS} WHERE copies.state <> 'withdrawn' AND location_id IN (
            WITH RECURSIVE inside AS (
                SELECT id FROM locations WHERE id = $1
                UNION SELECT locations.id FROM locations JOIN inside ON parent_id = inside.id
            ) SELECT id FROM inside)
        ORDER BY location, shelf_mark, title, copies.barcode"
    ))
    .bind(location)
    .all(conn)
    .await
}

/// Who changes the inventory, and where.
pub struct Desk<'a> {
    pub conn: &'a mut AsyncPgConnection,
    pub origin: &'a Url,
    pub author: Author,
    pub library: &'a str,
    /// From the request, so that sending it twice has no effect
    pub key: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct NewCopy {
    /// Its ID or address
    pub instance: String,
    /// Made up if it's empty
    pub barcode: String,
    /// The location's code or ID. By default, the one for copies without a shelf.
    pub location: String,
    pub shelf_mark: String,
    pub condition: String,
    pub note: String,
    /// `intake` or `shelved`. By default, whatever fits the location.
    pub state: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RowResult {
    pub barcode: String,
    pub copy_id: Option<String>,
    /// Empty if it worked
    pub problem: String,
}

/// Adds a copy. Must run in a transaction.
#[expect(
    clippy::similar_names,
    reason = "these are the words that the catalogue uses"
)]
pub async fn add(desk: &mut Desk<'_>, new: &NewCopy) -> Result<Copy, AppError> {
    take_turns(desk.conn).await?;
    let instance = local(&new.instance);
    let edition = get_active(desk.conn, instance, Kind::Instance)
        .await
        .map_err(|error| match error {
            AppError::NotFound => {
                AppError::field("instance", "The library doesn’t have this edition.")
            }
            error => error,
        })?;
    let digital: Option<bool> = sql("SELECT digital FROM instances WHERE id = $1")
        .bind(instance)
        .value(desk.conn)
        .await?;
    if digital == Some(true) {
        return Err(AppError::field(
            "instance",
            "This is a digital edition. Add an edition for the printed book first.",
        ));
    }
    let location = destination(desk, &new.location).await?;
    let state = match new.state.as_str() {
        "" | "intake" | "shelved" => {
            if location.intake {
                "intake"
            } else {
                "shelved"
            }
        }
        _ => {
            return Err(AppError::field(
                "state",
                "A new copy is either being prepared or on a shelf.",
            ));
        }
    };
    if new.state == "shelved" && location.intake {
        return Err(AppError::field(
            "location",
            "Choose a shelf. This place is for copies that aren’t on one yet.",
        ));
    }
    let code = match barcode::normalize(&new.barcode) {
        code if code.is_empty() => generate(desk.conn).await?,
        code => code,
    };
    check_new(desk.conn, &code, "barcode").await?;
    let shelf_mark = short(&new.shelf_mark, "shelfMark")?;
    let condition = short(&new.condition, "condition")?;
    let note = clean(&new.note, true);

    let organization = organization(desk.conn, desk.origin, desk.author, desk.library).await?;
    let mut change = ChangeSet::new("add a copy");
    let id = change.entity(Kind::Item, edition.state, Some(instance));
    let node = NamedNode::new_unchecked(entity_iri(desk.origin, &id));
    let mut statements = vec![
        triple(node.clone(), rdf_type(), bf("Item")),
        triple(node.clone(), bf("itemOf"), edition.node()),
        triple(node.clone(), bf("heldBy"), organization),
        triple(
            node.clone(),
            bf("sublocation"),
            place(desk.origin, &location.id),
        ),
    ];
    statements.extend(barcode_statements(&node, &code));
    statements.extend(shelf_mark_statements(&node, &shelf_mark));
    change.state(&id, statements);
    // The rows refer to each other, which Postgres checks at the end.
    graph::commit(desk.conn, desk.origin, desk.author, &change).await?;
    sql(
        "WITH code AS (INSERT INTO barcodes (value, copy_id) VALUES ($2, $1))
        INSERT INTO copies (id, barcode, state, condition, location_id, shelf_mark, staff_note)
        VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(&id)
    .bind(&code)
    .bind(state)
    .bind(condition)
    .bind(&location.id)
    .bind(shelf_mark)
    .bind(note)
    .run(desk.conn)
    .await?;
    record(desk, &id, "add", None, &location.id, None, state, "", None).await?;
    get(desk.conn, &id).await
}

/// Reads an ID out of an address.
fn local(text: &str) -> &str {
    text.trim().rsplit('/').next().unwrap_or("")
}

async fn destination(desk: &mut Desk<'_>, code: &str) -> Result<Location, AppError> {
    if code.trim().is_empty() {
        return locations::intake(desk.conn, desk.origin, desk.author).await;
    }
    let location = locations::by_code(desk.conn, code).await?;
    let location =
        location.ok_or_else(|| AppError::field("location", "No location has this code."))?;
    if !location.active {
        return Err(AppError::field(
            "location",
            "This location is no longer in use.",
        ));
    }
    Ok(location)
}

fn short(value: &str, field: &str) -> Result<String, AppError> {
    let value = clean(value, false);
    if value.chars().count() > 200 {
        return Err(AppError::field(
            field,
            "This can have up to 200 characters.",
        ));
    }
    Ok(value)
}

/// A barcode for a book that has none.
async fn generate(conn: &mut AsyncPgConnection) -> Result<String, AppError> {
    loop {
        let number: i64 = sql("SELECT nextval('barcode_numbers')")
            .value(conn)
            .await?
            .context("no number")?;
        let code = format!("LIB{number:07}");
        if check_new(conn, &code, "barcode").await.is_ok() {
            return Ok(code);
        }
    }
}

/// Refuses codes that are, or ever were, on something else.
async fn check_new(conn: &mut AsyncPgConnection, code: &str, field: &str) -> Result<(), AppError> {
    if let Some(problem) = barcode::problem(code) {
        return Err(AppError::field(field, problem));
    }
    let used: Option<Option<String>> = sql("SELECT retired_at::text FROM barcodes WHERE value = $1
        UNION ALL SELECT 'location' FROM locations WHERE scan_code = $1")
    .bind(code)
    .value(conn)
    .await?;
    let problem = match used {
        None => return Ok(()),
        Some(None) => format!("Another copy has the barcode {code}."),
        Some(Some(what)) if what == "location" => format!("{code} is the code of a location."),
        Some(Some(_)) => {
            format!("The barcode {code} was replaced before, so it can’t be used again.")
        }
    };
    Err(AppError::field(field, problem))
}

fn place(origin: &Url, location: &str) -> NamedNode {
    NamedNode::new_unchecked(entity_iri(origin, location))
}

fn barcode_statements(item: &NamedNode, code: &str) -> Vec<Triple> {
    let node = BlankNode::default();
    vec![
        triple(item.clone(), bf("identifiedBy"), node.clone()),
        triple(node.clone(), rdf_type(), bf("Barcode")),
        triple(node, iri(RDF, "value"), Literal::new_simple_literal(code)),
    ]
}

fn shelf_mark_statements(item: &NamedNode, shelf_mark: &str) -> Vec<Triple> {
    if shelf_mark.is_empty() {
        return Vec::new();
    }
    let node = BlankNode::default();
    vec![
        triple(item.clone(), bf("shelfMark"), node.clone()),
        triple(node.clone(), rdf_type(), bf("ShelfMark")),
        triple(node, label(), text(shelf_mark, "")),
    ]
}

/// The statements with this property of a copy, and those about the nodes that they lead to.
fn about(
    stored: &[Stored],
    item: &NamedNode,
    property: &NamedNode,
    class: Option<&str>,
) -> Vec<i64> {
    let mut ids = Vec::new();
    for link in stored.iter().filter(|s| {
        s.quad.subject == NamedOrBlankNode::from(item.clone()) && s.quad.predicate == *property
    }) {
        let Term::BlankNode(node) = &link.quad.object else {
            if class.is_none() {
                ids.push(link.id);
            }
            continue;
        };
        let node = NamedOrBlankNode::from(node.clone());
        let own: Vec<&Stored> = stored.iter().filter(|s| s.quad.subject == node).collect();
        let fits = class.is_none_or(|class| {
            own.iter()
                .any(|s| s.quad.predicate == rdf_type() && s.quad.object == Term::from(bf(class)))
        });
        if fits {
            ids.push(link.id);
            ids.extend(own.iter().map(|s| s.id));
        }
    }
    ids
}

/// What changes about a copy. Missing values stay as they are.
#[derive(Default)]
struct Change<'a> {
    action: &'a str,
    state: Option<&'a str>,
    location: Option<&'a Location>,
    barcode: Option<String>,
    shelf_mark: Option<String>,
    condition: Option<String>,
    note: Option<String>,
    reason: &'a str,
    stocktake: Option<Uuid>,
}

async fn apply(desk: &mut Desk<'_>, old: &Copy, change: Change<'_>) -> Result<Copy, AppError> {
    let node = NamedNode::new_unchecked(entity_iri(desk.origin, &old.id));
    let stored = load(desk.conn, std::slice::from_ref(&old.id)).await?;
    let mut graph_change = ChangeSet::new(change.action);
    graph_change.explanation = change.reason.to_owned();
    if let Some(location) = change
        .location
        .filter(|location| location.id != old.location_id)
    {
        graph_change
            .remove
            .extend(about(&stored, &node, &bf("sublocation"), None));
        graph_change.state(
            &old.id,
            [triple(
                node.clone(),
                bf("sublocation"),
                place(desk.origin, &location.id),
            )],
        );
    }
    if let Some(code) = &change.barcode {
        graph_change
            .remove
            .extend(about(&stored, &node, &bf("identifiedBy"), Some("Barcode")));
        graph_change.state(&old.id, barcode_statements(&node, code));
    }
    if let Some(mark) = change
        .shelf_mark
        .as_ref()
        .filter(|mark| **mark != old.shelf_mark)
    {
        graph_change
            .remove
            .extend(about(&stored, &node, &bf("shelfMark"), None));
        graph_change.state(&old.id, shelf_mark_statements(&node, mark));
    }
    let state = change.state.unwrap_or(&old.state);
    // Members don't see what was withdrawn. Its siblings and its edition stay.
    if state == "withdrawn" && old.state != "withdrawn" {
        graph_change.states.insert(old.id.clone(), State::Retired);
    } else if state != "withdrawn" && old.state == "withdrawn" {
        let edition = graph::get(desk.conn, &old.instance_id).await?;
        graph_change.states.insert(old.id.clone(), edition.state);
    }
    if !graph_change.is_empty() {
        graph::commit(desk.conn, desk.origin, desk.author, &graph_change).await?;
    }
    let location = change
        .location
        .map_or(&old.location_id, |location| &location.id);
    sql(
        "UPDATE copies SET state = $2, location_id = $3, barcode = coalesce($4, barcode),
            shelf_mark = coalesce($5, shelf_mark), condition = coalesce($6, condition),
            staff_note = coalesce($7, staff_note), version = version + 1
        WHERE id = $1",
    )
    .bind(&old.id)
    .bind(state)
    .bind(location)
    .bind(change.barcode)
    .bind(change.shelf_mark)
    .bind(change.condition)
    .bind(change.note)
    .run(desk.conn)
    .await?;
    let from = Some(old.location_id.as_str());
    record(
        desk,
        &old.id,
        change.action,
        from,
        location,
        Some(&old.state),
        state,
        change.reason,
        change.stocktake,
    )
    .await?;
    get(desk.conn, &old.id).await
}

#[expect(clippy::too_many_arguments, reason = "these are a row's columns")]
async fn record(
    desk: &mut Desk<'_>,
    copy: &str,
    action: &str,
    from: Option<&str>,
    to: &str,
    from_state: Option<&str>,
    to_state: &str,
    reason: &str,
    stocktake: Option<Uuid>,
) -> Result<(), AppError> {
    sql("INSERT INTO movements (copy_id, action, from_location, to_location, from_state, to_state, reason, actor, request_key, stocktake_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)")
    .bind(copy)
    .bind(action)
    .bind(from)
    .bind(to)
    .bind(from_state)
    .bind(to_state)
    .bind(reason)
    .bind(desk.author.user)
    .bind(desk.key.as_deref().filter(|key| !key.is_empty()))
    .bind(stocktake)
    .run(desk.conn)
    .await?;
    Ok(())
}

/// Locks a copy and checks that nobody has changed it since.
async fn current(conn: &mut AsyncPgConnection, id: &str, version: i32) -> Result<Copy, AppError> {
    take_turns(conn).await?;
    let copy = get(conn, id).await?;
    if copy.version != version {
        return Err(AppError::Stale(format!(
            "Someone else has changed the copy {} in the meantime. It is in {} now.",
            copy.barcode, copy.location
        )));
    }
    Ok(copy)
}

/// Marks a copy missing, found, under repair and so on. Must run in a transaction.
pub async fn act(
    desk: &mut Desk<'_>,
    id: &str,
    version: i32,
    action: Action,
    location: &str,
    reason: &str,
) -> Result<Copy, AppError> {
    act_in(desk, id, version, action, location, reason, None).await
}

pub(super) async fn act_in(
    desk: &mut Desk<'_>,
    id: &str,
    version: i32,
    action: Action,
    location: &str,
    reason: &str,
    stocktake: Option<Uuid>,
) -> Result<Copy, AppError> {
    let old = current(desk.conn, id, version).await?;
    let reason = clean(reason, false);
    if !action.applies_to(&old.state) {
        let (action, state) = (
            action.label().to_lowercase(),
            old.state_label().to_lowercase(),
        );
        return Err(AppError::Conflict(format!(
            "You can’t do this for {}: {action}. The copy is {state}.",
            old.barcode
        )));
    }
    if matches!(action, Action::Withdraw | Action::Reinstate) && reason.is_empty() {
        return Err(AppError::field("reason", "Say why."));
    }
    let mut place = None;
    let state = match action {
        Action::Missing => "missing",
        Action::Repair => "repair",
        Action::Withdraw => "withdrawn",
        Action::Find | Action::Restore | Action::Reinstate | Action::Move => {
            if location.trim().is_empty() && matches!(action, Action::Reinstate | Action::Move) {
                return Err(AppError::field("location", "Scan or enter a location."));
            }
            let code = if location.trim().is_empty() {
                old.location_id.as_str()
            } else {
                location
            };
            let found = destination(desk, code).await?;
            let state = if found.intake { "intake" } else { "shelved" };
            place = Some(found);
            state
        }
    };
    let change = Change {
        action: action.key(),
        state: Some(state),
        location: place.as_ref(),
        reason: &reason,
        stocktake,
        ..Change::default()
    };
    apply(desk, &old, change).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Move,
    Missing,
    Find,
    Repair,
    Restore,
    Withdraw,
    Reinstate,
}

impl Action {
    pub const ALL: [Self; 7] = [
        Self::Move,
        Self::Missing,
        Self::Find,
        Self::Repair,
        Self::Restore,
        Self::Withdraw,
        Self::Reinstate,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Missing => "missing",
            Self::Find => "find",
            Self::Repair => "repair",
            Self::Restore => "restore",
            Self::Withdraw => "withdraw",
            Self::Reinstate => "reinstate",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Move => "Move",
            Self::Missing => "Mark as missing",
            Self::Find => "Mark as found",
            Self::Repair => "Send to repair",
            Self::Restore => "Return from repair",
            Self::Withdraw => "Withdraw",
            Self::Reinstate => "Take back into the library",
        }
    }

    pub fn applies_to(self, state: &str) -> bool {
        match self {
            Self::Move => matches!(state, "intake" | "shelved"),
            Self::Missing => matches!(state, "intake" | "shelved" | "repair"),
            Self::Find => state == "missing",
            Self::Repair => matches!(state, "intake" | "shelved" | "missing"),
            Self::Restore => state == "repair",
            Self::Withdraw => state != "withdrawn",
            Self::Reinstate => state == "withdrawn",
        }
    }
}

/// Changes what is written about a copy. Must run in a transaction.
pub async fn edit(
    desk: &mut Desk<'_>,
    id: &str,
    version: i32,
    shelf_mark: &str,
    condition: &str,
    note: &str,
) -> Result<Copy, AppError> {
    let old = current(desk.conn, id, version).await?;
    let change = Change {
        action: "edit",
        shelf_mark: Some(short(shelf_mark, "shelfMark")?),
        condition: Some(short(condition, "condition")?),
        note: Some(clean(note, true)),
        ..Change::default()
    };
    apply(desk, &old, change).await
}

/// Puts a new label on a copy. The old one never means anything else again. Must run in a transaction.
pub async fn replace_barcode(
    desk: &mut Desk<'_>,
    id: &str,
    version: i32,
    code: &str,
    reason: &str,
) -> Result<Copy, AppError> {
    let old = current(desk.conn, id, version).await?;
    let reason = clean(reason, false);
    if reason.is_empty() {
        return Err(AppError::field("reason", "Say why the label is replaced."));
    }
    let code = match barcode::normalize(code) {
        code if code.is_empty() => generate(desk.conn).await?,
        code => code,
    };
    check_new(desk.conn, &code, "barcode").await?;
    sql("UPDATE barcodes SET retired_at = now(), reason = $2 WHERE value = $1")
        .bind(&old.barcode)
        .bind(&reason)
        .run(desk.conn)
        .await?;
    sql("INSERT INTO barcodes (value, copy_id) VALUES ($1, $2)")
        .bind(&code)
        .bind(id)
        .run(desk.conn)
        .await?;
    let change = Change {
        action: "relabel",
        barcode: Some(code),
        reason: &reason,
        ..Change::default()
    };
    apply(desk, &old, change).await
}

/// One scanned barcode, and what moving it would do.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveRow {
    pub barcode: String,
    pub copy: Option<Copy>,
    /// Why it can't be moved
    pub problem: String,
    /// Something to know before confirming
    pub remark: String,
}

/// What would happen to each copy, without changing anything.
pub async fn preview_move(
    conn: &mut AsyncPgConnection,
    destination: &Location,
    codes: &[String],
) -> Result<Vec<MoveRow>, AppError> {
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for code in codes
        .iter()
        .map(|code| barcode::normalize(code))
        .filter(|code| !code.is_empty())
    {
        let copy = by_barcode(conn, &code).await?;
        let (mut problem, mut remark) = (String::new(), String::new());
        if !seen.insert(code.clone()) {
            "This was scanned twice.".clone_into(&mut problem);
        } else if let Some(copy) = &copy {
            match copy.state.as_str() {
                "withdrawn" => {
                    "This copy was withdrawn. Take it back first.".clone_into(&mut problem);
                }
                "repair" => "This copy is under repair. Return it from repair first."
                    .clone_into(&mut problem),
                "missing" => {
                    "This copy was missing, and counts as found now.".clone_into(&mut remark);
                }
                _ if copy.location_id == destination.id => {
                    "It is already there.".clone_into(&mut remark);
                }
                _ => {}
            }
        } else {
            let retired: Option<String> = sql(
                "SELECT copies.barcode FROM barcodes JOIN copies ON copies.id = copy_id WHERE value = $1",
            )
            .bind(&code)
            .value(conn)
            .await?;
            problem = match retired {
                Some(new) => format!("This label was replaced by {new}."),
                None => "No copy has this barcode.".to_owned(),
            };
        }
        rows.push(MoveRow {
            barcode: code,
            copy,
            problem,
            remark,
        });
    }
    Ok(rows)
}

/// Moves copies, each on its own: one that changed since the preview doesn't stop the others.
pub async fn move_all(
    desk: &mut Desk<'_>,
    destination: &str,
    copies: &[(String, i32)],
    reason: &str,
) -> Result<Vec<RowResult>, AppError> {
    let place = self::destination(desk, destination).await?;
    let mut results = Vec::new();
    for (id, version) in copies {
        // A repeated request finds its own movement.
        if let Some(key) = desk.key.as_deref().filter(|key| !key.is_empty()) {
            let done: Option<String> = sql("SELECT copies.barcode FROM movements JOIN copies ON copies.id = copy_id WHERE copy_id = $1 AND request_key = $2")
                .bind(id)
                .bind(key)
                .value(desk.conn)
                .await?;
            if let Some(barcode) = done {
                results.push(RowResult {
                    barcode,
                    copy_id: Some(id.clone()),
                    problem: String::new(),
                });
                continue;
            }
        }
        let known = get(desk.conn, id).await;
        let code = known.as_ref().map_or_default(|copy| copy.barcode.clone());
        let action = match &known {
            Ok(copy) if copy.state == "missing" => Action::Find,
            _ => Action::Move,
        };
        let (origin, author, library, key) =
            (desk.origin, desk.author, desk.library, desk.key.clone());
        let moved = desk
            .conn
            .transaction(async |conn| {
                let mut desk = Desk {
                    conn,
                    origin,
                    author,
                    library,
                    key: key.clone(),
                };
                act(&mut desk, id, *version, action, &place.id, reason).await
            })
            .await;
        results.push(match moved {
            Ok(copy) => RowResult {
                barcode: copy.barcode,
                copy_id: Some(copy.id),
                problem: String::new(),
            },
            Err(error) if error.status().is_client_error() => RowResult {
                barcode: code,
                copy_id: Some(id.clone()),
                problem: error.explanation(),
            },
            Err(error) => return Err(error),
        });
    }
    Ok(results)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Movement {
    pub at: String,
    pub action: String,
    pub from: Option<String>,
    pub to: String,
    pub from_state: Option<String>,
    pub to_state: String,
    pub reason: String,
    pub actor: Option<String>,
}

pub async fn history(conn: &mut AsyncPgConnection, id: &str) -> Result<Vec<Movement>, AppError> {
    sql("SELECT at, action, location_path(from_location) AS \"from\", location_path(to_location) AS \"to\",
            from_state, to_state, reason, users.name AS actor
        FROM movements LEFT JOIN users ON users.id = actor WHERE copy_id = $1 ORDER BY movements.id DESC")
    .bind(id)
    .all(conn)
    .await
}

/// Earlier labels, each with the reason why it was replaced.
pub async fn old_barcodes(
    conn: &mut AsyncPgConnection,
    id: &str,
) -> Result<Vec<(String, String)>, AppError> {
    sql("SELECT jsonb_build_array(value, reason) FROM barcodes WHERE copy_id = $1 AND retired_at IS NOT NULL ORDER BY retired_at")
        .bind(id)
        .values(conn)
        .await
}

/// Refuses a change to descriptions that would make copies or shelves differ from the inventory.
pub async fn unchanged(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    ids: &[String],
) -> Result<(), AppError> {
    let rows: Vec<Copy> = sql(format!("{COLUMNS} WHERE copies.id = ANY ($1)"))
        .bind(ids)
        .all(conn)
        .await?;
    let stored = load(conn, ids).await?;
    let mut by_owner: BTreeMap<&str, Vec<&Stored>> = BTreeMap::new();
    for statement in &stored {
        by_owner
            .entry(statement.owner.as_deref().unwrap_or(""))
            .or_default()
            .push(statement);
    }
    for copy in rows {
        let own = by_owner.remove(copy.id.as_str()).unwrap_or_default();
        let has = |property: &NamedNode, object: &Term| {
            own.iter()
                .filter(|s| s.quad.predicate == *property)
                .all(|s| s.quad.object == *object)
                && own.iter().any(|s| s.quad.predicate == *property)
        };
        let barcodes: Vec<&NamedOrBlankNode> = own
            .iter()
            .filter(|s| {
                s.quad.predicate == rdf_type() && s.quad.object == Term::from(bf("Barcode"))
            })
            .map(|s| &s.quad.subject)
            .collect();
        let code = Term::from(Literal::new_simple_literal(&copy.barcode));
        let same_code = barcodes.iter().all(|node| {
            own.iter().any(|s| {
                s.quad.subject == **node
                    && s.quad.predicate == iri(RDF, "value")
                    && s.quad.object == code
            })
        });
        let marks: Vec<&Term> = own
            .iter()
            .filter(|s| s.quad.predicate == bf("shelfMark"))
            .map(|s| &s.quad.object)
            .collect();
        let same_mark = marks.iter().all(|mark| {
            own.iter().any(|s| {
                Term::from(s.quad.subject.clone()) == **mark
                    && s.quad.predicate == label()
                    && matches!(&s.quad.object, Term::Literal(text) if text.value() == copy.shelf_mark)
            })
        });
        let edition = Term::from(NamedNode::new_unchecked(entity_iri(
            origin,
            &copy.instance_id,
        )));
        if !has(&bf("sublocation"), &place(origin, &copy.location_id).into())
            || !has(&bf("itemOf"), &edition)
            || barcodes.len() != 1
            || !same_code
            || !same_mark
            || (marks.is_empty() && !copy.shelf_mark.is_empty())
        {
            return Err(AppError::Conflict(format!(
                "Change the barcode, shelf, shelf mark and edition of the copy {} on its own page, so that the inventory stays right.",
                copy.barcode
            )));
        }
    }
    let changed: Option<String> = sql(
        "SELECT location_path(locations.id) FROM locations JOIN entities USING (id)
        WHERE locations.id = ANY ($1) AND resource_name(resource_id) IS DISTINCT FROM location_path(locations.id)",
    )
    .bind(ids)
    .value(conn)
    .await?;
    changed.map_or(Ok(()), |path| {
        Err(AppError::Conflict(format!(
            "Rename “{path}” on the inventory page instead."
        )))
    })
}
