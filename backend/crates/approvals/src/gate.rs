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

//! The gate in front of the operations of version 1 (`docs/approvals.md`).
//!
//! The application puts [`layer`] on the routes of `/api/v1`, inside the
//! key layer and the idempotency layer, so it sees the key's claims and a
//! replay passes it untouched. For a write of an API key that the policy
//! names, it reads the body and the summary and puts an
//! [`obvia::access::layer::AfterAllowed`] step in the request: the route's
//! permission layer runs it once the key's request is allowed (the module
//! gate and the permission passed, so a key without the right gets its
//! 403 as before), and the step stores the request and answers `202`
//! instead of the handler. A person's request, a read, an operation the
//! policy leaves free and an approved request being executed (marked with
//! [`Executing`]) pass.

use crate::model::{ApprovalRequired, ApprovalStatus};
use crate::operations;
use crate::repository::{self as repo, Created, NewRequest};
use crate::summary;
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use obvia::access::check::Access;
use obvia::access::layer::{AfterAllowed, AfterPermission};
use obvia::common::AppStateInterface;
use obvia::integrations::{Channel, KeyGrant};
use obvia::manager::auth::dto::claims::Claims;
use serde_json::json;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

/// The largest body stored for approval (the operations of version 1 send
/// small JSON documents).
pub const MAX_BODY: usize = 1024 * 1024;

pub const REQUIRED: &str = "A műveletet egy személynek jóvá kell hagynia, mielőtt végrehajtják";

/// Marks the in-process request that runs an approved request; only this
/// crate makes it, a client cannot.
#[derive(Debug, Clone, Copy)]
pub struct Executing(pub Uuid);

fn error(status: StatusCode, message: &str, code: &str) -> Response {
    (
        status,
        axum::Json(json!({ "error": { "message": message, "code": code } })),
    )
        .into_response()
}

/// The gate on the routes of version 1 (`routes` without the prefix).
pub fn layer<A: AppStateInterface>(routes: Router, app: Arc<A>) -> Router {
    routes.layer(axum::middleware::from_fn_with_state(app, gate::<A>))
}

async fn gate<A: AppStateInterface>(
    State(app): State<Arc<A>>,
    request: Request,
    next: Next,
) -> Response {
    if !matches!(*request.method(), Method::POST | Method::PUT)
        || request.extensions().get::<Executing>().is_some()
        || request
            .extensions()
            .get::<obvia::integrations::idempotency::Replay>()
            .is_some()
    {
        return next.run(request).await;
    }
    let Some(claims) = request.extensions().get::<Claims>().cloned() else {
        return next.run(request).await;
    };
    let (Some(grant), Some(tenant)) = (claims.key().cloned(), claims.active_tenant()) else {
        return next.run(request).await;
    };
    let Some(op) = operations::find(request.method().as_str(), request.uri().path()) else {
        return next.run(request).await;
    };
    let Ok(pool) = app.get_tenant_pool(tenant) else {
        return next.run(request).await;
    };
    // ADR 0017: the module off is no gate (the bedrijfsbeheerder's choice,
    // docs/approvals.md); its requests stay stored.
    if !obvia::modules::is_built(crate::MODULE_ID)
        || !obvia::modules::repository::is_active(&pool, crate::MODULE_ID).await
    {
        return next.run(request).await;
    }
    let rule = match repo::rule(&pool, grant.integration_id, op).await {
        Ok(Some(rule)) => rule,
        Ok(None) => return next.run(request).await,
        Err(e) => {
            tracing::error!(%tenant, "approval policy not read: {e}");
            return error(
                StatusCode::SERVICE_UNAVAILABLE,
                obvia::access::check::UNAVAILABLE,
                "unavailable",
            );
        }
    };
    let (parts, body) = request.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, MAX_BODY).await else {
        return error(
            StatusCode::PAYLOAD_TOO_LARGE,
            obvia::integrations::idempotency::TOO_LARGE,
            "payload_too_large",
        );
    };
    let summary = summary::of(&pool, op, &bytes).await;
    if let repo::Rule::Above(min) = &rule
        && summary.amount.as_ref().is_some_and(|amount| amount < min)
    {
        return next
            .run(Request::from_parts(parts, Body::from(bytes)))
            .await;
    }
    let idempotency_key = parts
        .headers
        .get(obvia::integrations::idempotency::HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let step = Create {
        pool,
        request: NewRequest {
            integration_id: grant.integration_id,
            key_id: grant.key_id,
            channel: channel_key(&grant),
            method: op.method.to_string(),
            path: op.path.to_string(),
            body: bytes.to_vec(),
            summary: summary.value,
            idempotency_key,
            reason: rule.reason(),
        },
    };
    let mut request = Request::from_parts(parts, Body::from(bytes));
    request
        .extensions_mut()
        .insert(AfterAllowed(Arc::new(step)));
    next.run(request).await
}

fn channel_key(grant: &KeyGrant) -> &'static str {
    match grant.channel {
        Channel::Api => "api",
        Channel::Mcp => "mcp",
    }
}

/// Stores the request once it is allowed, and answers `202`.
struct Create {
    pool: Arc<PgPool>,
    request: NewRequest,
}

#[async_trait::async_trait]
impl AfterPermission for Create {
    async fn run(&self, _request: Request, _access: &Access) -> Result<Request, Response> {
        Err(match repo::create(&self.pool, &self.request).await {
            Ok(Created::New(status)) | Ok(Created::Existing(status)) => accepted(status),
            Ok(Created::Reused) => error(
                StatusCode::UNPROCESSABLE_ENTITY,
                obvia::integrations::idempotency::REUSED,
                "idempotency_key_reused",
            ),
            Err(e) => {
                tracing::error!("approval request not stored: {e:?}");
                error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    obvia::access::check::UNAVAILABLE,
                    "unavailable",
                )
            }
        })
    }
}

/// `202 Accepted` with the approval and a `Location` of its status.
pub fn accepted(status: ApprovalStatus) -> Response {
    let location = format!(
        "/api/v1{}?uuid={}",
        obvia::integrations::approval::STATUS_PATH,
        status.id
    );
    let body = ApprovalRequired {
        code: obvia::integrations::approval::APPROVAL_REQUIRED.into(),
        message: REQUIRED.into(),
        approval: status,
    };
    let mut response = (StatusCode::ACCEPTED, axum::Json(json!({ "data": body }))).into_response();
    if let Ok(value) = HeaderValue::from_str(&location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    response
}
