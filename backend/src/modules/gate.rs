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

//! The routes of a module answer 404 "module not active" for a company
//! where it is not effective (ADR 0017). Layered inside `require_auth`
//! (which puts the claims in the request) and outside the permission
//! layer, so an inactive module is refused before its permissions are
//! read. The state comes from the company's access repository, as the
//! roles do.

use crate::access::check::{Checker, Refusal};
use crate::access::repository::AccessRepositoryProvider;
use crate::common::error::v2::AppError;
use crate::manager::auth::dto::claims::Claims;
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

/// Passes the request on when module `id` is effective for the company.
pub async fn require_module<A: AccessRepositoryProvider + Send + Sync + 'static>(
    State((app_state, id)): State<(Arc<A>, &'static str)>,
    request: Request,
    next: Next,
) -> Response {
    // The route test probes every route's permission, whatever the state.
    #[cfg(any(test, feature = "test-support"))]
    if request
        .extensions()
        .get::<crate::access::layer::Probe>()
        .is_some()
    {
        return next.run(request).await;
    }
    // Without a company the permission layer refuses the request.
    let Some(tenant) = request
        .extensions()
        .get::<Claims>()
        .and_then(Claims::active_tenant)
    else {
        return next.run(request).await;
    };
    #[cfg(any(test, feature = "test-support"))]
    let checker = request
        .extensions()
        .get::<crate::access::check::TestChecker>()
        .map_or_else(|| Checker::of(&app_state), |test| test.0.clone());
    #[cfg(not(any(test, feature = "test-support")))]
    let checker = Checker::of(&app_state);
    let inactive = match (checker.company)(tenant) {
        Ok(repo) => repo.inactive_modules().await,
        Err(e) => Err(e),
    };
    match inactive {
        Ok(list) if list.iter().any(|m| m == id) => {
            AppError::from(Refusal::ModuleInactive(id)).into_response()
        }
        Ok(_) => next.run(request).await,
        Err(e) => AppError::from(Refusal::Unavailable(e.to_string())).into_response(),
    }
}
