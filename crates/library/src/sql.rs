//! Queries against the app's own tables. Postgres turns each row into JSON and serde turns that into a
//! struct, so a query and its result are written in one place. The tables of `bibframe_diesel` are
//! read through its models instead.

use anyhow::Context;
use diesel::{
    pg::Pg,
    prelude::*,
    sql_query,
    sql_types::{self, Array, Nullable},
};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use serde::de::DeserializeOwned;
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppError;

/// A value for a placeholder such as `$1`.
#[derive(Debug, Clone)]
pub enum Bind {
    Text(Option<String>),
    Texts(Vec<String>),
    MaybeTexts(Vec<Option<String>>),
    BigInt(Option<i64>),
    BigInts(Vec<i64>),
    Int(Option<i32>),
    SmallInts(Vec<i16>),
    Double(f64),
    Bool(bool),
    Uuid(Option<Uuid>),
    Uuids(Vec<Uuid>),
    Json(Value),
    Bytes(Option<Vec<u8>>),
    Time(Option<OffsetDateTime>),
}

macro_rules! bind_from {
    ($($from:ty => |$value:ident| $bind:expr;)*) => {$(
        impl From<$from> for Bind {
            fn from($value: $from) -> Self { $bind }
        }
    )*};
}
bind_from! {
    &str => |v| Self::Text(Some(v.to_owned()));
    String => |v| Self::Text(Some(v));
    &String => |v| Self::Text(Some(v.clone()));
    Option<String> => |v| Self::Text(v);
    Option<&str> => |v| Self::Text(v.map(str::to_owned));
    Vec<String> => |v| Self::Texts(v);
    &[String] => |v| Self::Texts(v.to_vec());
    &Vec<String> => |v| Self::Texts(v.clone());
    &[&str] => |v| Self::Texts(v.iter().map(ToString::to_string).collect());
    Vec<Option<String>> => |v| Self::MaybeTexts(v);
    i64 => |v| Self::BigInt(Some(v));
    Option<i64> => |v| Self::BigInt(v);
    Vec<i64> => |v| Self::BigInts(v);
    i32 => |v| Self::Int(Some(v));
    Option<i32> => |v| Self::Int(v);
    Vec<i16> => |v| Self::SmallInts(v);
    f64 => |v| Self::Double(v);
    bool => |v| Self::Bool(v);
    Uuid => |v| Self::Uuid(Some(v));
    Option<Uuid> => |v| Self::Uuid(v);
    Vec<Uuid> => |v| Self::Uuids(v);
    Value => |v| Self::Json(v);
    Vec<u8> => |v| Self::Bytes(Some(v));
    Option<Vec<u8>> => |v| Self::Bytes(v);
    OffsetDateTime => |v| Self::Time(Some(v));
    Option<OffsetDateTime> => |v| Self::Time(v);
}

#[derive(Debug, Clone)]
pub struct Sql {
    text: String,
    binds: Vec<Bind>,
}

/// Starts a query. Values always go through [`Sql::bind`], never into the text.
pub fn sql(text: impl Into<String>) -> Sql {
    Sql {
        text: text.into(),
        binds: Vec::new(),
    }
}

#[derive(QueryableByName)]
struct Row {
    #[diesel(sql_type = sql_types::Jsonb)]
    row: Value,
}

impl Sql {
    #[must_use]
    pub fn bind(mut self, value: impl Into<Bind>) -> Self {
        self.binds.push(value.into());
        self
    }

    /// Adds a value and returns its placeholder, for queries whose conditions vary.
    pub fn placeholder(&mut self, value: impl Into<Bind>) -> String {
        self.binds.push(value.into());
        format!("${}", self.binds.len())
    }

    pub fn push(&mut self, text: &str) {
        self.text.push_str(text);
    }

    fn query(
        text: String,
        binds: Vec<Bind>,
    ) -> diesel::query_builder::BoxedSqlQuery<'static, Pg, diesel::query_builder::SqlQuery> {
        let mut query = sql_query(text).into_boxed::<Pg>();
        for bind in binds {
            query = match bind {
                Bind::Text(v) => query.bind::<Nullable<sql_types::Text>, _>(v),
                Bind::Texts(v) => query.bind::<Array<sql_types::Text>, _>(v),
                Bind::MaybeTexts(v) => query.bind::<Array<Nullable<sql_types::Text>>, _>(v),
                Bind::BigInt(v) => query.bind::<Nullable<sql_types::BigInt>, _>(v),
                Bind::BigInts(v) => query.bind::<Array<sql_types::BigInt>, _>(v),
                Bind::Int(v) => query.bind::<Nullable<sql_types::Integer>, _>(v),
                Bind::SmallInts(v) => query.bind::<Array<sql_types::SmallInt>, _>(v),
                Bind::Double(v) => query.bind::<sql_types::Double, _>(v),
                Bind::Bool(v) => query.bind::<sql_types::Bool, _>(v),
                Bind::Uuid(v) => query.bind::<Nullable<sql_types::Uuid>, _>(v),
                Bind::Uuids(v) => query.bind::<Array<sql_types::Uuid>, _>(v),
                Bind::Json(v) => query.bind::<sql_types::Jsonb, _>(v),
                Bind::Bytes(v) => query.bind::<Nullable<sql_types::Bytea>, _>(v),
                Bind::Time(v) => query.bind::<Nullable<sql_types::Timestamptz>, _>(v),
            };
        }
        query
    }

    /// Every row. Columns fill the fields with the same names.
    pub async fn all<T: DeserializeOwned>(
        self,
        conn: &mut AsyncPgConnection,
    ) -> Result<Vec<T>, AppError> {
        let text = format!(
            // A column with the same name would be taken for the row.
            "WITH one_row_ AS ({}) SELECT to_jsonb(one_row_) AS row FROM one_row_",
            self.text
        );
        let rows: Vec<Row> = Self::query(text, self.binds).load(conn).await?;
        rows.into_iter()
            .map(|Row { row }| {
                serde_json::from_value(row)
                    .context("a row doesn't fit its type")
                    .map_err(AppError::from)
            })
            .collect()
    }

    pub async fn optional<T: DeserializeOwned>(
        self,
        conn: &mut AsyncPgConnection,
    ) -> Result<Option<T>, AppError> {
        Ok(self.all(conn).await?.into_iter().next())
    }

    pub async fn one<T: DeserializeOwned>(
        self,
        conn: &mut AsyncPgConnection,
    ) -> Result<T, AppError> {
        let row = self.optional(conn).await?;
        Ok(row.context("a query that must return a row returned none")?)
    }

    /// The only column of every row.
    pub async fn values<T: DeserializeOwned>(
        self,
        conn: &mut AsyncPgConnection,
    ) -> Result<Vec<T>, AppError> {
        let rows: Vec<serde_json::Map<String, Value>> = self.all(conn).await?;
        rows.into_iter()
            .map(|row| {
                let value = row
                    .into_iter()
                    .next()
                    .map_or(Value::Null, |(_, value)| value);
                Ok(serde_json::from_value(value).context("a value doesn't fit its type")?)
            })
            .collect()
    }

    /// The only column of the first row.
    pub async fn value<T: DeserializeOwned>(
        self,
        conn: &mut AsyncPgConnection,
    ) -> Result<Option<T>, AppError> {
        Ok(self.values(conn).await?.into_iter().next())
    }

    /// Like [`Sql::value`], for a query that ends with `FOR UPDATE`, which only locks rows outside a
    /// common table expression that is merged into another query.
    pub async fn value_locked<T: DeserializeOwned>(
        self,
        conn: &mut AsyncPgConnection,
    ) -> Result<Option<T>, AppError> {
        let text = format!(
            "WITH one_row_ AS MATERIALIZED ({}) SELECT to_jsonb(one_row_) AS row FROM one_row_",
            self.text
        );
        let row: Option<Row> = Self::query(text, self.binds)
            .get_result(conn)
            .await
            .optional()?;
        let value = match row.map(|Row { row }| row) {
            Some(Value::Object(row)) => row.into_iter().next().map(|(_, value)| value),
            _ => None,
        };
        Ok(value
            .map(serde_json::from_value)
            .transpose()
            .context("a value doesn't fit its type")?)
    }

    /// Returns how many rows changed.
    pub async fn run(self, conn: &mut AsyncPgConnection) -> Result<usize, AppError> {
        Ok(Self::query(self.text, self.binds).execute(conn).await?)
    }
}

/// Whether an error comes from the constraint or index with this name.
pub fn violates(error: &AppError, constraint: &str) -> bool {
    let AppError::Internal(cause) = error else {
        return false;
    };
    matches!(
        cause.downcast_ref(),
        Some(diesel::result::Error::DatabaseError(_, info)) if info.constraint_name() == Some(constraint)
    )
}
