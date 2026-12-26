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

//! The MCP setting of each integration (`mcp_settings`): whether its API
//! keys may be used through `/mcp`, and whether the write tools are
//! offered there. Both off until the bedrijfsbeheerder turns them on
//! (decision 34, approved by the owner on 26 Dec 2026): `integrations:view` reads them,
//! `integrations:administer` changes them, as for the integration itself
//! (decision 32). A change is in the audit log as `integration_changed`.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use obvia::common::AppStateInterface;
use obvia::common::error::RepositoryError;
use obvia::common::error::v2::AppError;
use obvia::common::handler::HandlerResult;
use obvia::manager::auth::middleware::AuthenticatedUser;
use obvia_integrations::handler::{ok, pool_of, repo_error, tenant_of};
use obvia_integrations::repository::{Fail, LOCK, NOT_FOUND, R, audit};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use std::sync::Arc;
use utoipa::ToSchema;
use uuid::Uuid;

pub const WRITE_NEEDS_MCP: &str = "Az írási eszközökhöz először engedélyezze az MCP-t";

/// The setting of one integration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Setting {
    pub enabled: bool,
    pub write_tools: bool,
}

/// The setting of an integration; off when it has none.
pub async fn of(pool: &PgPool, integration: Uuid) -> Result<Setting, RepositoryError> {
    let row: Option<(bool, bool)> =
        sqlx::query_as("SELECT enabled, write_tools FROM mcp_settings WHERE integration_id = $1")
            .bind(integration)
            .fetch_optional(pool)
            .await?;
    Ok(
        row.map_or_else(Setting::default, |(enabled, write_tools)| Setting {
            enabled,
            write_tools,
        }),
    )
}

/// An integration with its MCP setting, as the screen shows it.
#[derive(Debug, Clone, Serialize, ToSchema, PartialEq, sqlx::FromRow)]
pub struct IntegrationSetting {
    pub integration_id: Uuid,
    pub integration_name: String,
    pub enabled: bool,
    pub write_tools: bool,
    pub updated_at: Option<DateTime<Utc>>,
}

/// The settings and what an MCP client needs to connect.
#[derive(Debug, Clone, Serialize, ToSchema, PartialEq)]
pub struct SettingsView {
    /// The URL of the endpoint (`https://<server.public_base_url>/mcp`).
    pub endpoint: String,
    /// The protocol revisions served, newest first.
    pub protocol_versions: Vec<String>,
    pub integrations: Vec<IntegrationSetting>,
}

/// `{ integration_id, enabled, write_tools }`
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SettingInput {
    pub integration_id: Uuid,
    pub enabled: bool,
    pub write_tools: bool,
}

pub async fn list(pool: &PgPool) -> Result<Vec<IntegrationSetting>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT i.id AS integration_id, i.name AS integration_name,
                COALESCE(s.enabled, false) AS enabled,
                COALESCE(s.write_tools, false) AS write_tools, s.updated_at
         FROM integrations i LEFT JOIN mcp_settings s ON s.integration_id = i.id
         ORDER BY lower(i.name), i.id",
    )
    .fetch_all(pool)
    .await?)
}

/// Saves the setting of an integration, in the caller's transaction.
pub async fn save(conn: &mut PgConnection, actor: Uuid, input: &SettingInput) -> R<()> {
    if input.write_tools && !input.enabled {
        return Err(Fail::Invalid(WRITE_NEEDS_MCP, None));
    }
    sqlx::query(LOCK).execute(&mut *conn).await?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM integrations WHERE id = $1)")
            .bind(input.integration_id)
            .fetch_one(&mut *conn)
            .await?;
    if !exists {
        return Err(Fail::NotFound(NOT_FOUND));
    }
    let before: Option<(bool, bool)> =
        sqlx::query_as("SELECT enabled, write_tools FROM mcp_settings WHERE integration_id = $1")
            .bind(input.integration_id)
            .fetch_optional(&mut *conn)
            .await?;
    let before = before.unwrap_or((false, false));
    if before == (input.enabled, input.write_tools) {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO mcp_settings (integration_id, enabled, write_tools, updated_by_id)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (integration_id) DO UPDATE
         SET enabled = EXCLUDED.enabled, write_tools = EXCLUDED.write_tools,
             updated_by_id = EXCLUDED.updated_by_id, updated_at = now()",
    )
    .bind(input.integration_id)
    .bind(input.enabled)
    .bind(input.write_tools)
    .bind(actor)
    .execute(&mut *conn)
    .await?;
    audit(
        conn,
        actor,
        "integration_changed",
        input.integration_id,
        json!({"mcp": {
            "enabled": [before.0, input.enabled],
            "write_tools": [before.1, input.write_tools],
        }}),
    )
    .await
}

/// The URL of the endpoint: `server.public_base_url` with `/mcp`, over
/// HTTPS unless the address names its scheme (a development server).
pub fn endpoint(public_base_url: &str) -> String {
    let base = public_base_url.trim().trim_end_matches('/');
    let base = if base.starts_with("https://") || base.starts_with("http://") {
        base.to_string()
    } else {
        format!("https://{base}")
    };
    format!("{base}{}", crate::transport::PATH)
}

fn view<A: AppStateInterface>(app: &A, integrations: Vec<IntegrationSetting>) -> SettingsView {
    SettingsView {
        endpoint: endpoint(app.config().server().public_base_url()),
        protocol_versions: crate::protocol::supported()
            .into_iter()
            .map(str::to_string)
            .collect(),
        integrations,
    }
}

#[utoipa::path(
    get, path = "/api/mcp/settings", tag = "Integrations",
    summary = "The MCP setting of every integration, and the endpoint for an MCP client",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Settings", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, SettingsView>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs integrations:view"),
        (status = 404, description = "The app MCP server is not active")
    )
)]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let list = list(&pool).await.map_err(repo_error)?;
    let view = view(&*app, list);
    ok(app, StatusCode::OK, view).await
}

#[utoipa::path(
    put, path = "/api/mcp/settings/update", tag = "Integrations",
    summary = "Turn MCP, and the write tools through MCP, on or off for an integration",
    request_body = SettingInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The settings after the change", body = obvia::common::dto::SuccessResponse<obvia::common::dto::EmptyType, SettingsView>),
        (status = 403, description = "Needs integrations:administer"),
        (status = 404, description = "Unknown integration"),
        (status = 422, description = "Write tools without MCP")
    )
)]
pub async fn update<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Json(input): Json<SettingInput>,
) -> HandlerResult {
    let pool = pool_of(&app, tenant_of(&claims)?)?;
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| repo_error(RepositoryError::from(e)))?;
    save(&mut tx, claims.sub(), &input)
        .await
        .map_err(AppError::from)?;
    tx.commit()
        .await
        .map_err(|e| repo_error(RepositoryError::from(e)))?;
    let list = list(&pool).await.map_err(repo_error)?;
    let view = view(&*app, list);
    ok(app, StatusCode::OK, view).await
}

#[cfg(test)]
mod tests {
    use super::endpoint;

    #[test]
    fn the_endpoint_is_https_unless_the_address_says_otherwise() {
        assert_eq!(endpoint("erp.example.com"), "https://erp.example.com/mcp");
        assert_eq!(endpoint("erp.example.com/"), "https://erp.example.com/mcp");
        assert_eq!(
            endpoint("https://erp.example.com"),
            "https://erp.example.com/mcp"
        );
        assert_eq!(
            endpoint("http://127.0.0.1:5183"),
            "http://127.0.0.1:5183/mcp"
        );
    }
}
