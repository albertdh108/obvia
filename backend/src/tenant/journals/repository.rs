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
use crate::tenant::journals::dto::user_input::JournalUserInput;
use crate::tenant::journals::model::{Journal, JournalResolved, NewJournal};
use crate::tenant::journals::types::journal::{JournalFilterBy, JournalOrderBy};
use async_trait::async_trait;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait JournalsRepository: Send + Sync {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<Journal>;
    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<JournalResolved>;
    async fn get_paged(
        &self,
        query_params: &ResourceQuery<JournalOrderBy, JournalFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<JournalResolved>)>;
    async fn get_select_list_items(&self) -> RepositoryResult<Vec<SelectOption>>;
    async fn has_entries(&self, id: Uuid) -> RepositoryResult<bool>;
    async fn has_posted_entries(&self, id: Uuid) -> RepositoryResult<bool>;
    async fn insert(&self, input: JournalUserInput, sub: Uuid) -> RepositoryResult<Journal>;
    async fn update(&self, input: JournalUserInput) -> RepositoryResult<Journal>;
    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()>;
    /// Adds each journal whose type has no journal yet and whose code is
    /// free; returns how many were added.
    async fn insert_defaults(&self, journals: Vec<NewJournal>, sub: Uuid) -> RepositoryResult<u64>;
}

const RESOLVED_COLUMNS: &str = r#"
    accounting_journals.id as id,
    accounting_journals.code as code,
    accounting_journals.name as name,
    accounting_journals.journal_type as journal_type,
    accounting_journals.account_id as account_id,
    accounting_accounts.code as account_code,
    accounting_accounts.name as account_name,
    accounting_journals.iban as iban,
    accounting_journals.is_active as is_active,
    accounting_journals.created_by_id as created_by_id,
    coalesce(users.last_name || ' ' || users.first_name, '') as created_by,
    accounting_journals.created_at as created_at,
    accounting_journals.updated_at as updated_at
"#;

const RESOLVED_FROM: &str = r#"
    FROM accounting_journals
    LEFT JOIN accounting_accounts ON accounting_journals.account_id = accounting_accounts.id
    LEFT JOIN users ON accounting_journals.created_by_id = users.id
"#;

#[async_trait]
impl JournalsRepository for PgPool {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<Journal> {
        Ok(
            sqlx::query_as::<_, Journal>("SELECT * FROM accounting_journals WHERE id = $1")
                .bind(id)
                .fetch_one(self)
                .await?,
        )
    }

    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<JournalResolved> {
        Ok(sqlx::query_as::<_, JournalResolved>(AssertSqlSafe(format!(
            "SELECT {RESOLVED_COLUMNS} {RESOLVED_FROM} WHERE accounting_journals.id = $1"
        )))
        .bind(id)
        .fetch_one(self)
        .await?)
    }

    async fn get_paged(
        &self,
        query_params: &ResourceQuery<JournalOrderBy, JournalFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<JournalResolved>)> {
        // Security: filter_by and order_by are value objects with a fixed set
        // of column names; the filter value and paging are bound.
        let filter = match query_params.filtering().filter_by() {
            Some(filter_by) => format!(
                "WHERE ($1::TEXT IS NULL OR accounting_journals.{filter_by}::TEXT ILIKE '%' || $1 || '%')"
            ),
            None => "WHERE $1::TEXT IS NULL OR TRUE".to_string(),
        };
        let order = match (
            query_params.ordering().order_by(),
            query_params.ordering().order(),
        ) {
            (Some(order_by), Some(order)) => {
                format!("ORDER BY accounting_journals.{order_by} {order}, accounting_journals.code")
            }
            _ => "ORDER BY accounting_journals.code".to_string(),
        };
        let value = query_params.filtering().value_unchecked();
        let total: (i64,) = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM accounting_journals {filter}"
        )))
        .bind(value)
        .fetch_one(self)
        .await?;
        let limit = i32::try_from(query_params.paging().limit().unwrap_or(25))?;
        let rows = sqlx::query_as::<_, JournalResolved>(AssertSqlSafe(format!(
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
            "SELECT id::VARCHAR as value, code || ' ' || name as title
             FROM accounting_journals WHERE is_active ORDER BY code",
        )
        .fetch_all(self)
        .await?)
    }

    async fn has_entries(&self, id: Uuid) -> RepositoryResult<bool> {
        let found: (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM accounting_entries WHERE journal_id = $1)",
        )
        .bind(id)
        .fetch_one(self)
        .await?;
        Ok(found.0)
    }

    async fn has_posted_entries(&self, id: Uuid) -> RepositoryResult<bool> {
        let found: (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM accounting_entries
                            WHERE journal_id = $1 AND status = 'posted')",
        )
        .bind(id)
        .fetch_one(self)
        .await?;
        Ok(found.0)
    }

    async fn insert(&self, input: JournalUserInput, sub: Uuid) -> RepositoryResult<Journal> {
        Ok(sqlx::query_as::<_, Journal>(
            "INSERT INTO accounting_journals (code, name, journal_type, account_id, is_active, created_by_id, iban)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING *",
        )
        .bind(input.code.as_str()?)
        .bind(input.name.as_str()?)
        .bind(input.journal_type.as_str()?)
        .bind(input.account_id.as_uuid())
        .bind(input.is_active)
        .bind(sub)
        .bind(&input.iban)
        .fetch_one(self)
        .await?)
    }

    async fn update(&self, input: JournalUserInput) -> RepositoryResult<Journal> {
        let id = input
            .id
            .as_uuid()
            .ok_or_else(|| RepositoryError::InvalidInput("id".to_string()))?;
        Ok(sqlx::query_as::<_, Journal>(
            "UPDATE accounting_journals
             SET code = $1, name = $2, journal_type = $3, account_id = $4, is_active = $5,
                 iban = $7
             WHERE id = $6 RETURNING *",
        )
        .bind(input.code.as_str()?)
        .bind(input.name.as_str()?)
        .bind(input.journal_type.as_str()?)
        .bind(input.account_id.as_uuid())
        .bind(input.is_active)
        .bind(id)
        .bind(&input.iban)
        .fetch_one(self)
        .await?)
    }

    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()> {
        let result = sqlx::query("DELETE FROM accounting_journals WHERE id = $1")
            .bind(id)
            .execute(self)
            .await?;
        if result.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound.into());
        }
        Ok(())
    }

    async fn insert_defaults(&self, journals: Vec<NewJournal>, sub: Uuid) -> RepositoryResult<u64> {
        let mut tx = self.begin().await?;
        let added = insert_default_journals(&mut tx, journals, sub).await?;
        tx.commit().await?;
        Ok(added)
    }
}

/// Add the journals whose type is missing and make them the year-end
/// defaults; in the caller's transaction (also onboarding).
pub async fn insert_default_journals(
    conn: &mut sqlx::PgConnection,
    journals: Vec<NewJournal>,
    sub: Uuid,
) -> RepositoryResult<u64> {
    let codes: Vec<String> = journals.iter().map(|j| j.code.clone()).collect();
    let names: Vec<String> = journals.iter().map(|j| j.name.clone()).collect();
    let types: Vec<String> = journals.iter().map(|j| j.journal_type.clone()).collect();
    let result = sqlx::query(
        "INSERT INTO accounting_journals (code, name, journal_type, created_by_id)
             SELECT t.code, t.name, t.journal_type, $4
             FROM UNNEST($1::TEXT[], $2::TEXT[], $3::TEXT[]) AS t(code, name, journal_type)
             WHERE NOT EXISTS (
                 SELECT 1 FROM accounting_journals j WHERE j.journal_type = t.journal_type)
             ON CONFLICT (code) DO NOTHING",
    )
    .bind(codes)
    .bind(names)
    .bind(types)
    .bind(sub)
    .execute(&mut *conn)
    .await?;
    // The year-end closing uses the miscellaneous and opening journals
    // by default (still changeable).
    sqlx::query(
        "UPDATE invoicing_settings SET
                 closing_journal_id = coalesce(closing_journal_id,
                     (SELECT id FROM accounting_journals WHERE journal_type = 'miscellaneous'
                      AND is_active ORDER BY created_at, code LIMIT 1)),
                 opening_journal_id = coalesce(opening_journal_id,
                     (SELECT id FROM accounting_journals WHERE journal_type = 'opening'
                      AND is_active ORDER BY created_at, code LIMIT 1))",
    )
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected())
}
