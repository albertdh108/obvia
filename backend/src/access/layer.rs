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
//! .route("/post", post(handler::post::<A>).route_layer(permission(JournalEntries, Post)))
//! ```
//!
//! Report mode (step R0): the layer checks the request and writes a refusal
//! it would make to the server log, then always runs the handler. Nothing
//! is refused until R2. Until the roles exist (R1) every member of a company
//! holds every permission, so the only would-be refusal is a company
//! permission without an active company.

use super::{Action, Module, Permission};
use crate::manager::auth::dto::claims::Claims;
use axum::extract::{MatchedPath, Request};
use axum::response::Response;
use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use tower::{Layer, Service};

/// The layer for an action in a module.
pub fn permission(module: Module, action: Action) -> PermissionLayer {
    PermissionLayer(Permission::Grant(module, action))
}

/// The layer for any other permission (member, self-service, instance,
/// derived).
pub fn requires(permission: Permission) -> PermissionLayer {
    PermissionLayer(permission)
}

/// Declares the permission of a route; see the module documentation.
#[derive(Debug, Clone, Copy)]
pub struct PermissionLayer(Permission);

impl<S> Layer<S> for PermissionLayer {
    type Service = PermissionService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        PermissionService {
            inner,
            permission: self.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PermissionService<S> {
    inner: S,
    permission: Permission,
}

impl<S> Service<Request> for PermissionService<S>
where
    S: Service<Request, Response = Response, Error = Infallible>,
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
        report(&request, self.permission);
        request.extensions_mut().insert(self.permission);
        Box::pin(self.inner.call(request))
    }
}

/// Why the request would be refused, if it would.
pub fn would_refuse(claims: Option<&Claims>, permission: Permission) -> Option<&'static str> {
    let Some(claims) = claims else {
        return Some("not logged in");
    };
    if permission.needs_company() && claims.active_tenant().is_none() {
        return Some("no active company");
    }
    None
}

/// Report mode: log the refusal the server would make. The route template
/// only, never the query string or the body (decision 13).
fn report(request: &Request, permission: Permission) {
    let claims = request.extensions().get::<Claims>();
    if let Some(reason) = would_refuse(claims, permission) {
        let route = request
            .extensions()
            .get::<MatchedPath>()
            .map_or("", MatchedPath::as_str);
        tracing::warn!(
            mode = "report",
            %permission,
            method = %request.method(),
            route,
            user = ?claims.map(Claims::sub),
            reason,
            "access would be refused"
        );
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
