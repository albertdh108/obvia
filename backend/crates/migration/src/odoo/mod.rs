/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Albert D'Haen
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published
 * by the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

//! Import from Odoo 16, 17 and 18 over its external API; an Odoo CSV
//! export is the fallback (upload it with source system `odoo`).

pub mod client;
pub mod fetch;
#[cfg(test)]
pub(crate) mod tests;

use crate::messages::{CONNECTION_NAME_TAKEN, ODOO_KEY_AGAIN};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

/// A connection as shown: never its API key.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, ToSchema)]
pub struct ConnectionView {
    pub id: Uuid,
    pub name: String,
    pub url: String,
    pub database: String,
    pub login: String,
    pub last_checked_at: Option<DateTime<Utc>>,
    /// The Odoo version found, or the error.
    pub last_check: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// A connection with its API key opened, for a check or a fetch.
#[derive(Debug, Clone)]
pub struct Connection {
    pub id: Uuid,
    pub url: String,
    pub database: String,
    pub login: String,
    pub api_key: String,
}

pub async fn list(pool: &PgPool) -> sqlx::Result<Vec<ConnectionView>> {
    sqlx::query_as::<_, ConnectionView>(
        "SELECT id, name, url, database, login, last_checked_at, last_check, created_at
         FROM import_odoo_connections WHERE deleted_at IS NULL ORDER BY lower(name)",
    )
    .fetch_all(pool)
    .await
}

/// The connection with its key; `None` when unknown, deleted or its key
/// cannot be opened (another server key).
pub async fn open(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<Connection>> {
    let row: Option<(String, String, String, String)> = sqlx::query_as(
        "SELECT url, database, login, api_key_secret FROM import_odoo_connections
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(url, database, login, sealed)| {
        obvia::common::secrets::installed()
            .open(id, &sealed)
            .ok()
            .map(|api_key| Connection {
                id,
                url,
                database,
                login,
                api_key,
            })
    }))
}

/// What the screen sends to save a connection.
#[derive(Debug, Clone)]
pub struct SaveConnection {
    pub id: Option<Uuid>,
    pub name: String,
    pub url: String,
    pub database: String,
    pub login: String,
    /// Empty on a change: the key stays, unless the address, database or
    /// login change (then it must be given again).
    pub api_key: String,
}

/// The name of an Odoo database as a source of external ids:
/// `host[:port]/database`, lower case.
pub fn source_name(url: &str, database: &str) -> String {
    let host = reqwest::Url::parse(url.trim())
        .ok()
        .and_then(|u| {
            u.host_str().map(|h| match u.port() {
                Some(port) => format!("{h}:{port}"),
                None => h.to_string(),
            })
        })
        .unwrap_or_else(|| url.trim().to_string());
    format!("{}/{}", host, database.trim()).to_lowercase()
}

/// Saves a connection; `Err` with a catalog text when the name is taken
/// or the connection is unknown.
pub async fn save(
    pool: &PgPool,
    input: &SaveConnection,
    actor: Uuid,
) -> sqlx::Result<Result<Uuid, &'static str>> {
    let id = input.id.unwrap_or_else(Uuid::now_v7);
    let sealed = (!input.api_key.trim().is_empty())
        .then(|| obvia::common::secrets::installed().seal(id, input.api_key.trim()));
    if input.id.is_some() && sealed.is_none() {
        // The stored key goes only where it went before: a new address,
        // database or login needs the key again (else a changed address
        // would send the key to another host).
        let before: Option<(String, String, String)> = sqlx::query_as(
            "SELECT url, database, login FROM import_odoo_connections
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(pool)
        .await?;
        let Some((url, database, login)) = before else {
            return Ok(Err(crate::messages::CONNECTION_NOT_FOUND));
        };
        if url != input.url.trim().trim_end_matches('/')
            || database != input.database.trim()
            || login != input.login.trim()
        {
            return Ok(Err(ODOO_KEY_AGAIN));
        }
    }
    let result = match input.id {
        None => sqlx::query(
            "INSERT INTO import_odoo_connections (id, name, url, database, login, api_key_secret, created_by_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(input.name.trim())
        .bind(input.url.trim().trim_end_matches('/'))
        .bind(input.database.trim())
        .bind(input.login.trim())
        .bind(sealed.unwrap_or_default())
        .bind(actor)
        .execute(pool)
        .await,
        Some(_) => sqlx::query(
            "UPDATE import_odoo_connections SET name = $2, url = $3, database = $4, login = $5,
                 api_key_secret = coalesce($6, api_key_secret), last_check = NULL,
                 last_checked_at = NULL, updated_at = now()
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(id)
        .bind(input.name.trim())
        .bind(input.url.trim().trim_end_matches('/'))
        .bind(input.database.trim())
        .bind(input.login.trim())
        .bind(sealed)
        .execute(pool)
        .await,
    };
    match result {
        Ok(done) if done.rows_affected() == 1 => Ok(Ok(id)),
        Ok(_) => Ok(Err(crate::messages::CONNECTION_NOT_FOUND)),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(Err(CONNECTION_NAME_TAKEN)),
        Err(e) => Err(e),
    }
}

pub async fn checked(pool: &PgPool, id: Uuid, outcome: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE import_odoo_connections SET last_checked_at = now(), last_check = $2 WHERE id = $1",
    )
    .bind(id)
    .bind(outcome.chars().take(500).collect::<String>())
    .execute(pool)
    .await
    .map(|_| ())
}

/// Deletes a connection (its key is wiped; jobs keep pointing to it).
pub async fn delete(pool: &PgPool, id: Uuid) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "UPDATE import_odoo_connections SET deleted_at = now(), api_key_secret = '', updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected()
        == 1)
}
