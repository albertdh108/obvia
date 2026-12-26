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
//! Since R2 the layer enforces ([`super::check`]): a refused request gets
//! 403 (or 401, 503) and its handler never runs; an allowed one carries
//! its [`super::check::Access`] to the handler.

use super::check::{Checker, Gate, check, refused_via};
use super::repository::{AccessRepository, AccessRepositoryProvider};
use super::{Action, Module, Permission};
use crate::common::error::RepositoryResult;
use crate::common::error::v2::AppError;
use crate::manager::auth::dto::claims::Claims;
use axum::extract::{MatchedPath, Request};
use axum::response::{IntoResponse, Response};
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
    requires(state, Permission::Grant(module, action))
}

/// The layer for any permission (member, self-service, instance, derived,
/// in the named company).
pub fn requires<A: AccessRepositoryProvider + Send + Sync + 'static>(
    state: &Arc<A>,
    permission: Permission,
) -> PermissionLayer {
    PermissionLayer {
        permission,
        checker: Checker::of(state),
    }
}

/// Test only: the layer with a given checker.
#[cfg(any(test, feature = "test-support"))]
pub fn with_checker(permission: Permission, checker: Checker) -> PermissionLayer {
    PermissionLayer {
        permission,
        checker,
    }
}

/// Declares the permission of a route; see the module documentation.
#[derive(Clone)]
pub struct PermissionLayer {
    permission: Permission,
    checker: Checker,
}

impl<S> Layer<S> for PermissionLayer {
    type Service = PermissionService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        PermissionService {
            inner,
            permission: self.permission,
            checker: self.checker.clone(),
        }
    }
}

#[derive(Clone)]
pub struct PermissionService<S> {
    inner: S,
    permission: Permission,
    checker: Checker,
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
        #[cfg(any(test, feature = "test-support"))]
        if request.extensions().get::<Probe>().is_some() {
            return Box::pin(std::future::ready(Ok(probe_response(self.permission))));
        }
        // The clone is not ready; keep the ready service for this request.
        let clone = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, clone);
        let permission = self.permission;
        #[cfg(any(test, feature = "test-support"))]
        let checker = request
            .extensions()
            .get::<super::check::TestChecker>()
            .map_or_else(|| self.checker.clone(), |test| test.0.clone());
        #[cfg(not(any(test, feature = "test-support")))]
        let checker = self.checker.clone();
        let claims = request.extensions().get::<Claims>().cloned();
        let channel = claims
            .as_ref()
            .and_then(Claims::key)
            .and_then(|key| key.channel.audit_key());
        let method = request.method().to_string();
        // The route template only, never the query string or the body
        // (decision 13).
        let route = request
            .extensions()
            .get::<MatchedPath>()
            .map_or_else(String::new, |path| path.as_str().to_string());
        Box::pin(async move {
            match check(&checker, claims.as_ref(), permission).await {
                Ok(access) => {
                    // An idempotent replay (`integrations::idempotency`):
                    // allowed as the request itself, then the stored
                    // response instead of the handler.
                    if let Some(replay) = request
                        .extensions()
                        .get::<crate::integrations::idempotency::Replay>()
                    {
                        return Ok(replay.serve());
                    }
                    // A step a module put in the request (the approval of
                    // a key's sensitive request, `obvia-approvals`): it
                    // runs once the request is allowed, before the handler,
                    // and may answer instead of it.
                    if let Some(AfterAllowed(step)) =
                        request.extensions_mut().remove::<AfterAllowed>()
                    {
                        match step.run(request, &access).await {
                            Ok(passed) => request = passed,
                            Err(answer) => return Ok(answer),
                        }
                    }
                    request.extensions_mut().insert(permission);
                    request.extensions_mut().insert(access);
                    request.extensions_mut().insert(checker.clone());
                    request.extensions_mut().insert(Gate {
                        checker,
                        method,
                        route,
                        channel,
                    });
                    inner.call(request).await
                }
                Err(refusal) => {
                    refused_via(
                        &checker,
                        claims.as_ref().map(Claims::sub),
                        claims.as_ref().and_then(Claims::active_tenant),
                        &method,
                        &route,
                        permission,
                        &refusal,
                        channel,
                    )
                    .await;
                    Ok(AppError::from(refusal).into_response())
                }
            }
        })
    }
}

/// What a module crate does with a request after its permission passed and
/// before its handler (ADR 0019: a narrow interface, so the core does not
/// depend on the crate). A layer of the crate puts it in the request as
/// [`AfterAllowed`]; the permission layer takes it out and runs it once:
/// `Ok` goes on to the handler with the request, `Err` is the answer.
#[async_trait::async_trait]
pub trait AfterPermission: Send + Sync {
    async fn run(
        &self,
        request: Request,
        access: &super::check::Access,
    ) -> Result<Request, Response>;
}

/// The extension that carries an [`AfterPermission`] step.
#[derive(Clone)]
pub struct AfterAllowed(pub Arc<dyn AfterPermission>);

/// Test only: a request with this extension stops at the permission layer,
/// which answers with the declared permission in the response extensions,
/// so the route test reads the permission of every route without running
/// its handler.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, Copy)]
pub struct Probe;

#[cfg(any(test, feature = "test-support"))]
fn probe_response(permission: Permission) -> Response {
    use axum::response::IntoResponse;
    let mut response = axum::http::StatusCode::NO_CONTENT.into_response();
    response.extensions_mut().insert(permission);
    response
}
