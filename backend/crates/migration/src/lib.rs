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

//! The data import of Obvia (docs/migration.md): a new company brings its
//! contacts, products, chart, opening balance, open items, stock and
//! purchase invoices from spreadsheets, UBL files or Odoo. Modelled on
//! Odoo's base_import (upload, column mapping, test, import) and
//! ir.model.data (external ids); module `data_import` (ADR 0017).

#[cfg(test)]
mod db_tests;
pub mod handler;
pub mod jobs;
pub mod mapping;
pub mod messages;
pub mod odoo;
pub mod repository;
pub mod routes;
pub mod runner;
pub mod source;
pub mod targets;
pub mod values;

/// The module of the data import (the catalogue, `company_modules`).
pub const MODULE_ID: &str = "data_import";

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::handler::targets,
    crate::handler::example,
    crate::handler::list,
    crate::handler::get,
    crate::handler::errors_csv,
    crate::handler::upload,
    crate::handler::set_mapping,
    crate::handler::test,
    crate::handler::execute,
    crate::handler::delete,
    crate::handler::templates,
    crate::handler::save_template,
    crate::handler::delete_template,
    crate::handler::connections,
    crate::handler::save_connection,
    crate::handler::delete_connection,
    crate::handler::check_connection,
    crate::handler::fetch_odoo,
))]
pub struct ApiDoc;

/// The sealed column of this crate: the API keys of the Odoo connections
/// (`obvia_cli secrets rotate` reseals them, backlog 21).
pub const SEALED: obvia::common::secrets::SealedColumn = obvia::common::secrets::SealedColumn {
    table: "import_odoo_connections",
    column: "api_key_secret",
};

pub fn register_hooks() {
    obvia::modules::register_built(&[MODULE_ID]);
    obvia::common::secrets::register_sealed_column(SEALED);
}
