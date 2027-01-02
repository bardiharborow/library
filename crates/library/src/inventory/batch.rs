//! Lists of copies as CSV files, for spreadsheets. Everything is checked before anything changes.

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    barcode,
    copies::{self, Action, Copy, Desk, NewCopy},
    locations,
};
use crate::{
    AppError,
    graph::{Kind, get_active},
    sql::sql,
};

pub const COPIES: [&str; 6] = [
    "instance",
    "barcode",
    "location",
    "shelf_mark",
    "condition",
    "status",
];
pub const MOVES: [&str; 3] = ["barcode", "location", "status"];
const MAX_ROWS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Batch {
    Copies,
    Moves,
}

impl Batch {
    pub fn key(self) -> &'static str {
        match self {
            Self::Copies => "copies",
            Self::Moves => "moves",
        }
    }

    fn columns(self) -> &'static [&'static str] {
        match self {
            Self::Copies => &COPIES,
            Self::Moves => &MOVES,
        }
    }
}

/// Spreadsheets run text that starts like this as a formula.
fn looks_like_formula(text: &str) -> bool {
    text.starts_with(['=', '+', '-', '@', '\t', '\r'])
}

/// Writes rows so that a spreadsheet shows them as they are. [`unguard`] reads them back.
pub fn write<R: AsRef<[S]>, S: AsRef<str>>(
    header: &[&str],
    rows: impl IntoIterator<Item = R>,
) -> anyhow::Result<Vec<u8>> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer.write_record(header)?;
    for row in rows {
        writer.write_record(row.as_ref().iter().map(|cell| {
            let cell = cell.as_ref();
            // An apostrophe of its own needs another, or reading would drop it.
            if looks_like_formula(cell.trim_start_matches('\'')) {
                format!("'{cell}")
            } else {
                cell.to_owned()
            }
        }))?;
    }
    Ok(writer
        .into_inner()
        .map_err(csv::IntoInnerError::into_error)?)
}

fn unguard(cell: &str) -> &str {
    match cell.strip_prefix('\'') {
        Some(rest) if looks_like_formula(rest.trim_start_matches('\'')) => rest,
        _ => cell,
    }
}

/// An empty file with the right columns.
pub fn template(batch: Batch) -> anyhow::Result<Vec<u8>> {
    write(batch.columns(), Vec::<Vec<String>>::new())
}

pub async fn export(conn: &mut AsyncPgConnection) -> Result<Vec<u8>, AppError> {
    let rows: Vec<Copy> = sql(format!(
        "{} ORDER BY location, shelf_mark, copies.barcode",
        copies::COLUMNS
    ))
    .all(conn)
    .await?;
    let header = [
        "copy",
        "instance",
        "barcode",
        "location",
        "location_path",
        "shelf_mark",
        "condition",
        "status",
        "title",
        "note",
    ];
    let rows = rows.into_iter().map(|copy| {
        [
            copy.id,
            copy.instance_id,
            copy.barcode,
            copy.location_code,
            copy.location,
            copy.shelf_mark,
            copy.condition,
            copy.state,
            copy.title,
            copy.staff_note,
        ]
    });
    Ok(write(&header, rows)?)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    /// As spreadsheets count, with the header as the first
    pub line: u64,
    /// The values as they were in the file
    pub original: Vec<String>,
    pub problem: String,
    #[serde(default)]
    pub outcome: String,
    /// The version of a copy that would move
    pub version: Option<i32>,
    pub copy_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preview {
    pub lines: Vec<Line>,
}

impl Preview {
    pub fn valid(&self) -> usize {
        self.lines
            .iter()
            .filter(|line| line.problem.is_empty())
            .count()
    }
}

/// Checks a file and keeps it with what was found. Returns its ID and digest, which confirming needs.
pub async fn stage(
    conn: &mut AsyncPgConnection,
    batch: Batch,
    content: &[u8],
    actor: Option<Uuid>,
) -> Result<Uuid, AppError> {
    let text = std::str::from_utf8(content).map_err(|_error| {
        AppError::field("file", "The file isn’t UTF-8. Save it as “CSV UTF-8”.")
    })?;
    // The parser counts lines wrongly if they end as they do on Windows.
    let lines = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let preview = check(conn, batch, &lines).await?;
    let id: Option<Uuid> = sql(
        "INSERT INTO staged_imports (kind, format, original, digest, preview, actor) VALUES ($1, 'text/csv', $2, $3, $4, $5) RETURNING id",
    )
    .bind(batch.key())
    .bind(text)
    .bind(Sha256::digest(content).to_vec())
    .bind(serde_json::to_value(&preview).map_err(anyhow::Error::new)?)
    .bind(actor)
    .value(conn)
    .await?;
    Ok(id.context("no import")?)
}

#[expect(clippy::too_many_lines, reason = "one step after another")]
async fn check(
    conn: &mut AsyncPgConnection,
    batch: Batch,
    text: &str,
) -> Result<Preview, AppError> {
    // Spreadsheets in many countries separate by semicolons.
    let first = text.lines().next().unwrap_or("");
    let delimiter = if first.contains(';') && !first.contains(',') {
        b';'
    } else {
        b','
    };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(text.as_bytes());
    let invalid =
        |error: csv::Error| AppError::field("file", format!("The file isn’t valid CSV. {error}"));
    let header: Vec<String> = reader
        .headers()
        .map_err(invalid)?
        .iter()
        .map(|name| name.trim().to_lowercase())
        .collect();
    let position: HashMap<&str, usize> = header
        .iter()
        .enumerate()
        .map(|(index, name)| (name.as_str(), index))
        .collect();
    let required = if batch == Batch::Copies {
        &["instance", "barcode", "location"][..]
    } else {
        &["barcode", "location"]
    };
    if let Some(missing) = required.iter().find(|name| !position.contains_key(**name)) {
        let columns = batch.columns().join(", ");
        return Err(AppError::field(
            "file",
            format!("The column “{missing}” is missing. The columns are {columns}."),
        ));
    }
    let mut lines = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for row in reader.records() {
        let row = row.map_err(invalid)?;
        if lines.len() == MAX_ROWS {
            return Err(AppError::field(
                "file",
                format!("A file can have up to {MAX_ROWS} rows."),
            ));
        }
        let original: Vec<String> = batch
            .columns()
            .iter()
            .map(|name| {
                position
                    .get(name)
                    .and_then(|index| row.get(*index))
                    .map_or("", unguard)
                    .trim()
                    .to_owned()
            })
            .collect();
        if original.iter().all(String::is_empty) {
            continue;
        }
        let mut line = Line {
            line: row.position().map_or(0, csv::Position::line),
            problem: String::new(),
            outcome: String::new(),
            version: None,
            copy_id: None,
            original,
        };
        let cell = |name: &str| {
            let index = batch.columns().iter().position(|known| *known == name);
            index
                .and_then(|index| line.original.get(index))
                .cloned()
                .unwrap_or_default()
        };
        let code = barcode::normalize(&cell("barcode"));
        let problem = if !code.is_empty() && !seen.insert(code.clone()) {
            Some("This barcode is in the file more than once.".to_owned())
        } else if batch == Batch::Copies {
            copy_problem(
                conn,
                &cell("instance"),
                &code,
                &cell("location"),
                &cell("status"),
            )
            .await?
        } else {
            match copies::by_barcode(conn, &code).await? {
                None => Some("No copy has this barcode.".to_owned()),
                Some(copy) => {
                    let status = cell("status");
                    line.version = Some(copy.version);
                    line.copy_id = Some(copy.id.clone());
                    match action(&copy, &status) {
                        Err(problem) => Some(problem),
                        Ok(_) => location_problem(conn, &cell("location")).await?,
                    }
                }
            }
        };
        line.problem = problem.unwrap_or_default();
        lines.push(line);
    }
    if lines.is_empty() {
        return Err(AppError::field("file", "The file has no rows."));
    }
    Ok(Preview { lines })
}

/// What a row of a file with moves asks for.
fn action(copy: &Copy, status: &str) -> Result<Action, String> {
    let wanted = match (copy.state.as_str(), status) {
        ("missing", "" | "shelved" | "intake") => Action::Find,
        ("repair", "shelved" | "intake") => Action::Restore,
        (_, "" | "shelved" | "intake") => Action::Move,
        (_, "missing") => Action::Missing,
        (_, "repair") => Action::Repair,
        _ => return Err("The status can be shelved, intake, missing or repair.".to_owned()),
    };
    if wanted.applies_to(&copy.state) {
        Ok(wanted)
    } else {
        Err(format!(
            "This isn’t possible for a copy that is {}.",
            copy.state_label().to_lowercase()
        ))
    }
}

async fn location_problem(
    conn: &mut AsyncPgConnection,
    code: &str,
) -> Result<Option<String>, AppError> {
    Ok(match locations::by_code(conn, code).await? {
        None => Some("No location has this code.".to_owned()),
        Some(location) if !location.active => Some("This location is no longer in use.".to_owned()),
        Some(_) => None,
    })
}

async fn copy_problem(
    conn: &mut AsyncPgConnection,
    instance: &str,
    code: &str,
    location: &str,
    status: &str,
) -> Result<Option<String>, AppError> {
    let id = instance.rsplit('/').next().unwrap_or("");
    if get_active(conn, id, Kind::Instance).await.is_err() {
        return Ok(Some("The library doesn’t have this edition.".to_owned()));
    }
    if !matches!(status, "" | "intake" | "shelved") {
        return Ok(Some(
            "The status of a new copy can be intake or shelved.".to_owned(),
        ));
    }
    if !code.is_empty() {
        if let Some(problem) = barcode::problem(code) {
            return Ok(Some(problem.to_owned()));
        }
        let used: Option<String> = sql("SELECT value FROM barcodes WHERE value = $1 UNION SELECT scan_code FROM locations WHERE scan_code = $1")
            .bind(code)
            .value(conn)
            .await?;
        if used.is_some() {
            return Ok(Some("This barcode is or was in use.".to_owned()));
        }
    }
    if location.is_empty() {
        Ok(None)
    } else {
        location_problem(conn, location).await
    }
}

/// Carries out the valid rows, each on its own. Returns every row with what came of it.
pub async fn commit(
    desk: &mut Desk<'_>,
    batch: Batch,
    preview: Preview,
) -> Result<Preview, AppError> {
    let mut lines = preview.lines;
    for line in lines.iter_mut().filter(|line| line.problem.is_empty()) {
        let cells = line.original.clone();
        let cell = |index: usize| cells.get(index).cloned().unwrap_or_default();
        let (origin, author, library) = (desk.origin, desk.author, desk.library);
        let (copy_id, version) = (
            line.copy_id.clone().unwrap_or_default(),
            line.version.unwrap_or(0),
        );
        let result = desk
            .conn
            .transaction(async |conn| {
                let mut desk = Desk {
                    conn,
                    origin,
                    author,
                    library,
                    key: None,
                };
                match batch {
                    Batch::Copies => {
                        let new = NewCopy {
                            instance: cell(0),
                            barcode: cell(1),
                            location: cell(2),
                            shelf_mark: cell(3),
                            condition: cell(4),
                            state: cell(5),
                            note: String::new(),
                        };
                        copies::add(&mut desk, &new).await
                    }
                    Batch::Moves => {
                        let copy = copies::get(desk.conn, &copy_id).await?;
                        let wanted = action(&copy, &cell(2)).map_err(AppError::Conflict)?;
                        copies::act(&mut desk, &copy_id, version, wanted, &cell(1), "CSV file")
                            .await
                    }
                }
            })
            .await;
        match result {
            Ok(copy) => {
                line.outcome = format!("{}, {}", copy.state_label(), copy.location);
                line.copy_id = Some(copy.id);
            }
            Err(error) if error.status().is_client_error() => line.problem = error.explanation(),
            Err(error) => return Err(error),
        }
    }
    Ok(Preview { lines })
}

/// Every row of a file with what came of it.
pub fn results(batch: Batch, preview: &Preview) -> anyhow::Result<Vec<u8>> {
    let header: Vec<&str> = ["line"]
        .into_iter()
        .chain(batch.columns().iter().copied())
        .chain(["copy", "result", "problem"])
        .collect();
    write(
        &header,
        preview.lines.iter().map(|line| {
            let mut row = vec![line.line.to_string()];
            row.extend(line.original.iter().cloned());
            row.extend([
                line.copy_id.clone().unwrap_or_default(),
                line.outcome.clone(),
                line.problem.clone(),
            ]);
            row
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_are_defused_and_survive() {
        let cells = ["000042", "=1+1", "-5", "'=x", "'tis", "a,\"b\"", ""];
        let written = write(&["a"; 7], [cells]).unwrap();
        let text = String::from_utf8(written).unwrap();
        assert!(text.contains("000042,'=1+1,'-5,''=x,'tis,"), "{text}");
        let mut reader = csv::Reader::from_reader(text.as_bytes());
        let row = reader.records().next().unwrap().unwrap();
        assert_eq!(row.iter().map(unguard).collect::<Vec<_>>(), cells);
    }
}
