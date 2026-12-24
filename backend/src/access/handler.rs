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

//! `GET /api/access`: what the user may do, for the screens (R3). The
//! screens hide what is not allowed; the server still checks every request.

use super::check::{Access, Gate, Refusal, two_factor};
use super::roles::catalogue_pairs;
use super::{Action, Module, Permission};
use crate::common::AppStateInterface;
use crate::common::dto::{EmptyType, SuccessResponseBuilder};
use crate::common::extractors::ClientContext;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::manager::auth::middleware::AuthenticatedUser;
use axum::Extension;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Serialize;
use std::sync::Arc;
use tracing::instrument;
use utoipa::ToSchema;
use uuid::Uuid;

/// The user's permissions in the active company.
#[derive(Debug, Serialize, ToSchema, PartialEq, Eq)]
pub struct AccessView {
    /// The active company; `None`: no company, no permissions.
    pub tenant: Option<Uuid>,
    /// Every permission, also of modules added later (bedrijfsbeheerder).
    pub all: bool,
    /// `module:action`, e.g. `sales_invoices:post`; with `all`, every pair
    /// of the catalogue.
    pub permissions: Vec<String>,
    /// The keys of the user's roles.
    pub roles: Vec<String>,
    pub instance_admin: bool,
    /// Whether the user may create a company (decision 16).
    pub can_create_company: bool,
    /// The second factor (R4c).
    pub two_factor: TwoFactorView,
    /// The modules (apps) not active for the company (ADR 0017): their
    /// menu items, tiles and "to do" lines are hidden.
    pub inactive_modules: Vec<String>,
    /// The access modules whose permissions are off because the only app
    /// that uses them is inactive (role AND module).
    pub hidden_modules: Vec<String>,
}

/// The second factor of the user, for the screens.
#[derive(Debug, Serialize, ToSchema, PartialEq, Eq, Default)]
pub struct TwoFactorView {
    /// It is on.
    pub on: bool,
    /// This login passed it.
    pub passed: bool,
    /// What the user must do before anything else: `setup` (set it up) or
    /// `login` (log in again with a code); `None`: nothing.
    pub needed: Option<String>,
}

fn pair(module: Module, action: Action) -> String {
    format!("{}:{}", module.key(), action.key())
}

#[utoipa::path(
    get, path = "/api/access", tag = "Access",
    summary = "The user's permissions in the active company",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Permissions", body = crate::common::dto::SuccessResponse<crate::common::dto::EmptyType, AccessView>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Not a member of the active company, or the user is not active"),
        (status = 503, description = "The permissions cannot be read")
    )
)]
#[instrument(name = "obvia::access::handler::get", skip(app_state))]
pub async fn get<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Extension(gate): Extension<Gate>,
    Extension(access): Extension<Access>,
) -> HandlerResult {
    let unavailable =
        |e: crate::common::error::RepositoryError| Refusal::Unavailable(e.to_string());
    // The layer read the user's state for `SelfService` (and refused an
    // inactive user); without it, refuse rather than guess.
    let state = access
        .user_state
        .ok_or_else(|| Refusal::Unavailable("user state not read".into()))?;
    let mut view = AccessView {
        tenant: claims.active_tenant(),
        all: false,
        permissions: Vec::new(),
        roles: Vec::new(),
        instance_admin: state.instance_admin,
        can_create_company: gate.checker.self_service_companies || state.instance_admin,
        two_factor: TwoFactorView {
            on: state.two_factor_on,
            passed: state.two_factor_on
                && claims.mfa()
                && claims.mfa_epoch() == state.two_factor_epoch,
            needed: None,
        },
        inactive_modules: Vec::new(),
        hidden_modules: Vec::new(),
    };
    let needed = |refusal: &Refusal| match refusal {
        Refusal::TwoFactorSetup => Some("setup".to_string()),
        Refusal::TwoFactorLogin => Some("login".to_string()),
        _ => None,
    };
    // Outside a company: systeembeheerder, or a role recorded earlier.
    if let Err(refusal) = two_factor(&gate.checker, &claims, &state, false) {
        view.two_factor.needed = needed(&refusal);
    }
    if let Some(tenant) = claims.active_tenant()
        && view.two_factor.needed.is_none()
    {
        // The same checks as every company request: membership, setup,
        // roles, the second factor; fails closed, except that a missing
        // second factor is reported for its screen.
        let access = match gate.check(&claims, Permission::Member).await {
            Ok(access) => access,
            Err(refusal) if needed(&refusal).is_some() => {
                view.two_factor.needed = needed(&refusal);
                return respond(app_state, view).await;
            }
            Err(refusal) => return Err(refusal.into()),
        };
        view.all = access.granted.all;
        view.permissions = if access.granted.all {
            catalogue_pairs().map(|(m, a)| pair(m, a)).collect()
        } else {
            access
                .granted
                .pairs
                .iter()
                .map(|(m, a)| format!("{m}:{a}"))
                .collect()
        };
        let repo = (gate.checker.company)(tenant).map_err(unavailable)?;
        view.roles = repo.role_keys(claims.sub()).await.map_err(unavailable)?;
        view.inactive_modules = repo.inactive_modules().await.map_err(unavailable)?;
        view.hidden_modules = crate::modules::CATALOGUE
            .iter()
            .filter(|m| view.inactive_modules.iter().any(|id| id == m.id))
            .flat_map(|m| m.owns.iter().map(|module| module.key().to_string()))
            .collect();
        let hidden = view.hidden_modules.clone();
        view.permissions.retain(|pair| {
            !hidden
                .iter()
                .any(|key| pair.split(':').next() == Some(key.as_str()))
        });
    }
    respond(app_state, view).await
}

async fn respond<A: AppStateInterface>(app_state: Arc<A>, view: AccessView) -> HandlerResult {
    Ok(map_handler_err(
        SuccessResponseBuilder::<EmptyType, _>::new()
            .status_code(StatusCode::OK)
            .data(view)
            .build(),
        app_state,
    )
    .await?
    .into_response())
}
