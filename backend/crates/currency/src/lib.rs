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

//! Foreign currencies (docs/currency.md, backlog 13): the currencies a
//! company uses besides its own, the rate table (typed, or the reference
//! rates of the ECB fetched every working day) and the accounts of
//! exchange differences. The core keeps the currency, rate and company
//! amounts on documents and entry lines (`obvia::tenant::document_currency`)
//! and asks this crate through the `CurrencyRates` hook; without the crate
//! or with the module off, everything is in company currency.
//!
//! Odoo 18 is the functional reference: `res.currency`, `res.currency.rate`,
//! the automatic currency rates and the exchange difference journal.

#[cfg(test)]
mod db_tests;
pub mod ecb;
pub mod handler;
pub mod hook;
pub mod jobs;
pub mod model;
pub mod repository;
pub mod routes;

/// The key of the module in `company_modules` and the catalogue.
pub const MODULE: &str = "currency";

/// Marks the module as built, registers its hook and its activation step.
pub fn register_hooks() {
    obvia::modules::register_built(&[MODULE]);
    obvia::modules::hooks::register_currency_rates(Box::new(hook::Rates));
    obvia::modules::register_install(MODULE, install);
}

/// The activation step: the settings row, with the rate source of the
/// country pack and its gain and loss accounts when the chart has them
/// (only where none is set).
pub fn install(
    conn: &mut sqlx::PgConnection,
) -> futures_util::future::BoxFuture<'_, obvia::common::error::RepositoryResult<()>> {
    Box::pin(async move {
        sqlx::query("INSERT INTO currency_settings (id) VALUES (true) ON CONFLICT DO NOTHING")
            .execute(&mut *conn)
            .await?;
        let pack = obvia::countries::pack_for(conn).await?;
        let Some(rules) = pack.currency_rules() else {
            return Ok(());
        };
        let (gain, loss) = match &rules.accounts {
            Some(codes) => {
                let find = |code: String| {
                    sqlx::query_scalar::<_, uuid::Uuid>(
                        "SELECT id FROM accounting_accounts
                         WHERE code = $1 AND is_active AND allows_posting",
                    )
                    .bind(code)
                };
                let gain = find(codes.gain.clone()).fetch_optional(&mut *conn).await?;
                let loss = find(codes.loss.clone()).fetch_optional(&mut *conn).await?;
                (gain, loss)
            }
            None => (None, None),
        };
        sqlx::query(
            "UPDATE currency_settings
             SET gain_account_id = coalesce(gain_account_id, $1),
                 loss_account_id = coalesce(loss_account_id, $2),
                 rate_source = CASE WHEN last_fetch_at IS NULL AND rate_source = 'manual'
                                    THEN $3 ELSE rate_source END",
        )
        .bind(gain)
        .bind(loss)
        .bind(&rules.rate_source)
        .execute(&mut *conn)
        .await?;
        Ok(())
    })
}

/// The operations of this crate in the API document (ADR 0017).
#[derive(utoipa::OpenApi)]
#[openapi(paths(
    crate::handler::list,
    crate::handler::activate,
    crate::handler::deactivate,
    crate::handler::rates,
    crate::handler::save_rate,
    crate::handler::delete_rate,
    crate::handler::rate_on,
    crate::handler::fetch,
    crate::handler::get_settings,
    crate::handler::save_settings,
))]
pub struct ApiDoc;
