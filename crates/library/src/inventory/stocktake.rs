//! Checking whether what is on the shelves is what should be there. Nothing changes until someone
//! has seen the differences and chosen which to correct.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Context;
use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    barcode,
    copies::{self, Action, Copy, Desk},
    locations,
};
use crate::{AppError, sql::sql};

const INSIDE: &str = "WITH RECURSIVE inside AS (
    SELECT id FROM locations WHERE id = $1
    UNION SELECT locations.id FROM locations JOIN inside ON parent_id = inside.id
)";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Stocktake {
    pub id: Uuid,
    pub location_id: String,
    pub location: String,
    pub state: String,
    pub opened_by: Option<String>,
    pub opened_at: String,
    pub closed_at: Option<String>,
    pub expected: i64,
    pub scans: i64,
    pub report: Option<Report>,
}

const COLUMNS: &str =
    "SELECT stocktakes.id, location_id, location_path(location_id) AS location, state,
    users.name AS opened_by, opened_at, closed_at, report,
    (SELECT count(*) FROM stocktake_expected WHERE stocktake_id = stocktakes.id) AS expected,
    (SELECT count(*) FROM stocktake_scans WHERE stocktake_id = stocktakes.id) AS scans
    FROM stocktakes LEFT JOIN users ON users.id = opened_by";

pub async fn list(conn: &mut AsyncPgConnection) -> Result<Vec<Stocktake>, AppError> {
    sql(format!(
        "{COLUMNS} ORDER BY state <> 'open', opened_at DESC LIMIT 100"
    ))
    .all(conn)
    .await
}

pub async fn get(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Stocktake, AppError> {
    let found = sql(format!("{COLUMNS} WHERE stocktakes.id = $1"))
        .bind(id)
        .optional(conn)
        .await?;
    found.ok_or(AppError::NotFound)
}

/// Starts checking a location and everything in it. Must run in a transaction.
pub async fn open(desk: &mut Desk<'_>, location: &str) -> Result<Stocktake, AppError> {
    super::take_turns(desk.conn).await?;
    let location = locations::by_code(desk.conn, location).await?;
    let location =
        location.ok_or_else(|| AppError::field("location", "No location has this code."))?;
    let id: Uuid =
        sql("INSERT INTO stocktakes (location_id, opened_by) VALUES ($1, $2) RETURNING id")
            .bind(&location.id)
            .bind(desk.author.user)
            .value(desk.conn)
            .await?
            .context("no stocktake")?;
    sql(format!(
        "INSERT INTO stocktake_expected (stocktake_id, copy_id, version, location_id) {INSIDE}
        SELECT $2, copies.id, version, location_id FROM copies WHERE state = 'shelved' AND location_id IN (SELECT id FROM inside)"
    ))
    .bind(&location.id)
    .bind(id)
    .run(desk.conn)
    .await?;
    get(desk.conn, id).await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scanned {
    pub barcode: String,
    pub title: String,
    pub message: String,
    /// Whether this was a shelf, which the next books are on
    pub shelf: Option<String>,
    pub shelf_path: String,
}

/// Records a scan. Scanning a shelf's own label says where the next books are.
pub async fn scan(
    desk: &mut Desk<'_>,
    id: Uuid,
    code: &str,
    shelf: &str,
) -> Result<Scanned, AppError> {
    let stocktake = get(desk.conn, id).await?;
    if stocktake.state != "open" {
        return Err(AppError::Conflict("This stocktake is over.".to_owned()));
    }
    let code = barcode::normalize(code);
    if code.is_empty() {
        return Err(AppError::field("barcode", "Scan or enter a barcode."));
    }
    let inside: HashSet<String> = sql(format!("{INSIDE} SELECT id FROM inside"))
        .bind(&stocktake.location_id)
        .values(desk.conn)
        .await?
        .into_iter()
        .collect();
    let on_label = locations::by_code(desk.conn, &code).await?;
    if let Some(location) = on_label {
        if !inside.contains(&location.id) {
            return Err(AppError::field(
                "barcode",
                format!("{} isn’t part of this stocktake.", location.path),
            ));
        }
        return Ok(Scanned {
            barcode: code,
            title: String::new(),
            message: format!("The next books are on {}.", location.path),
            shelf_path: location.path,
            shelf: Some(location.id),
        });
    }
    let shelf = if inside.contains(shelf) {
        shelf.to_owned()
    } else {
        stocktake.location_id
    };
    let shelf = locations::get(desk.conn, &shelf).await?;
    let copy = copies::by_barcode(desk.conn, &code).await?;
    let before: Option<i64> =
        sql("SELECT count(*) FROM stocktake_scans WHERE stocktake_id = $1 AND barcode = $2")
            .bind(id)
            .bind(&code)
            .value(desk.conn)
            .await?;
    sql("INSERT INTO stocktake_scans (stocktake_id, barcode, copy_id, version, location_id, actor) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(id)
        .bind(&code)
        .bind(copy.as_ref().map(|copy| copy.id.clone()))
        .bind(copy.as_ref().map(|copy| copy.version))
        .bind(&shelf.id)
        .bind(desk.author.user)
        .run(desk.conn)
        .await?;
    let message = match &copy {
        _ if before.unwrap_or(0) > 0 => "Scanned again.".to_owned(),
        None => "No copy has this barcode.".to_owned(),
        Some(copy) if copy.state != "shelved" => format!(
            "Unexpected. It is listed as {}.",
            copy.state_label().to_lowercase()
        ),
        Some(copy) if !inside.contains(&copy.location_id) => {
            format!("Unexpected. It belongs in {}.", copy.location)
        }
        Some(_) => "As expected.".to_owned(),
    };
    Ok(Scanned {
        barcode: code,
        title: copy.map_or_default(|copy| copy.title),
        message,
        shelf: None,
        shelf_path: shelf.path,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Finding {
    /// It was expected, and is there.
    Match,
    /// Its barcode was scanned more than once.
    Duplicate,
    Unknown,
    /// It should be somewhere else, or nowhere.
    Unexpected,
    /// It should be there, but wasn't scanned.
    Absent,
    /// Someone changed it during the stocktake.
    Moved,
}

impl Finding {
    pub const ALL: [Self; 6] = [
        Self::Moved,
        Self::Absent,
        Self::Unexpected,
        Self::Unknown,
        Self::Duplicate,
        Self::Match,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Match => "As expected",
            Self::Duplicate => "Scanned more than once",
            Self::Unknown => "Unknown barcodes",
            Self::Unexpected => "On the wrong shelf",
            Self::Absent => "Not found",
            Self::Moved => "Changed during the stocktake",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub finding: Finding,
    pub barcode: String,
    pub copy_id: Option<String>,
    pub title: String,
    /// The version that a correction would be based on
    pub version: Option<i32>,
    /// Where the library thinks it is
    pub listed: String,
    /// Where it was scanned
    pub found: String,
    /// The ID of that shelf
    pub found_id: String,
    /// `missing` or `move`, if there is something to correct
    pub correction: String,
    /// What came of the correction, once the stocktake is closed
    #[serde(default)]
    pub outcome: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Report {
    pub rows: Vec<Row>,
}

impl Report {
    pub fn of(&self, finding: &Finding) -> Vec<&Row> {
        self.rows
            .iter()
            .filter(|row| row.finding == *finding)
            .collect()
    }
}

/// Compares the scans with what was expected, without changing anything.
#[expect(clippy::too_many_lines, reason = "one step after another")]
pub async fn compare(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Report, AppError> {
    #[derive(Deserialize)]
    struct Expected {
        copy_id: String,
        version: i32,
        location_id: String,
    }
    #[derive(Deserialize)]
    struct Scan {
        barcode: String,
        copy_id: Option<String>,
        version: Option<i32>,
        location_id: String,
        path: String,
    }
    // Whoever doesn't scan the shelves only says that a book is somewhere in here.
    let whole = get(conn, id).await?.location_id;
    let expected: Vec<Expected> =
        sql("SELECT copy_id, version, location_id FROM stocktake_expected WHERE stocktake_id = $1")
            .bind(id)
            .all(conn)
            .await?;
    let scans: Vec<Scan> = sql(
        "SELECT barcode, copy_id, version, location_id, location_path(location_id) AS path
        FROM stocktake_scans WHERE stocktake_id = $1 ORDER BY id",
    )
    .bind(id)
    .all(conn)
    .await?;
    let ids: Vec<String> = expected
        .iter()
        .map(|row| row.copy_id.clone())
        .chain(scans.iter().filter_map(|scan| scan.copy_id.clone()))
        .collect();
    let now: HashMap<String, Copy> = sql(format!("{} WHERE copies.id = ANY ($1)", copies::COLUMNS))
        .bind(ids)
        .all(conn)
        .await?
        .into_iter()
        .map(|copy: Copy| (copy.id.clone(), copy))
        .collect();
    let expected: BTreeMap<&str, &Expected> = expected
        .iter()
        .map(|row| (row.copy_id.as_str(), row))
        .collect();

    let mut rows = Vec::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for scan in &scans {
        *seen.entry(scan.barcode.as_str()).or_default() += 1;
    }
    let mut done = HashSet::new();
    for scan in scans
        .iter()
        .filter(|scan| done.insert(scan.barcode.as_str()))
    {
        let copy = scan.copy_id.as_ref().and_then(|id| now.get(id));
        let mut row = Row {
            finding: Finding::Unknown,
            barcode: scan.barcode.clone(),
            copy_id: scan.copy_id.clone(),
            title: copy.map_or_default(|copy| copy.title.clone()),
            version: copy.map(|copy| copy.version),
            listed: copy.map_or_default(|copy| copy.location.clone()),
            found: scan.path.clone(),
            found_id: scan.location_id.clone(),
            correction: String::new(),
            outcome: String::new(),
        };
        if let Some(copy) = copy {
            let frozen = expected.get(copy.id.as_str());
            let changed = scan.version != Some(copy.version)
                || frozen.is_some_and(|frozen| frozen.version != copy.version);
            let there = frozen.is_some_and(|frozen| {
                frozen.location_id == scan.location_id || scan.location_id == whole
            });
            row.finding = if changed {
                Finding::Moved
            } else if there {
                Finding::Match
            } else {
                // Copies in repair or withdrawn need a decision of their own.
                if matches!(copy.state.as_str(), "shelved" | "intake" | "missing") {
                    "move".clone_into(&mut row.correction);
                }
                Finding::Unexpected
            };
        }
        if seen
            .get(scan.barcode.as_str())
            .is_some_and(|times| *times > 1)
        {
            rows.push(Row {
                finding: Finding::Duplicate,
                correction: String::new(),
                ..row.clone()
            });
        }
        rows.push(row);
    }
    for (id, frozen) in &expected {
        let Some(copy) = now.get(*id) else { continue };
        if scans.iter().any(|scan| scan.copy_id.as_deref() == Some(id)) {
            continue;
        }
        let changed = frozen.version != copy.version;
        rows.push(Row {
            finding: if changed {
                Finding::Moved
            } else {
                Finding::Absent
            },
            barcode: copy.barcode.clone(),
            copy_id: Some(copy.id.clone()),
            title: copy.title.clone(),
            version: Some(copy.version),
            listed: copy.location.clone(),
            found: String::new(),
            found_id: String::new(),
            correction: if changed {
                String::new()
            } else {
                "missing".to_owned()
            },
            outcome: String::new(),
        });
    }
    rows.sort_by(|a, b| {
        (a.finding, &a.listed, &a.barcode).cmp(&(b.finding, &b.listed, &b.barcode))
    });
    Ok(Report { rows })
}

/// Ends a stocktake and makes the corrections that someone confirmed, each with the version they saw.
/// Must run in a transaction.
pub async fn close(
    desk: &mut Desk<'_>,
    id: Uuid,
    confirmed: &[(String, i32)],
) -> Result<Stocktake, AppError> {
    let open = sql("UPDATE stocktakes SET state = 'closed', closed_at = now() WHERE id = $1 AND state = 'open'")
        .bind(id)
        .run(desk.conn)
        .await?;
    if open == 0 {
        get(desk.conn, id).await?;
        return Err(AppError::Conflict(
            "This stocktake is already over.".to_owned(),
        ));
    }
    let mut report = compare(desk.conn, id).await?;
    for row in &mut report.rows {
        let Some(copy) = row.copy_id.clone() else {
            continue;
        };
        let Some((_, version)) = confirmed.iter().find(|(known, _)| *known == copy) else {
            continue;
        };
        let (action, place) = match row.correction.as_str() {
            "missing" => (Action::Missing, String::new()),
            "move" => (Action::Move, row.found_id.clone()),
            _ => {
                if row.finding == Finding::Moved {
                    "Not corrected, because it changed in the meantime"
                        .clone_into(&mut row.outcome);
                }
                continue;
            }
        };
        let (origin, author, library, key) =
            (desk.origin, desk.author, desk.library, desk.key.clone());
        let result = desk
            .conn
            .transaction(async |conn| {
                let mut desk = Desk {
                    conn,
                    origin,
                    author,
                    library,
                    key: key.clone(),
                };
                let state = copies::get(desk.conn, &copy).await?.state;
                let action = if action == Action::Move && state == "missing" {
                    Action::Find
                } else {
                    action
                };
                copies::act_in(
                    &mut desk,
                    &copy,
                    *version,
                    action,
                    &place,
                    "Stocktake",
                    Some(id),
                )
                .await
            })
            .await;
        row.outcome = match result {
            Ok(copy) if action == Action::Missing => {
                format!("Marked as missing from {}", copy.location)
            }
            Ok(copy) => format!("Moved to {}", copy.location),
            Err(error) if error.status().is_client_error() => {
                format!("Not corrected. {}", error.explanation())
            }
            Err(error) => return Err(error),
        };
    }
    sql("UPDATE stocktakes SET report = $2 WHERE id = $1")
        .bind(id)
        .bind(serde_json::to_value(&report).map_err(anyhow::Error::new)?)
        .run(desk.conn)
        .await?;
    get(desk.conn, id).await
}

/// Ends a stocktake without drawing any conclusions.
pub async fn abandon(conn: &mut AsyncPgConnection, id: Uuid) -> Result<(), AppError> {
    let changed = sql("UPDATE stocktakes SET state = 'abandoned', closed_at = now() WHERE id = $1 AND state = 'open'")
        .bind(id)
        .run(conn)
        .await?;
    if changed == 0 {
        Err(AppError::Conflict(
            "This stocktake is already over.".to_owned(),
        ))
    } else {
        Ok(())
    }
}
