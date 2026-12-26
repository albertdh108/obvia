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

//! The currency module in the core: the `CurrencyRates` hook (ADR 0019)
//! that documents and the bank ask for rates and exchange accounts.

use crate::repository;
use async_trait::async_trait;
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use obvia::common::error::{RepositoryError, RepositoryResult};
use obvia::modules::hooks::{CurrencyRates, ExchangeAccounts};
use obvia::tenant::accounting_error::AccountingServiceError as E;
use sqlx::PgConnection;

pub struct Rates;

fn repo_error(e: E) -> RepositoryError {
    match e {
        E::Repository(e) => e,
        other => RepositoryError::Custom(other.to_string()),
    }
}

#[async_trait]
impl CurrencyRates for Rates {
    async fn active(&self, conn: &mut PgConnection) -> RepositoryResult<bool> {
        Ok(obvia::modules::repository::company_states(conn)
            .await?
            .iter()
            .any(|s| s.id == crate::MODULE && s.effective))
    }

    async fn currency_active(&self, conn: &mut PgConnection, code: &str) -> RepositoryResult<bool> {
        let found: Option<bool> =
            sqlx::query_scalar("SELECT true FROM company_currencies WHERE currency_code = $1")
                .bind(code)
                .fetch_optional(&mut *conn)
                .await?;
        Ok(found.is_some())
    }

    async fn rate_on(
        &self,
        conn: &mut PgConnection,
        code: &str,
        on: NaiveDate,
    ) -> RepositoryResult<Option<(BigDecimal, NaiveDate)>> {
        repository::rate_on(conn, code, on)
            .await
            .map_err(repo_error)
    }

    async fn exchange_accounts(
        &self,
        conn: &mut PgConnection,
    ) -> RepositoryResult<Option<ExchangeAccounts>> {
        Ok(repository::exchange_accounts(conn)
            .await
            .map_err(repo_error)?
            .map(|(gain, loss)| ExchangeAccounts { gain, loss }))
    }
}
