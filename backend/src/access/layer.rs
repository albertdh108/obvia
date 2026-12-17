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

//! The layer every route declares its permission with:
//!
//! ```ignore
//! .route("/post", post(handler::post::<A>).route_layer(permission(&module, JournalEntries, Post)))
//! ```
//!
//! Report mode (steps R0 and R1): the layer checks the request and writes a
//! refusal it would make to the server log, then always runs the handler.
//! Nothing is refused until R2. Since R1 a module permission is checked
//! against the user's roles in the company database.

use super::repository::{AccessRepository, AccessRepositoryProvider};
use super::{Action, Module, Permission};
use crate::common::error::RepositoryResult;
use crate::manager::auth::dto::claims::Claims;
use axum::extract::{MatchedPath, Request};
use axum::response::Response;
use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use tower::{Layer, Service};
use uuid::Uuid;

/// The access repository of a company, taken from the application state.
pub type AccessSource =
    Arc<dyn Fn(Uuid) -> RepositoryResult<Arc<dyn AccessRepository + Send + Sync>> + Send + Sync>;

/// The layer for an action in a module.
pub fn permission<A: AccessRepositoryProvider + Send + Sync + 'static>(
    state: &Arc<A>,
    module: Module,
    action: Action,
) -> PermissionLayer {
    let state = state.clone();
    PermissionLayer {
        permission: Permission::Grant(module, action),
        access: Some(Arc::new(move |tenant_id| state.access_repo(tenant_id))),
    }
}

/// The layer for any other permission (member, self-service, instance,
/// derived); these need no roles.
pub fn requires(permission: Permission) -> PermissionLayer {
    PermissionLayer {
        permission,
        access: None,
    }
}

/// Test only: the layer with a given access repository.
#[cfg(test)]
pub fn with_access(
    permission: Permission,
    access: Arc<dyn AccessRepository + Send + Sync>,
) -> PermissionLayer {
    PermissionLayer {
        permission,
        access: Some(Arc::new(move |_| Ok(access.clone()))),
    }
}

/// Declares the permission of a route; see the module documentation.
#[derive(Clone)]
pub struct PermissionLayer {
    permission: Permission,
    access: Option<AccessSource>,
}

impl<S> Layer<S> for PermissionLayer {
    type Service = PermissionService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        PermissionService {
            inner,
            permission: self.permission,
            access: self.access.clone(),
        }
    }
}

#[derive(Clone)]
pub struct PermissionService<S> {
    inner: S,
    permission: Permission,
    access: Option<AccessSource>,
}

impl<S> Service<Request> for PermissionService<S>
where
    S: Service<Request, Response = Response, Error = Infallible> + Clone + Send + 'static,
    S::Future: Send + 'static,
{
    type Response = Response;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Response, Infallible>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, mut request: Request) -> Self::Future {
        #[cfg(test)]
        if request.extensions().get::<Probe>().is_some() {
            return Box::pin(std::future::ready(Ok(probe_response(self.permission))));
        }
        // The clone is not ready; keep the ready service for this request.
        let clone = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, clone);
        let (permission, access) = (self.permission, self.access.clone());
        let claims = request.extensions().get::<Claims>().cloned();
        let method = request.method().clone();
        let route = request
            .extensions()
            .get::<MatchedPath>()
            .map_or_else(String::new, |path| path.as_str().to_string());
        Box::pin(async move {
            report(
                claims.as_ref(),
                &method,
                &route,
                permission,
                access.as_ref(),
            )
            .await;
            request.extensions_mut().insert(permission);
            inner.call(request).await
        })
    }
}

/// Why the request would be refused before its roles are read, if it would.
pub fn would_refuse(claims: Option<&Claims>, permission: Permission) -> Option<&'static str> {
    let Some(claims) = claims else {
        return Some("not logged in");
    };
    if permission.needs_company() && claims.active_tenant().is_none() {
        return Some("no active company");
    }
    None
}

/// Why the request would be refused, reading the user's roles for a module
/// permission. `Err` when the roles cannot be read.
pub async fn decide(
    claims: Option<&Claims>,
    permission: Permission,
    access: Option<&AccessSource>,
) -> Result<Option<&'static str>, String> {
    if let Some(reason) = would_refuse(claims, permission) {
        return Ok(Some(reason));
    }
    let (Some(claims), Some(access), Permission::Grant(..)) = (claims, access, permission) else {
        return Ok(None);
    };
    let Some(tenant_id) = claims.active_tenant() else {
        return Ok(None);
    };
    let repo = access(tenant_id).map_err(|e| e.to_string())?;
    let granted = repo
        .granted(claims.sub())
        .await
        .map_err(|e| e.to_string())?;
    if granted.allows(permission) {
        return Ok(None);
    }
    // Only for a would-be refusal: is the company set up at all?
    let complete = repo
        .setup()
        .await
        .map_err(|e| e.to_string())?
        .is_some_and(|state| state.complete);
    Ok(Some(if complete { NO_ROLE } else { NOT_SET_UP }))
}

/// The user's roles lack the permission.
pub const NO_ROLE: &str = "no role with the permission";
/// The roles of the company are not set up (`access_setup`); R2 refuses
/// with a clear message.
pub const NOT_SET_UP: &str = "the roles of the company are not set up";

/// Problems of a whole company are logged once per company and kind every
/// ten minutes, not per request.
fn first_in_a_while(tenant: Option<Uuid>, kind: &'static str) -> bool {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    use std::time::{Duration, Instant};
    type Seen = HashMap<(Option<Uuid>, &'static str), Instant>;
    static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(Default::default);
    let mut seen = SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let now = Instant::now();
    match seen.get(&(tenant, kind)) {
        Some(at) if now.duration_since(*at) < Duration::from_secs(600) => false,
        _ => {
            seen.insert((tenant, kind), now);
            true
        }
    }
}

/// Report mode: log the refusal the server would make. The route template
/// only, never the query string or the body (decision 13).
async fn report(
    claims: Option<&Claims>,
    method: &axum::http::Method,
    route: &str,
    permission: Permission,
    access: Option<&AccessSource>,
) {
    let tenant = claims.and_then(Claims::active_tenant);
    match decide(claims, permission, access).await {
        Ok(None) => {}
        Ok(Some(NOT_SET_UP)) => {
            if first_in_a_while(tenant, NOT_SET_UP) {
                tracing::error!(
                    mode = "report",
                    ?tenant,
                    "the roles of the company are not set up: its users would be refused \
                     (see access_setup; logged once every ten minutes)"
                );
            }
        }
        Ok(Some(reason)) => tracing::warn!(
            mode = "report",
            %permission,
            %method,
            route,
            user = ?claims.map(Claims::sub),
            ?tenant,
            reason,
            "access would be refused"
        ),
        Err(error) => {
            if first_in_a_while(tenant, "unreadable") {
                tracing::warn!(
                    mode = "report",
                    ?tenant,
                    %permission,
                    %method,
                    route,
                    error,
                    "access not checked: the roles could not be read (logged once every ten \
                     minutes per company)"
                );
            }
        }
    }
}

/// Test only: a request with this extension stops at the permission layer,
/// which answers with the declared permission in the response extensions,
/// so the route test reads the permission of every route without running
/// its handler.
#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub struct Probe;

#[cfg(test)]
fn probe_response(permission: Permission) -> Response {
    use axum::response::IntoResponse;
    let mut response = axum::http::StatusCode::NO_CONTENT.into_response();
    response.extensions_mut().insert(permission);
    response
}
