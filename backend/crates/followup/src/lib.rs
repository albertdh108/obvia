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

//! Payment follow-up of overdue customer invoices (docs/followup.md;
//! functions 3.4 of the functional decomposition). The flow and the names
//! follow Odoo: follow-up levels (days after the due date, e-mail, letter,
//! automatic), the follow-up report per customer with every overdue
//! invoice, "Send by e-mail", "Print", "Do it later" (next reminder),
//! customers excluded, items blocked (disputed), the history. The rule of
//! the levels comes from OCA `account_credit_control` (AGPL-3.0, its tests
//! ported in [`levels`] and the database tests), rebuilt in Rust.
//!
//! A bounded module that could become a crate: its own tables, routes,
//! permission module (`followup`) and background job; it reads invoices,
//! opening items, contacts and the open amounts, and the country pack for
//! the late-payment rules ([`interest`]). The pure parts (`levels`,
//! `interest`, `report`) need no database. It books nothing: an interest
//! invoice is a draft sales invoice made on request.

#[cfg(test)]
mod db_tests;
pub mod dto;
pub mod handler;
pub mod interest;
pub mod jobs;
pub mod levels;
pub mod model;
pub mod report;
pub mod repository;
pub mod routes;

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::handler::overview,
    crate::handler::count,
    crate::handler::customer,
    crate::handler::send,
    crate::handler::preview,
    crate::handler::pdf,
    crate::handler::postpone,
    crate::handler::exclude,
    crate::handler::note,
    crate::handler::block,
    crate::handler::interest_invoice,
    crate::handler::levels,
    crate::handler::save_levels,
    crate::handler::get_settings,
    crate::handler::save_settings,
    crate::handler::overview_csv,
))]
pub struct ApiDoc;

/// The install step of the module (ADR 0017): the tables and the default
/// levels come with the migrations for every company; activating makes
/// sure the settings row is there again.
pub fn install(
    conn: &mut sqlx::PgConnection,
) -> futures_util::future::BoxFuture<'_, obvia::common::error::RepositoryResult<()>> {
    Box::pin(async move {
        sqlx::query("INSERT INTO followup_settings (id) VALUES (true) ON CONFLICT DO NOTHING")
            .execute(conn)
            .await?;
        Ok(())
    })
}
