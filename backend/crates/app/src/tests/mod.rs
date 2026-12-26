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

//! Tests of the whole application: every route and its permission, every
//! role against every route, the API document (ADR 0017: only this crate
//! sees every module).

mod access;
mod api_docs;
#[cfg(feature = "approvals")]
mod approvals;
mod enforce;
mod integrations;
#[cfg(feature = "mcp")]
mod mcp;
mod packs;
mod route_source;
#[cfg(all(feature = "integrations", feature = "migration"))]
mod secrets;
