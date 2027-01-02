//! The tree of places where copies are, such as Main / Maps / Bay 3 / Shelf 7.

use std::collections::HashMap;

use diesel_async::AsyncPgConnection;
use oxrdf::NamedNode;
use serde::{Deserialize, Serialize};
use url::Url;

use super::{barcode, take_turns};
use crate::{
    AppError,
    catalogue::record::clean,
    graph::{self, Author, ChangeSet, Kind, State, entity_iri, load},
    rdf::{bf, label, rdf_type, text, triple},
    sql::{sql, violates},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Location {
    pub id: String,
    pub parent_id: Option<String>,
    pub code: String,
    pub name: String,
    pub sort_key: String,
    pub active: bool,
    pub scan_code: String,
    pub intake: bool,
    pub version: i32,
    pub path: String,
    /// Copies that are right here, and not further down
    pub copies: i64,
    #[serde(default)]
    pub depth: usize,
}

/// What can be changed about a location. Missing values stay as they are.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Values {
    pub name: Option<String>,
    pub code: Option<String>,
    pub sort_key: Option<String>,
    /// An empty ID moves it to the top.
    pub parent_id: Option<String>,
    pub scan_code: Option<String>,
    pub active: Option<bool>,
    pub intake: Option<bool>,
}

const COLUMNS: &str = "SELECT locations.*, location_path(id) AS path,
    (SELECT count(*) FROM copies WHERE location_id = locations.id AND state <> 'withdrawn') AS copies
    FROM locations";

/// Every location, each after the one that it is in.
pub async fn tree(conn: &mut AsyncPgConnection) -> Result<Vec<Location>, AppError> {
    let all: Vec<Location> = sql(format!("{COLUMNS} ORDER BY sort_key, name, id"))
        .all(conn)
        .await?;
    let mut inside: HashMap<Option<String>, Vec<Location>> = HashMap::new();
    for location in all {
        inside
            .entry(location.parent_id.clone())
            .or_default()
            .push(location);
    }
    let mut ordered = Vec::new();
    let mut next: Vec<(usize, Location)> = Vec::new();
    let roots = inside.remove(&None).unwrap_or_default();
    next.extend(roots.into_iter().rev().map(|location| (0, location)));
    while let Some((depth, mut location)) = next.pop() {
        let children = inside
            .remove(&Some(location.id.clone()))
            .unwrap_or_default();
        next.extend(children.into_iter().rev().map(|child| (depth + 1, child)));
        location.depth = depth;
        ordered.push(location);
    }
    Ok(ordered)
}

pub async fn get(conn: &mut AsyncPgConnection, id: &str) -> Result<Location, AppError> {
    let location = sql(format!("{COLUMNS} WHERE id = $1"))
        .bind(id)
        .optional(conn)
        .await?;
    location.ok_or(AppError::NotFound)
}

/// Finds a location by what its label says, or by its ID or address.
pub async fn by_code(
    conn: &mut AsyncPgConnection,
    code: &str,
) -> Result<Option<Location>, AppError> {
    let code = barcode::normalize(code);
    let id = code.rsplit('/').next().unwrap_or("").to_owned();
    sql(format!(
        "{COLUMNS} WHERE scan_code = $1 OR id = $2 ORDER BY scan_code = $1 DESC LIMIT 1"
    ))
    .bind(code)
    .bind(id)
    .optional(conn)
    .await
}

/// The place for copies that have no shelf yet. There is always one.
pub async fn intake(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
) -> Result<Location, AppError> {
    let known = sql(format!(
        "{COLUMNS} WHERE intake AND active ORDER BY id LIMIT 1"
    ))
    .optional(conn)
    .await?;
    if let Some(location) = known {
        return Ok(location);
    }
    let values = Values {
        name: Some("Intake".to_owned()),
        code: Some("INTAKE".to_owned()),
        intake: Some(true),
        ..Values::default()
    };
    create(conn, origin, author, values).await
}

/// Must run in a transaction.
pub async fn create(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    values: Values,
) -> Result<Location, AppError> {
    take_turns(conn).await?;
    let name = name(values.name.as_deref().unwrap_or(""))?;
    let code = code(values.code.as_deref().unwrap_or(""))?;
    let parent = values.parent_id.filter(|id| !id.is_empty());
    let parent = match &parent {
        Some(id) => Some(active(conn, id).await?),
        None => None,
    };
    let scan_code = match values
        .scan_code
        .as_deref()
        .map(barcode::normalize)
        .filter(|code| !code.is_empty())
    {
        Some(scan_code) => scan_code,
        None => match &parent {
            Some(parent) => format!("{}-{code}", parent.scan_code),
            None => format!("LOC-{code}"),
        },
    };
    check_scan_code(conn, &scan_code).await?;
    let path = match &parent {
        Some(parent) => format!("{} / {name}", parent.path),
        None => name.clone(),
    };
    let mut change = ChangeSet::new("add a location");
    let id = change.entity(Kind::Location, State::Published, None);
    let node = NamedNode::new_unchecked(entity_iri(origin, &id));
    change.state(
        &id,
        [
            triple(node.clone(), rdf_type(), bf("Sublocation")),
            triple(node, label(), text(&path, "")),
        ],
    );
    graph::commit(conn, origin, author, &change).await?;
    let sort_key = values
        .sort_key
        .filter(|key| !key.trim().is_empty())
        .unwrap_or_else(|| natural(&name));
    sql("INSERT INTO locations (id, parent_id, code, name, sort_key, scan_code, intake) VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(&id)
        .bind(parent.map(|parent| parent.id))
        .bind(code)
        .bind(name)
        .bind(sort_key)
        .bind(scan_code)
        .bind(values.intake.unwrap_or(false))
        .run(conn)
        .await
        .map_err(explain)?;
    get(conn, &id).await
}

/// Changes, moves or retires a location. Must run in a transaction.
pub async fn update(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    id: &str,
    version: i32,
    values: Values,
) -> Result<Location, AppError> {
    take_turns(conn).await?;
    let old = get(conn, id).await?;
    if old.version != version {
        return Err(AppError::Stale(format!(
            "Someone else has changed “{}” in the meantime.",
            old.path
        )));
    }
    let name = values
        .name
        .map_or(Ok(old.name.clone()), |value| name(&value))?;
    let code = values
        .code
        .map_or(Ok(old.code.clone()), |value| code(&value))?;
    let parent = match values.parent_id {
        None => old.parent_id.clone(),
        Some(parent) if parent.is_empty() => None,
        Some(parent) => Some(active(conn, &parent).await?.id),
    };
    let scan_code = values
        .scan_code
        .as_deref()
        .map(barcode::normalize)
        .filter(|code| !code.is_empty());
    let scan_code = scan_code.unwrap_or_else(|| old.scan_code.clone());
    if scan_code != old.scan_code {
        check_scan_code(conn, &scan_code).await?;
    }
    let active = values.active.unwrap_or(old.active);
    if old.active && !active {
        let occupied: Option<bool> = sql(
            "SELECT EXISTS (SELECT FROM copies WHERE location_id = $1 AND state <> 'withdrawn')
                OR EXISTS (SELECT FROM locations WHERE parent_id = $1 AND active)",
        )
        .bind(id)
        .value(conn)
        .await?;
        if occupied == Some(true) {
            return Err(AppError::Conflict(format!(
                "“{}” still has copies or locations in it. Move them first.",
                old.path
            )));
        }
    }
    sql("UPDATE locations SET name = $2, code = $3, parent_id = $4, sort_key = $5, scan_code = $6, active = $7,
            intake = $8, version = version + 1 WHERE id = $1")
    .bind(id)
    .bind(&name)
    .bind(code)
    .bind(parent)
    .bind(values.sort_key.unwrap_or_else(|| if name == old.name { old.sort_key.clone() } else { natural(&name) }))
    .bind(scan_code)
    .bind(active)
    .bind(values.intake.unwrap_or(old.intake))
    .run(conn)
    .await
    .map_err(explain)?;
    relabel(conn, origin, author, id).await?;
    get(conn, id).await
}

/// Copies refer to shelves by address, so only the shelves' own descriptions change.
async fn relabel(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    author: Author,
    id: &str,
) -> Result<(), AppError> {
    let paths: Vec<(String, String)> = sql("WITH RECURSIVE inside AS (
            SELECT id FROM locations WHERE id = $1
            UNION SELECT locations.id FROM locations JOIN inside ON parent_id = inside.id
        ) SELECT jsonb_build_array(id, location_path(id)) FROM inside")
    .bind(id)
    .values(conn)
    .await?;
    let ids: Vec<String> = paths.iter().map(|(id, _)| id.clone()).collect();
    let stored = load(conn, &ids).await?;
    let mut change = ChangeSet::new("rename a location");
    for (id, path) in paths {
        let node = NamedNode::new_unchecked(entity_iri(origin, &id));
        let wanted = triple(node, label(), text(&path, ""));
        let current: Vec<_> = stored
            .iter()
            .filter(|known| known.owner.as_deref() == Some(&id) && known.quad.predicate == label())
            .collect();
        if current.iter().any(|known| known.triple() == wanted) {
            continue;
        }
        change.remove.extend(current.iter().map(|known| known.id));
        change.state(&id, [wanted]);
    }
    if !change.is_empty() {
        graph::commit(conn, origin, author, &change).await?;
    }
    Ok(())
}

async fn active(conn: &mut AsyncPgConnection, id: &str) -> Result<Location, AppError> {
    let missing = || AppError::field("parentId", "Choose a location that is still in use.");
    let location: Option<Location> = sql(format!("{COLUMNS} WHERE id = $1 AND active"))
        .bind(id)
        .optional(conn)
        .await?;
    location.ok_or_else(missing)
}

fn name(value: &str) -> Result<String, AppError> {
    let name = clean(value, false);
    if name.is_empty() || name.chars().count() > 200 {
        return Err(AppError::field(
            "name",
            "Enter a name of up to 200 characters.",
        ));
    }
    Ok(name)
}

fn code(value: &str) -> Result<String, AppError> {
    let code = clean(value, false);
    if code.is_empty() || code.chars().count() > 32 {
        return Err(AppError::field(
            "code",
            "Enter a short code of up to 32 characters, such as B3.",
        ));
    }
    Ok(code)
}

async fn check_scan_code(conn: &mut AsyncPgConnection, code: &str) -> Result<(), AppError> {
    if let Some(problem) = barcode::problem(code) {
        return Err(AppError::field("scanCode", problem));
    }
    let used: Option<String> = sql("SELECT value FROM barcodes WHERE value = $1")
        .bind(code)
        .value(conn)
        .await?;
    if used.is_some() {
        return Err(AppError::field(
            "scanCode",
            "This code is on a copy’s label.",
        ));
    }
    Ok(())
}

fn explain(error: AppError) -> AppError {
    if violates(&error, "locations_scan_code_key") {
        AppError::field("scanCode", "Another location already has this label.")
    } else if violates(&error, "locations_parent_id_code_key") {
        AppError::field(
            "code",
            "Another location in the same place already has this code.",
        )
    } else if let AppError::Internal(cause) = &error
        && let Some(diesel::result::Error::DatabaseError(_, info)) = cause.downcast_ref()
        && info.message().ends_with("would be inside itself")
    {
        AppError::field("parentId", "A location can’t be inside itself.")
    } else {
        error
    }
}

/// Sorts `Shelf 7` before `Shelf 10`.
fn natural(name: &str) -> String {
    let mut key = String::new();
    let mut digits = String::new();
    for c in name.to_lowercase().chars().chain(['\0']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            let zeros = 8_usize.saturating_sub(digits.len());
            key.extend(std::iter::repeat_n('0', zeros).chain(digits.chars()));
            digits.clear();
        }
        if c != '\0' {
            key.push(c);
        }
    }
    key
}

#[cfg(test)]
mod tests {
    #[test]
    fn numbers_sort_by_value() {
        let mut names = ["Shelf 10", "Shelf 7", "Bay 3"];
        names.sort_by_key(|name| super::natural(name));
        assert_eq!(names, ["Bay 3", "Shelf 7", "Shelf 10"]);
    }
}
