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

//! The integrations of a company (`docs/integrations.md`): integration
//! principals with roles, their API keys, webhook subscriptions and the
//! job that delivers the events of the transactional outbox to them. The
//! key layer, the idempotency middleware and the outbox itself are in the
//! core (`obvia::integrations`), which the routes of every module go
//! through; this crate is the module (app) `integrations` (ADR 0017).
//!
//! Functional references: Odoo's API keys (`res.users.apikeys`, Odoo
//! Community, LGPL-3.0) and OCA `webhook` (Odoo 12-16, AGPL-3.0) for the
//! subscriptions; rebuilt in Rust, no code taken. Deviations are in
//! `docs/integrations.md` and `docs/webhooks.md`.

#[cfg(test)]
pub(crate) mod db_tests;
pub mod delivery;
pub mod handler;
pub mod repository;
pub mod routes;
#[cfg(test)]
mod webhook_db_tests;
pub mod webhooks;

/// The sealed column of this crate: the webhook secrets (`obvia_cli
/// secrets rotate` reseals them, backlog 21).
pub const SEALED: obvia::common::secrets::SealedColumn = obvia::common::secrets::SealedColumn {
    table: "webhook_subscriptions",
    column: "secret",
};

/// What the application registers for this crate at start (ADR 0017).
pub fn register_hooks() {
    obvia::common::secrets::register_sealed_column(SEALED);
}

/// The background jobs of the module: the webhook delivery.
pub mod jobs {
    pub use crate::delivery::spawn;
}

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::handler::list,
    crate::handler::options,
    crate::handler::create,
    crate::handler::update,
    crate::handler::create_key,
    crate::handler::revoke_key,
    crate::handler::list_webhooks,
    crate::handler::deliveries,
    crate::handler::create_webhook,
    crate::handler::update_webhook,
    crate::handler::delete_webhook,
    crate::handler::resend,
))]
pub struct ApiDoc;
