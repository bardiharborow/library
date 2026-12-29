//! Turns the UUIDs in URLs into the IDs that the database uses.

use diesel::{prelude::*, sql_query, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use uuid::Uuid;

use crate::AppError;

#[derive(Debug, Clone, Copy)]
pub enum Table {
    Works,
    Instances,
    Items,
    Loans,
    Holds,
    DigitalFiles,
}

impl Table {
    fn name(self) -> &'static str {
        match self {
            Self::Works => "works",
            Self::Instances => "instances",
            Self::Items => "items",
            Self::Loans => "loans",
            Self::Holds => "holds",
            Self::DigitalFiles => "digital_files",
        }
    }

    pub async fn id(self, conn: &mut AsyncPgConnection, uuid: Uuid) -> Result<i64, AppError> {
        #[derive(QueryableByName)]
        struct Row {
            #[diesel(sql_type = sql_types::BigInt)]
            id: i64,
        }
        let row: Option<Row> = sql_query(format!("SELECT id FROM {} WHERE uuid = $1", self.name()))
            .bind::<sql_types::Uuid, _>(uuid)
            .get_result(conn)
            .await
            .optional()?;
        Ok(row.ok_or(AppError::NotFound)?.id)
    }
}
