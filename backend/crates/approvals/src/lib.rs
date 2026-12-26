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

//! Human approval of sensitive actions of integrations
//! (`docs/approvals.md`, decision 37 proposed): a write of an API key that
//! the company's policy names (through `/api/v1` or the MCP server) is not
//! run; it is stored with a summary and its body, a person with the right
//! approves or rejects it on the screen Goedkeuringen, and an approved
//! request runs then, as the integration with its key's current rights.
//!
//! | Part | Where |
//! |---|---|
//! | The operations a policy can name, their defaults and documents | [`operations`] |
//! | The gate on `/api/v1` and the `202 approval_required` answer | [`gate`] |
//! | Running an approved request | [`execute`] |
//! | The summary for the approver | [`summary`] |
//! | Tables, decisions, audit | [`repository`] |
//! | Routes, expiry job, the 202 in the document of version 1 | [`routes`], [`jobs`], [`document`] |
//!
//! The crate is the module (app) `approvals` (ADR 0017); it needs the
//! module Integraties, whose keys it gates. The core knows it only through
//! two narrow interfaces (ADR 0019): the permission layer runs the step
//! the gate puts in the request (`obvia::access::layer::AfterAllowed`),
//! and the documented answer (`obvia::integrations::approval`), which the
//! MCP server reads; neither depends on this crate.

#[cfg(test)]
mod db_tests;
pub mod document;
pub mod execute;
pub mod gate;
pub mod handler;
pub mod jobs;
pub mod model;
pub mod operations;
pub mod repository;
pub mod routes;
pub mod summary;

/// The id of the module (app) (`docs/modules.md`).
pub const MODULE_ID: &str = "approvals";

/// What the application registers for this crate at start (ADR 0017).
pub fn register_hooks() {
    obvia::modules::register_built(&[MODULE_ID]);
}

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        crate::handler::list,
        crate::handler::pending_count,
        crate::handler::get,
        crate::handler::approve,
        crate::handler::reject,
        crate::handler::policy,
        crate::handler::update_policy,
    ),
    components(schemas(crate::model::ApprovalRequired))
)]
pub struct ApiDoc;
