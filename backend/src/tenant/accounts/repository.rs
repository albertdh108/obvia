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
use crate::tenant::accounts::dto::user_input::AccountUserInput;
use crate::tenant::accounts::model::{Account, AccountResolved};
use crate::tenant::accounts::template::NewAccount;
use crate::tenant::accounts::types::account::{AccountFilterBy, AccountOrderBy};
use async_trait::async_trait;
#[cfg(test)]
use mockall::automock;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

#[cfg_attr(test, automock)]
#[async_trait]
pub trait AccountsRepository: Send + Sync {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<Account>;
    async fn get_by_ids(&self, ids: Vec<Uuid>) -> RepositoryResult<Vec<Account>>;
    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<AccountResolved>;
    async fn get_paged(
        &self,
        query_params: &ResourceQuery<AccountOrderBy, AccountFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<AccountResolved>)>;
    async fn get_select_list_items(&self) -> RepositoryResult<Vec<SelectOption>>;
    async fn insert(&self, input: AccountUserInput, sub: Uuid) -> RepositoryResult<Account>;
    async fn update(&self, input: AccountUserInput) -> RepositoryResult<Account>;
    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()>;
    /// Whether the account is used on an entry line or by a journal.
    async fn is_used(&self, id: Uuid) -> RepositoryResult<bool>;
    /// Adds the accounts whose code does not exist yet; returns how many.
    async fn insert_missing(&self, accounts: Vec<NewAccount>, sub: Uuid) -> RepositoryResult<u64>;
}

const RESOLVED_COLUMNS: &str = r#"
    accounting_accounts.id as id,
    accounting_accounts.code as code,
    accounting_accounts.name as name,
    accounting_accounts.allows_posting as allows_posting,
    accounting_accounts.is_active as is_active,
    accounting_accounts.fiche_28150_box as fiche_28150_box,
    accounting_accounts.created_by_id as created_by_id,
    coalesce(users.last_name || ' ' || users.first_name, '') as created_by,
    accounting_accounts.created_at as created_at,
    accounting_accounts.updated_at as updated_at
"#;

#[async_trait]
impl AccountsRepository for PgPool {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<Account> {
        Ok(
            sqlx::query_as::<_, Account>("SELECT * FROM accounting_accounts WHERE id = $1")
                .bind(id)
                .fetch_one(self)
                .await?,
        )
    }

    async fn get_by_ids(&self, ids: Vec<Uuid>) -> RepositoryResult<Vec<Account>> {
        Ok(
            sqlx::query_as::<_, Account>("SELECT * FROM accounting_accounts WHERE id = ANY($1)")
                .bind(ids)
                .fetch_all(self)
                .await?,
        )
    }

    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<AccountResolved> {
        Ok(sqlx::query_as::<_, AccountResolved>(AssertSqlSafe(format!(
            "SELECT {RESOLVED_COLUMNS} FROM accounting_accounts
             LEFT JOIN users ON accounting_accounts.created_by_id = users.id
             WHERE accounting_accounts.id = $1"
        )))
        .bind(id)
        .fetch_one(self)
        .await?)
    }

    async fn get_paged(
        &self,
        query_params: &ResourceQuery<AccountOrderBy, AccountFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<AccountResolved>)> {
        // Security: filter_by and order_by are value objects with a fixed set
        // of column names; the filter value and paging are bound.
        let filter = match query_params.filtering().filter_by() {
            Some(filter_by) => format!(
                "WHERE ($1::TEXT IS NULL OR accounting_accounts.{filter_by}::TEXT ILIKE '%' || $1 || '%')"
            ),
            None => "WHERE $1::TEXT IS NULL OR TRUE".to_string(),
        };
        let order = match (
            query_params.ordering().order_by(),
            query_params.ordering().order(),
        ) {
            (Some(order_by), Some(order)) => {
                format!("ORDER BY accounting_accounts.{order_by} {order}, accounting_accounts.code")
            }
            _ => "ORDER BY accounting_accounts.code".to_string(),
        };
        let value = query_params.filtering().value_unchecked();
        let total: (i64,) = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM accounting_accounts {filter}"
        )))
        .bind(value)
        .fetch_one(self)
        .await?;
        let limit = i32::try_from(query_params.paging().limit().unwrap_or(25))?;
        let rows = sqlx::query_as::<_, AccountResolved>(AssertSqlSafe(format!(
            "SELECT {RESOLVED_COLUMNS} FROM accounting_accounts
             LEFT JOIN users ON accounting_accounts.created_by_id = users.id
             {filter} {order} LIMIT $2 OFFSET $3"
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
             FROM accounting_accounts
             WHERE is_active AND allows_posting
             ORDER BY code",
        )
        .fetch_all(self)
        .await?)
    }

    async fn insert(&self, input: AccountUserInput, sub: Uuid) -> RepositoryResult<Account> {
        Ok(sqlx::query_as::<_, Account>(
            "INSERT INTO accounting_accounts
                 (code, name, allows_posting, is_active, fiche_28150_box, created_by_id)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING *",
        )
        .bind(input.code.as_str()?)
        .bind(input.name.as_str()?)
        .bind(input.allows_posting)
        .bind(input.is_active)
        .bind(&input.fiche_28150_box)
        .bind(sub)
        .fetch_one(self)
        .await?)
    }

    async fn update(&self, input: AccountUserInput) -> RepositoryResult<Account> {
        let id = input
            .id
            .as_uuid()
            .ok_or_else(|| RepositoryError::InvalidInput("id".to_string()))?;
        Ok(sqlx::query_as::<_, Account>(
            "UPDATE accounting_accounts
             SET code = $1, name = $2, allows_posting = $3, is_active = $4,
                 fiche_28150_box = $5
             WHERE id = $6 RETURNING *",
        )
        .bind(input.code.as_str()?)
        .bind(input.name.as_str()?)
        .bind(input.allows_posting)
        .bind(input.is_active)
        .bind(&input.fiche_28150_box)
        .bind(id)
        .fetch_one(self)
        .await?)
    }

    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()> {
        let result = sqlx::query("DELETE FROM accounting_accounts WHERE id = $1")
            .bind(id)
            .execute(self)
            .await?;
        if result.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound.into());
        }
        Ok(())
    }

    async fn is_used(&self, id: Uuid) -> RepositoryResult<bool> {
        let used: (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM accounting_entry_lines WHERE account_id = $1)
                 OR EXISTS (SELECT 1 FROM accounting_journals WHERE account_id = $1)",
        )
        .bind(id)
        .fetch_one(self)
        .await?;
        Ok(used.0)
    }

    async fn insert_missing(&self, accounts: Vec<NewAccount>, sub: Uuid) -> RepositoryResult<u64> {
        let mut tx = self.begin().await?;
        let added = insert_missing_accounts(&mut tx, accounts, sub).await?;
        tx.commit().await?;
        Ok(added)
    }
}

/// Add the accounts whose code is missing, and fill the settings that the
/// Belgian chart provides; in the caller's transaction (also onboarding).
pub async fn insert_missing_accounts(
    conn: &mut sqlx::PgConnection,
    accounts: Vec<NewAccount>,
    sub: Uuid,
) -> RepositoryResult<u64> {
    let codes: Vec<String> = accounts.iter().map(|a| a.code.clone()).collect();
    let names: Vec<String> = accounts.iter().map(|a| a.name.clone()).collect();
    let posting: Vec<bool> = accounts.iter().map(|a| a.allows_posting).collect();
    let result = sqlx::query(
        "INSERT INTO accounting_accounts (code, name, allows_posting, created_by_id)
             SELECT code, name, allows_posting, $4
             FROM UNNEST($1::TEXT[], $2::TEXT[], $3::BOOLEAN[]) AS t(code, name, allows_posting)
             ON CONFLICT (code) DO NOTHING",
    )
    .bind(codes)
    .bind(names)
    .bind(posting)
    .bind(sub)
    .execute(&mut *conn)
    .await?;
    // The VAT current accounts of the Belgian chart become the default
    // settlement accounts of the VAT return, and the equity and payable
    // accounts the defaults of the year-end closing (still changeable).
    sqlx::query(
            "UPDATE invoicing_settings SET
                 vat_settlement_recoverable_account_id = coalesce(vat_settlement_recoverable_account_id,
                     (SELECT id FROM accounting_accounts
                      WHERE code = '4112' AND allows_posting AND is_active)),
                 vat_settlement_payable_account_id = coalesce(vat_settlement_payable_account_id,
                     (SELECT id FROM accounting_accounts
                      WHERE code = '4512' AND allows_posting AND is_active)),
                 carried_forward_account_id = coalesce(carried_forward_account_id,
                     (SELECT id FROM accounting_accounts
                      WHERE code = '14' AND allows_posting AND is_active)),
                 legal_reserve_account_id = coalesce(legal_reserve_account_id,
                     (SELECT id FROM accounting_accounts
                      WHERE code = '130' AND allows_posting AND is_active)),
                 other_reserves_account_id = coalesce(other_reserves_account_id,
                     (SELECT id FROM accounting_accounts
                      WHERE code = '133' AND allows_posting AND is_active)),
                 dividend_account_id = coalesce(dividend_account_id,
                     (SELECT id FROM accounting_accounts
                      WHERE code = '471' AND allows_posting AND is_active)),
                 directors_account_id = coalesce(directors_account_id,
                     (SELECT id FROM accounting_accounts
                      WHERE code = '472' AND allows_posting AND is_active)),
                 employees_account_id = coalesce(employees_account_id,
                     (SELECT id FROM accounting_accounts
                      WHERE code = '473' AND allows_posting AND is_active)),
                 other_beneficiaries_account_id = coalesce(other_beneficiaries_account_id,
                     (SELECT id FROM accounting_accounts
                      WHERE code = '473' AND allows_posting AND is_active))",
        )
        .execute(&mut *conn)
        .await?;
    Ok(result.rows_affected())
}
