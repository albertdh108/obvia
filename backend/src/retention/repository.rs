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

//! What a company's database holds that the law keeps.

use super::Facts;
use crate::common::error::RepositoryResult;
use async_trait::async_trait;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::PgPool;

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait RetentionRepository: Send + Sync {
    /// The country, the latest fiscal year with a posted entry and the
    /// latest final document.
    async fn facts(&self) -> RepositoryResult<Facts>;
}

#[async_trait]
impl RetentionRepository for PgPool {
    async fn facts(&self) -> RepositoryResult<Facts> {
        let mut conn = self.acquire().await?;
        let country = crate::countries::company_country(&mut conn).await?;
        let (last_books_year_end, last_document_date) = sqlx::query_as(
            "SELECT
                 (SELECT max(y.end_date) FROM accounting_fiscal_years y
                  WHERE EXISTS (SELECT 1 FROM accounting_entries e
                                WHERE e.fiscal_year_id = y.id AND e.status = 'posted')),
                 greatest(
                     (SELECT max(invoice_date) FROM invoices WHERE status = 'final'),
                     (SELECT max(invoice_date) FROM purchase_invoices WHERE status = 'final'))",
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(Facts {
            country,
            last_books_year_end,
            last_document_date,
        })
    }
}
