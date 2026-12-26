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

//! The MCP server (Model Context Protocol) of Obvia: `/mcp` in the same
//! process, for AI clients, with the rights of an API key and nothing
//! more (ADR 0020, `docs/mcp.md`, decision 34, approved by the owner on 26 Dec 2026).
//!
//! | Part | Where |
//! |---|---|
//! | JSON-RPC and the protocol revisions | [`protocol`] |
//! | The tools, from the operations of `/api/v1` | [`tools`] |
//! | The endpoint and the dispatch to the routes of `/api/v1` | [`transport`] |
//! | The MCP setting of an integration | [`settings`], [`routes`] |
//!
//! The crate is the module (app) `mcp` (ADR 0017); it needs the module
//! Integraties, whose keys it uses.

#[cfg(test)]
mod db_tests;
pub mod protocol;
pub mod routes;
pub mod settings;
pub mod tools;
pub mod transport;

/// The id of the module (app) of the MCP server (`docs/modules.md`).
pub const MODULE_ID: &str = "mcp";

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017). The endpoint
/// `/mcp` itself is JSON-RPC, outside the OpenAPI document (`docs/mcp.md`).
#[derive(utoipa::OpenApi)]
#[openapi(paths(crate::settings::get, crate::settings::update))]
pub struct ApiDoc;
