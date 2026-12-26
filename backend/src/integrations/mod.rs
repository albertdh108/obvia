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

//! The integration API for other programs (`docs/integrations.md`): API
//! keys of integrations, the idempotency of retried requests, the
//! transactional outbox of business events, and the public version
//! prefix `/api/v1` (ADR 0018).
//!
//! An **integration** is a principal of one company, like a user without
//! a login: a row in the company's `users` (kind `integration`, so the
//! foreign keys of the records it makes hold) and in `integrations`, with
//! roles of the company's access control (deny by default). Its **API
//! keys** (`Authorization: Bearer obv_...`) are shown once, stored as a
//! SHA-256 hash and found by their prefix. A key's request carries
//! [`KeyGrant`] in its [`Claims`]; every permission check, module gate
//! and audit entry then works as for a user, narrowed to the key's scopes
//! and never reaching what [`forbidden_for_keys`] lists (decision 32).
//!
//! Odoo's API keys (`res.users.apikeys`, LGPL-3.0, Odoo Community) are the
//! functional reference: a named key per user, shown once, an index
//! prefix and a hash, revocable. Deviations: the key belongs to an
//! integration principal of one company instead of a person, has scopes,
//! an optional expiry and an IP allowlist, and is limited per minute.

pub mod approval;
pub mod idempotency;
#[cfg(test)]
mod idempotency_db_tests;
pub mod keys;
#[cfg(test)]
mod migration_db_tests;
pub mod outbox;
pub mod v1;

use crate::access::roles::Granted;
use crate::access::{Action, Module, Permission};
use std::collections::BTreeSet;
use uuid::Uuid;

/// The layers of the integration API on the routes of `/api/v1`: the API
/// key layer ([`keys::resolve`]) first, then the idempotency layer
/// ([`idempotency::layer`]), which needs the principal the key layer
/// finds.
pub fn v1_layers<A: crate::common::AppStateInterface>(
    router: axum::Router,
    app_state: std::sync::Arc<A>,
) -> axum::Router {
    router
        .layer(axum::middleware::from_fn_with_state(
            app_state.clone(),
            idempotency::layer::<A>,
        ))
        .layer(axum::middleware::from_fn_with_state(
            app_state,
            keys::resolve::<A>,
        ))
}

/// The layer of the integration API on the internal routes (`/api`, the
/// screens): an API key is refused there ([`keys::only_on_v1`]); keys work
/// on the frozen operations of `/api/v1` only (ADR 0018).
pub fn internal_layers(router: axum::Router) -> axum::Router {
    router.layer(axum::middleware::from_fn(keys::only_on_v1))
}

/// The id of the module (app) of the integrations (`docs/modules.md`).
pub const MODULE_ID: &str = "integrations";

/// What an API key never reaches, whatever its scopes and its
/// integration's roles (decision 32): user and role management, the
/// integrations themselves (keys, webhooks), company administration, the
/// full data export and the data import (decision 33, approved by the owner, 25 Dec 2026),
/// and the approvals of their own requests (decision 37, proposed).
/// Two-factor, self-service and instance routes are refused to keys in the
/// checks.
pub fn forbidden_for_keys(module: Module, action: Action) -> bool {
    matches!(
        module,
        Module::Users
            | Module::Integrations
            | Module::DataExport
            | Module::DataImport
            | Module::Approvals
    ) || (module == Module::Company && action == Action::Administer)
}

/// Whether the role may be held by an integration: never the
/// bedrijfsbeheerder (every permission, and the second factor a key cannot
/// pass).
pub fn role_allowed_for_integrations(all_permissions: bool) -> bool {
    !all_permissions
}

/// The key of a request: put in its [`Claims`] by [`keys::resolve`],
/// never read from a token.
///
/// [`Claims`]: crate::manager::auth::dto::claims::Claims
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyGrant {
    pub key_id: Uuid,
    pub integration_id: Uuid,
    /// The integration's name, for the logs.
    pub name: String,
    /// `(module, action)` pairs the key may use.
    pub scopes: BTreeSet<(String, String)>,
    /// How the key's request came in: the API itself, or a tool call of
    /// the MCP server (`docs/mcp.md`), which dispatches to the same route.
    pub channel: Channel,
}

/// The channel of a key's request, for the audit log: a refusal of a
/// request that came through the MCP server carries `"channel": "mcp"` in
/// its detail; one of the API itself carries no channel, as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Channel {
    #[default]
    Api,
    Mcp,
}

impl Channel {
    /// The value written to the audit log, if any.
    pub fn audit_key(self) -> Option<&'static str> {
        match self {
            Channel::Api => None,
            Channel::Mcp => Some("mcp"),
        }
    }
}

impl KeyGrant {
    /// Whether the key's scopes allow the permission, before the roles.
    pub fn allows(&self, permission: Permission) -> bool {
        match permission {
            Permission::Grant(module, action) => {
                !forbidden_for_keys(module, action)
                    && self
                        .scopes
                        .contains(&(module.key().to_string(), action.key().to_string()))
            }
            Permission::Member | Permission::Derived => true,
            _ => false,
        }
    }

    /// The integration's permissions narrowed to the key: its scopes,
    /// without what keys never hold.
    pub fn narrow(&self, granted: &Granted) -> Granted {
        let pairs = self
            .scopes
            .iter()
            .filter(|(m, a)| granted.all || granted.pairs.contains(&(m.clone(), a.clone())))
            .filter(|(m, a)| allowed_pair(m, a))
            .cloned()
            .collect();
        Granted { all: false, pairs }
    }
}

/// Whether a `module:action` pair of the catalogue may be a key's scope.
pub fn allowed_pair(module: &str, action: &str) -> bool {
    crate::access::CATALOGUE.iter().any(|(m, actions)| {
        m.key() == module
            && actions
                .iter()
                .any(|a| a.key() == action && !forbidden_for_keys(*m, *a))
    })
}

/// Parses `module:action`; `None` when the pair is not in the catalogue.
pub fn parse_pair(text: &str) -> Option<(String, String)> {
    let (module, action) = text.split_once(':')?;
    crate::access::CATALOGUE
        .iter()
        .any(|(m, actions)| m.key() == module && actions.iter().any(|a| a.key() == action))
        .then(|| (module.to_string(), action.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(scopes: &[(&str, &str)]) -> KeyGrant {
        KeyGrant {
            key_id: Uuid::nil(),
            integration_id: Uuid::nil(),
            name: "shop".into(),
            scopes: scopes
                .iter()
                .map(|(m, a)| (m.to_string(), a.to_string()))
                .collect(),
            channel: Channel::Api,
        }
    }

    #[test]
    fn keys_never_reach_users_integrations_or_company_administration() {
        let key = grant(&[
            ("users", "administer"),
            ("users", "view"),
            ("integrations", "administer"),
            ("company", "administer"),
            ("company", "view"),
            ("contacts", "view"),
        ]);
        assert!(!key.allows(Permission::Grant(Module::Users, Action::Administer)));
        assert!(!key.allows(Permission::Grant(Module::Users, Action::View)));
        assert!(!key.allows(Permission::Grant(Module::Integrations, Action::Administer)));
        assert!(!key.allows(Permission::Grant(Module::Company, Action::Administer)));
        assert!(key.allows(Permission::Grant(Module::Company, Action::View)));
        assert!(key.allows(Permission::Grant(Module::Contacts, Action::View)));
        assert!(!key.allows(Permission::Grant(Module::Contacts, Action::Create)));
        for other in [
            Permission::SelfService,
            Permission::TwoFactorSetup,
            Permission::Instance,
            Permission::InNamedCompany(Module::Company, Action::Administer),
        ] {
            assert!(!key.allows(other), "{other}");
        }
        assert!(key.allows(Permission::Member));
    }

    #[test]
    fn narrowing_keeps_only_scopes_the_roles_hold() {
        let key = grant(&[
            ("contacts", "view"),
            ("contacts", "create"),
            ("users", "view"),
        ]);
        let roles = Granted {
            all: false,
            pairs: [("contacts", "view"), ("users", "view"), ("quotes", "view")]
                .iter()
                .map(|(m, a)| (m.to_string(), a.to_string()))
                .collect(),
        };
        let narrowed = key.narrow(&roles);
        assert!(!narrowed.all);
        assert_eq!(
            narrowed.pairs,
            [("contacts".to_string(), "view".to_string())]
                .into_iter()
                .collect()
        );
        // Even a role with every permission gives a key only its scopes.
        let narrowed = key.narrow(&Granted::everything());
        assert!(!narrowed.all);
        assert_eq!(narrowed.pairs.len(), 2);
    }

    #[test]
    fn pairs_parse_only_from_the_catalogue() {
        assert_eq!(
            parse_pair("contacts:view"),
            Some(("contacts".into(), "view".into()))
        );
        assert_eq!(parse_pair("contacts:close"), None);
        assert_eq!(parse_pair("nothing:view"), None);
        assert_eq!(parse_pair("contacts"), None);
        assert!(allowed_pair("contacts", "view"));
        assert!(!allowed_pair("users", "view"));
        assert!(!allowed_pair("company", "administer"));
        assert!(allowed_pair("company", "view"));
    }
}
