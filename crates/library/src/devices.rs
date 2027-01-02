//! Reading apps that can't sign in by themselves. Each gets a username and a secret of its own,
//! which only work for reading feeds and files.

use diesel_async::{AsyncConnection, AsyncPgConnection};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{
    AppError, Config,
    auth::{User, security_event},
    secrets::{self, hash},
    sql::sql,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Device {
    pub id: Uuid,
    pub name: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    /// When it stops working if it isn't used
    pub expires_at: String,
    pub revoked: bool,
}

/// Only shown once
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Credentials {
    pub id: Uuid,
    pub username: String,
    pub password: String,
}

pub async fn list(
    conn: &mut AsyncPgConnection,
    user: Uuid,
    config: &Config,
) -> Result<Vec<Device>, AppError> {
    sql(
        "SELECT id, name, created_at, last_used_at, revoked_at IS NOT NULL AS revoked,
            coalesce(last_used_at, created_at) + make_interval(days => $2) AS expires_at
        FROM devices WHERE user_id = $1 ORDER BY revoked_at IS NOT NULL, created_at DESC",
    )
    .bind(user)
    .bind(i32::from(config.device_unused_days))
    .all(conn)
    .await
}

/// The grant that a fresh sign-in gave for pairing, if the browser has proof of one.
pub fn pairing(cookie: &str, user: Uuid, config: &Config) -> Option<Uuid> {
    let (grant, proof) = cookie.split_once('.')?;
    let grant: Uuid = grant.parse().ok()?;
    secrets::verify(
        &config.secret_key,
        "pairing",
        &format!("{user} {grant}"),
        proof,
    )
    .then_some(grant)
}

pub async fn create(
    conn: &mut AsyncPgConnection,
    user: &User,
    grant: Uuid,
    name: &str,
) -> Result<Credentials, AppError> {
    let name = crate::catalogue::record::clean(name, false);
    if name.is_empty() || name.chars().count() > 100 {
        return Err(AppError::field(
            "name",
            "Give the device a name of up to 100 characters.",
        ));
    }
    let username = format!("reader-{}", crate::graph::random_id(10));
    let password = secrets::new_token();
    conn.transaction(async |conn| {
        // One sign-in is for one device, and only for a while.
        let id: Option<Uuid> = sql(
            "INSERT INTO devices (user_id, grant_id, name, username, secret_hash)
            SELECT $1, id, $3, $4, $5 FROM grants
            WHERE id = $2 AND user_id = $1 AND created_at > now() - interval '15 minutes'
                AND id NOT IN (SELECT grant_id FROM devices WHERE grant_id IS NOT NULL)
                AND id NOT IN (SELECT grant_id FROM sessions)
            RETURNING id",
        )
        .bind(user.id)
        .bind(grant)
        .bind(name)
        .bind(&username)
        .bind(hash(&password))
        .value(conn)
        .await?;
        let id = id.ok_or_else(|| {
            AppError::Conflict(
                "This sign-in was already used or is too old. Start again with “Pair reader”."
                    .to_owned(),
            )
        })?;
        security_event(conn, Some(user.id), "device_paired", json!({"device": id})).await?;
        Ok(Credentials {
            id,
            username: username.clone(),
            password: password.clone(),
        })
    })
    .await
}

/// Members can only revoke their own. Returns the grant's token, which has to end at the provider.
pub async fn revoke(
    conn: &mut AsyncPgConnection,
    user: &User,
    device: Uuid,
    config: &Config,
) -> Result<Option<String>, AppError> {
    conn.transaction(async |conn| {
        let grant: Option<Option<Uuid>> =
            sql("UPDATE devices SET revoked_at = coalesce(revoked_at, now())
            WHERE id = $1 AND (user_id = $2 OR $3) RETURNING grant_id")
            .bind(device)
            .bind(user.id)
            .bind(user.librarian)
            .value(conn)
            .await?;
        let grant = grant.ok_or(AppError::NotFound)?;
        security_event(
            conn,
            Some(user.id),
            "device_revoked",
            json!({"device": device}),
        )
        .await?;
        let Some(grant) = grant else { return Ok(None) };
        let token: Option<Option<String>> =
            sql("SELECT encode(refresh_token, 'hex') FROM grants WHERE id = $1")
                .bind(grant)
                .value(conn)
                .await?;
        sql("UPDATE devices SET grant_id = NULL WHERE id = $1")
            .bind(device)
            .run(conn)
            .await?;
        sql("DELETE FROM grants WHERE id = $1 AND id NOT IN (SELECT grant_id FROM sessions)")
            .bind(grant)
            .run(conn)
            .await?;
        let token = token
            .flatten()
            .and_then(|sealed| secrets::open(&config.secret_key, &crate::auth::hex(&sealed)).ok());
        Ok(token.and_then(|token| String::from_utf8(token).ok()))
    })
    .await
}
