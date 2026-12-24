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

//! Supplier payments and batch payments with a SEPA credit transfer file
//! (docs/payments.md). The flow and names follow Odoo: "Pay" on bills
//! registers payments (in process), a batch payment groups SEPA payments
//! of one bank journal and is validated, which makes the pain.001 file;
//! the bill is paid when the bank statement line is reconciled. Obvia adds
//! the approval of a batch by another user (company setting, on by
//! default) and keeps the trusted bank account rule of Odoo. Nothing is
//! booked before the bank statement.
//!
//! A bounded module: its own tables, routes and permission module
//! (`payments`); it reads purchase invoices, open items, contacts,
//! journals and bank lines, and the bank statements call [`matching`].
//! The pure parts (`sepa`, `pain001`) need no database.

#[cfg(test)]
mod db_tests;
pub mod dto;
pub mod handler;
pub mod matching;
pub mod model;
pub mod pain001;
pub mod repository;
pub mod routes;
pub mod sepa;

/// The operations of this crate in the API document; the application
/// merges it into the document of the core (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::handler::payables,
    crate::handler::register,
    crate::handler::list,
    crate::handler::get,
    crate::handler::update,
    crate::handler::cancel,
    crate::handler::vendor,
    crate::handler::trust,
    crate::handler::method,
    crate::handler::get_settings,
    crate::handler::save_settings,
    crate::handler::batch_list,
    crate::handler::batch_get,
    crate::handler::batch_create,
    crate::handler::batch_update,
    crate::handler::batch_cancel,
    crate::handler::batch_submit,
    crate::handler::batch_validate,
    crate::handler::batch_to_approve,
    crate::handler::batch_open_bank_lines,
    crate::handler::batch_reconcile,
    crate::handler::batch_approve,
    crate::handler::batch_xml,
))]
pub struct ApiDoc;

/// The module of this crate (ADR 0017).
pub const MODULE: &str = "payments";

/// Whether payments is effective for the company of `conn` (ADR 0017):
/// every entry of the bank matching checks it, as the routes do.
async fn active(conn: &mut sqlx::PgConnection) -> obvia::common::error::RepositoryResult<bool> {
    Ok(!obvia::modules::repository::inactive(&mut *conn)
        .await?
        .iter()
        .any(|m| m == MODULE))
}

/// The bank matching the core calls through its hook (ADR 0017).
struct Matching;

#[async_trait::async_trait]
impl obvia::modules::hooks::BankMatching for Matching {
    async fn suggestions(
        &self,
        conn: &mut sqlx::PgConnection,
        line: &obvia::tenant::bank_statements::model::BankLineView,
    ) -> obvia::common::error::RepositoryResult<
        Vec<obvia::tenant::bank_statements::model::Suggestion>,
    > {
        // ADR 0017: no payment proposals where payments is not active.
        if !active(conn).await? {
            return Ok(Vec::new());
        }
        matching::suggestions(conn, line).await
    }
    async fn auto_reconcile(
        &self,
        conn: &mut sqlx::PgConnection,
        line_id: uuid::Uuid,
        suggestion: &obvia::tenant::bank_statements::model::Suggestion,
        sub: uuid::Uuid,
    ) -> obvia::common::error::RepositoryResult<bool> {
        if !active(conn).await? {
            return Ok(false);
        }
        matching::auto_reconcile(conn, line_id, suggestion, sub).await
    }
    async fn accept(
        &self,
        conn: &mut sqlx::PgConnection,
        line_id: uuid::Uuid,
        suggestion: &obvia::tenant::bank_statements::model::Suggestion,
        auto: bool,
        sub: uuid::Uuid,
    ) -> Result<uuid::Uuid, obvia::tenant::accounting_error::AccountingServiceError> {
        if !active(conn).await? {
            return Err(
                obvia::tenant::accounting_error::AccountingServiceError::Rule(
                    obvia::modules::MODULE_INACTIVE,
                ),
            );
        }
        matching::accept(conn, line_id, suggestion, auto, sub).await
    }
    async fn sync(
        &self,
        conn: &mut sqlx::PgConnection,
        actor: Option<uuid::Uuid>,
    ) -> obvia::common::error::RepositoryResult<()> {
        if !active(conn).await? {
            return Ok(());
        }
        matching::sync(conn, actor).await
    }
}

/// Registers the hooks of payments in the core; the application calls it
/// at start, the database tests before they use the bank statements.
pub fn register_hooks() {
    obvia::modules::register_built(&[MODULE]);
    obvia::modules::hooks::register_bank_matching(Box::new(Matching));
}
