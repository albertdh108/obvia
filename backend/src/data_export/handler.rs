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

//! The routes of the full data export (`docs/data-export.md`).

use super::{ExportView, NOT_FOUND, NOT_READY, RUNNING};
use crate::common::AppStateInterface;
use crate::common::dto::{EmptyType, SuccessResponseBuilder};
use crate::common::error::v2::{AppError, AppErrorVisibility};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::manager::auth::middleware::AuthenticatedUser;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

fn error(status: StatusCode, message: &str) -> AppError {
    AppError::new(
        tracing::Level::INFO,
        status,
        AppErrorVisibility::UserFacing,
        json!({ "message": message }),
    )
}

fn internal(e: impl std::fmt::Display) -> AppError {
    AppError::new(
        tracing::Level::ERROR,
        StatusCode::INTERNAL_SERVER_ERROR,
        AppErrorVisibility::Internal,
        json!({ "message": e.to_string() }),
    )
}

async fn ok<A: AppStateInterface, D: Serialize + Send + Sync>(
    app: Arc<A>,
    status: StatusCode,
    data: D,
) -> HandlerResult {
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(status)
            .data(data)
            .build(),
        app,
    )
    .await?
    .into_response())
}

fn company(claims: &crate::manager::auth::dto::claims::Claims) -> Result<Uuid, AppError> {
    claims
        .active_tenant()
        .ok_or_else(|| AppError::from(crate::access::check::Refusal::NoCompany))
}

#[utoipa::path(
    get, path = "/api/data_export/list", tag = "Data export",
    summary = "The last 50 full data exports of the company",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Exports", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Vec<ExportView>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_export:view")
    )
)]
pub async fn list<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
) -> HandlerResult {
    let tenant = company(&claims)?;
    let pool = app.get_tenant_pool(tenant).map_err(internal)?;
    let dir = app.config().integrations().export_dir.clone();
    super::clean_up(&pool, &dir, tenant)
        .await
        .map_err(internal)?;
    let list = super::list(&pool, claims.sub()).await.map_err(internal)?;
    ok(app, StatusCode::OK, list).await
}

/// `{}` or `{ "with_pdfs": false }`
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct StartInput {
    /// The PDFs of the final sales invoices (made one by one; true by
    /// default).
    #[serde(default)]
    pub with_pdfs: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Started {
    pub id: Uuid,
}

#[utoipa::path(
    post, path = "/api/data_export/start", tag = "Data export",
    summary = "Start a full data export of the company in the background",
    request_body = StartInput,
    security(("bearer_auth" = [])),
    responses(
        (status = 202, description = "Started; follow it with the list", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, Started>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_export:export"),
        (status = 409, description = "An export is already running")
    )
)]
pub async fn start<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    axum::Extension(access): axum::Extension<crate::access::check::Access>,
    axum::Json(input): axum::Json<StartInput>,
) -> HandlerResult {
    let tenant = company(&claims)?;
    let pool = app.get_tenant_pool(tenant).map_err(internal)?;
    let dir = app.config().integrations().export_dir.clone();
    super::clean_up(&pool, &dir, tenant)
        .await
        .map_err(internal)?;
    let Some(id) = super::begin(&pool, claims.sub()).await.map_err(internal)? else {
        return Err(error(StatusCode::CONFLICT, RUNNING));
    };
    tokio::spawn(super::run(
        app.clone(),
        claims.clone(),
        pool,
        tenant,
        id,
        input.with_pdfs.unwrap_or(true),
        super::Scope::of(access.granted.all),
    ));
    ok(app, StatusCode::ACCEPTED, Started { id }).await
}

/// `?uuid=<export id>`
#[derive(Debug, Deserialize, IntoParams)]
pub struct ExportQuery {
    pub uuid: Uuid,
}

#[utoipa::path(
    get, path = "/api/data_export/download", tag = "Data export",
    summary = "Download a finished export (only who started it, until it expires)",
    params(ExportQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The ZIP", content_type = "application/zip"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Needs data_export:export"),
        (status = 404, description = "Unknown export, or of another user"),
        (status = 410, description = "Not finished, failed or expired")
    )
)]
pub async fn download<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app): State<Arc<A>>,
    Query(query): Query<ExportQuery>,
) -> HandlerResult {
    let tenant = company(&claims)?;
    let pool = app.get_tenant_pool(tenant).map_err(internal)?;
    let dir = app.config().integrations().export_dir.clone();
    let (path, name) = match super::download(&pool, &dir, tenant, claims.sub(), query.uuid)
        .await
        .map_err(internal)?
    {
        Ok(found) => found,
        Err(NOT_FOUND) => return Err(error(StatusCode::NOT_FOUND, NOT_FOUND)),
        Err(_) => return Err(error(StatusCode::GONE, NOT_READY)),
    };
    let file = tokio::fs::File::open(&path).await.map_err(internal)?;
    let length = file.metadata().await.map_err(internal)?.len();
    let stream = futures_util::stream::unfold(file, |mut file| async move {
        use tokio::io::AsyncReadExt;
        let mut buffer = vec![0u8; 64 * 1024];
        match file.read(&mut buffer).await {
            Ok(0) => None,
            Ok(n) => {
                buffer.truncate(n);
                Some((
                    Ok::<_, std::io::Error>(axum::body::Bytes::from(buffer)),
                    file,
                ))
            }
            Err(e) => Some((Err(e), file)),
        }
    });
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    let safe = super::safe_name(&name);
    if let Ok(value) = HeaderValue::from_str(&format!(r#"attachment; filename="{safe}""#)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok((StatusCode::OK, headers, Body::from_stream(stream)).into_response())
}
