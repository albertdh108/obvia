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

use crate::common::dto::PaginatorMeta;
use crate::common::error::{RepositoryError, RepositoryResult};
use crate::common::model::SelectOption;
use crate::common::query_parser::ResourceQuery;
use crate::tenant::fiscal_years::dto::user_input::FiscalYearUserInput;
use crate::tenant::fiscal_years::model::{FiscalYear, FiscalYearResolved};
use crate::tenant::fiscal_years::types::fiscal_year::{FiscalYearFilterBy, FiscalYearOrderBy};
use async_trait::async_trait;
use chrono::NaiveDate;
#[cfg(test)]
use mockall::automock;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

#[cfg_attr(test, automock)]
#[async_trait]
pub trait FiscalYearsRepository: Send + Sync {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<FiscalYear>;
    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<FiscalYearResolved>;
    async fn get_paged(
        &self,
        query_params: &ResourceQuery<FiscalYearOrderBy, FiscalYearFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<FiscalYearResolved>)>;
    async fn get_select_list_items(&self) -> RepositoryResult<Vec<SelectOption>>;
    /// The fiscal year that contains `date`, open or closed.
    async fn find_containing(&self, date: NaiveDate) -> RepositoryResult<Option<FiscalYear>>;
    /// Whether another fiscal year overlaps the period.
    async fn overlaps(
        &self,
        start: NaiveDate,
        end: NaiveDate,
        except: Option<Uuid>,
    ) -> RepositoryResult<bool>;
    async fn has_entries(&self, id: Uuid) -> RepositoryResult<bool>;
    async fn has_drafts(&self, id: Uuid) -> RepositoryResult<bool>;
    async fn has_posted_entries(&self, id: Uuid) -> RepositoryResult<bool>;
    async fn insert(&self, input: FiscalYearUserInput, sub: Uuid) -> RepositoryResult<FiscalYear>;
    async fn update(&self, input: FiscalYearUserInput) -> RepositoryResult<FiscalYear>;
    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()>;
    async fn close(&self, id: Uuid, sub: Uuid) -> RepositoryResult<FiscalYear>;
}

const RESOLVED_COLUMNS: &str = r#"
    accounting_fiscal_years.id as id,
    accounting_fiscal_years.name as name,
    accounting_fiscal_years.start_date as start_date,
    accounting_fiscal_years.end_date as end_date,
    accounting_fiscal_years.status as status,
    accounting_fiscal_years.closed_at as closed_at,
    closer.last_name || ' ' || closer.first_name as closed_by,
    accounting_fiscal_years.created_by_id as created_by_id,
    coalesce(creator.last_name || ' ' || creator.first_name, '') as created_by,
    accounting_fiscal_years.created_at as created_at,
    accounting_fiscal_years.updated_at as updated_at
"#;

const RESOLVED_FROM: &str = r#"
    FROM accounting_fiscal_years
    LEFT JOIN users creator ON accounting_fiscal_years.created_by_id = creator.id
    LEFT JOIN users closer ON accounting_fiscal_years.closed_by_id = closer.id
"#;

/// Locks the fiscal year row before closing it or changing its dates. Entry
/// writes read the year FOR SHARE, so they wait for this change (and this
/// change waits for them) and always see the year as it is.
async fn lock_year(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<()> {
    sqlx::query("SELECT id FROM accounting_fiscal_years WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[async_trait]
impl FiscalYearsRepository for PgPool {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<FiscalYear> {
        Ok(
            sqlx::query_as::<_, FiscalYear>("SELECT * FROM accounting_fiscal_years WHERE id = $1")
                .bind(id)
                .fetch_one(self)
                .await?,
        )
    }

    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<FiscalYearResolved> {
        Ok(
            sqlx::query_as::<_, FiscalYearResolved>(AssertSqlSafe(format!(
                "SELECT {RESOLVED_COLUMNS} {RESOLVED_FROM} WHERE accounting_fiscal_years.id = $1"
            )))
            .bind(id)
            .fetch_one(self)
            .await?,
        )
    }

    async fn get_paged(
        &self,
        query_params: &ResourceQuery<FiscalYearOrderBy, FiscalYearFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<FiscalYearResolved>)> {
        // Security: filter_by and order_by are value objects with a fixed set
        // of column names; the filter value and paging are bound.
        let filter = match query_params.filtering().filter_by() {
            Some(filter_by) => format!(
                "WHERE ($1::TEXT IS NULL OR accounting_fiscal_years.{filter_by}::TEXT ILIKE '%' || $1 || '%')"
            ),
            None => "WHERE $1::TEXT IS NULL OR TRUE".to_string(),
        };
        let order = match (
            query_params.ordering().order_by(),
            query_params.ordering().order(),
        ) {
            (Some(order_by), Some(order)) => format!(
                "ORDER BY accounting_fiscal_years.{order_by} {order}, accounting_fiscal_years.start_date DESC"
            ),
            _ => "ORDER BY accounting_fiscal_years.start_date DESC".to_string(),
        };
        let value = query_params.filtering().value_unchecked();
        let total: (i64,) = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM accounting_fiscal_years {filter}"
        )))
        .bind(value)
        .fetch_one(self)
        .await?;
        let limit = i32::try_from(query_params.paging().limit().unwrap_or(25))?;
        let rows = sqlx::query_as::<_, FiscalYearResolved>(AssertSqlSafe(format!(
            "SELECT {RESOLVED_COLUMNS} {RESOLVED_FROM} {filter} {order} LIMIT $2 OFFSET $3"
        )))
        .bind(value)
        .bind(limit)
        .bind(i32::try_from(query_params.paging().offset().unwrap_or(0))?)
        .fetch_all(self)
        .await?;
        Ok((
            PaginatorMeta {
                page: query_params.paging().page().unwrap_or(1).try_into()?,
                limit,
                total: total.0,
            },
            rows,
        ))
    }

    async fn get_select_list_items(&self) -> RepositoryResult<Vec<SelectOption>> {
        Ok(sqlx::query_as::<_, SelectOption>(
            "SELECT id::VARCHAR as value, name as title FROM accounting_fiscal_years
             ORDER BY start_date DESC",
        )
        .fetch_all(self)
        .await?)
    }

    async fn find_containing(&self, date: NaiveDate) -> RepositoryResult<Option<FiscalYear>> {
        Ok(sqlx::query_as::<_, FiscalYear>(
            "SELECT * FROM accounting_fiscal_years WHERE start_date <= $1 AND $1 <= end_date",
        )
        .bind(date)
        .fetch_optional(self)
        .await?)
    }

    async fn overlaps(
        &self,
        start: NaiveDate,
        end: NaiveDate,
        except: Option<Uuid>,
    ) -> RepositoryResult<bool> {
        let overlaps: (bool,) = sqlx::query_as(
            "SELECT EXISTS (
                SELECT 1 FROM accounting_fiscal_years
                WHERE daterange(start_date, end_date, '[]') && daterange($1, $2, '[]')
                  AND ($3::UUID IS NULL OR id <> $3))",
        )
        .bind(start)
        .bind(end)
        .bind(except)
        .fetch_one(self)
        .await?;
        Ok(overlaps.0)
    }

    async fn has_entries(&self, id: Uuid) -> RepositoryResult<bool> {
        let found: (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM accounting_entries WHERE fiscal_year_id = $1)",
        )
        .bind(id)
        .fetch_one(self)
        .await?;
        Ok(found.0)
    }

    async fn has_drafts(&self, id: Uuid) -> RepositoryResult<bool> {
        let found: (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM accounting_entries
                            WHERE fiscal_year_id = $1 AND status = 'draft')",
        )
        .bind(id)
        .fetch_one(self)
        .await?;
        Ok(found.0)
    }

    async fn has_posted_entries(&self, id: Uuid) -> RepositoryResult<bool> {
        let found: (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM accounting_entries
                            WHERE fiscal_year_id = $1 AND status = 'posted')",
        )
        .bind(id)
        .fetch_one(self)
        .await?;
        Ok(found.0)
    }

    async fn insert(&self, input: FiscalYearUserInput, sub: Uuid) -> RepositoryResult<FiscalYear> {
        Ok(sqlx::query_as::<_, FiscalYear>(
            "INSERT INTO accounting_fiscal_years (name, start_date, end_date, created_by_id)
             VALUES ($1, $2, $3, $4) RETURNING *",
        )
        .bind(input.name.as_str()?)
        .bind(input.start_date)
        .bind(input.end_date)
        .bind(sub)
        .fetch_one(self)
        .await?)
    }

    async fn update(&self, input: FiscalYearUserInput) -> RepositoryResult<FiscalYear> {
        let id = input
            .id
            .as_uuid()
            .ok_or_else(|| RepositoryError::InvalidInput("id".to_string()))?;
        let mut tx = self.begin().await?;
        lock_year(&mut tx, id).await?;
        let year = sqlx::query_as::<_, FiscalYear>(
            "UPDATE accounting_fiscal_years SET name = $1, start_date = $2, end_date = $3
             WHERE id = $4 RETURNING *",
        )
        .bind(input.name.as_str()?)
        .bind(input.start_date)
        .bind(input.end_date)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(year)
    }

    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()> {
        let result = sqlx::query("DELETE FROM accounting_fiscal_years WHERE id = $1")
            .bind(id)
            .execute(self)
            .await?;
        if result.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound.into());
        }
        Ok(())
    }

    async fn close(&self, id: Uuid, sub: Uuid) -> RepositoryResult<FiscalYear> {
        let mut tx = self.begin().await?;
        lock_year(&mut tx, id).await?;
        let year = sqlx::query_as::<_, FiscalYear>(
            "UPDATE accounting_fiscal_years
             SET status = 'closed', closed_at = now(), closed_by_id = $2
             WHERE id = $1 AND status = 'open' RETURNING *",
        )
        .bind(id)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(year)
    }
}
