/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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
use crate::tenant::taxes::dto::user_input::TaxUserInput;
use crate::tenant::taxes::model::{Tax, TaxResolved};
use crate::tenant::taxes::types::{TaxFilterBy, TaxOrderBy};
use async_trait::async_trait;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

/// The tax is on final documents whose VAT return grids are recorded.
pub const TAX_VAT_FACTS_FIXED: &str = "Az adókulcsot már végleges bizonylat használja: az ügylet fajtája és a kulcs nem módosítható; hozz létre új adókulcsot";

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait TaxesRepository: Send + Sync {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<Tax>;
    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<TaxResolved>;
    async fn get_select_list_items(&self) -> RepositoryResult<Vec<SelectOption>>;
    async fn get_paged(
        &self,
        query_params: &ResourceQuery<TaxOrderBy, TaxFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<TaxResolved>)>;
    async fn insert(&self, tax_user_input: &TaxUserInput, sub: Uuid) -> RepositoryResult<Tax>;
    async fn update(&self, tax_user_input: &TaxUserInput) -> RepositoryResult<Tax>;
    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()>;
}

#[async_trait]
impl TaxesRepository for PgPool {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<Tax> {
        Ok(sqlx::query_as::<_, Tax>(
            r#"
            SELECT * 
            FROM taxes
            WHERE taxes.deleted_at IS NULL
                AND taxes.id = $1
            "#,
        )
        .bind(id)
        .fetch_one(self)
        .await?)
    }
    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<TaxResolved> {
        Ok(sqlx::query_as::<_, TaxResolved>(
            r#"
            SELECT
                taxes.id as id,
                taxes.rate as rate,
                taxes.description as description,
                taxes.country_code as country_code,
                countries.name as country,
                taxes.tax_category as tax_category,
                taxes.is_rate_applicable as is_rate_applicable,
                taxes.legal_text as legal_text,
                taxes.reporting_code as reporting_code,
                taxes.account_id as account_id,
                taxes.supply_kind as supply_kind,
                taxes.is_default as is_default,
                taxes.status as status,
                taxes.created_by_id as created_by_id,
                users.last_name || ' ' || users.first_name as created_by,
                taxes.created_at as created_at,
                taxes.updated_at as updated_at,
                taxes.deleted_at as deleted_at
            FROM taxes
            LEFT JOIN users ON taxes.created_by_id = users.id
            LEFT JOIN countries ON taxes.country_code = countries.code
            WHERE taxes.deleted_at IS NULL
                AND taxes.id = $1
            "#,
        )
        .bind(id)
        .fetch_one(self)
        .await?)
    }
    async fn get_select_list_items(&self) -> RepositoryResult<Vec<SelectOption>> {
        Ok(sqlx::query_as::<_, SelectOption>(
            r#"
            SELECT
                taxes.id::VARCHAR as value,
                taxes.description as title
                FROM taxes
                WHERE deleted_at IS NULL
                ORDER BY taxes.description
                "#,
        )
        .fetch_all(self)
        .await?)
    }
    async fn get_paged(
        &self,
        query_params: &ResourceQuery<TaxOrderBy, TaxFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<TaxResolved>)> {
        let total: (i64,) = match (
            query_params.filtering().filter_by(), // Security: ValueObject
            query_params.filtering().value_unchecked(), // Security: bind
        ) {
            (Some(filter_by), Some(value_unchecked)) => {
                sqlx::query_as(AssertSqlSafe(format!(
                    r#"SELECT COUNT(*) FROM taxes
                    WHERE deleted_at IS NULL
                        AND ($1::TEXT IS NULL OR taxes.{filter_by}::TEXT ILIKE '%' || $1 || '%')"#,
                )))
                .bind(value_unchecked)
                .fetch_one(self)
                .await?
            }
            (_, _) => {
                sqlx::query_as("SELECT COUNT(*) FROM taxes WHERE deleted_at IS NULL")
                    .fetch_one(self)
                    .await?
            }
        };

        let order_by_clause = match (
            query_params.ordering().order_by(), // Security: ValueObject
            query_params.ordering().order(),    // Security: enum
        ) {
            (Some(order_by), Some(order)) => format!("ORDER BY taxes.{order_by} {order}"),
            (_, _) => "ORDER BY taxes.updated_at DESC".to_string(),
        };

        let limit = i32::try_from(query_params.paging().limit().unwrap_or(25))?;

        let taxes = match (
            query_params.filtering().filter_by(), // Security: ValueObject
            query_params.filtering().value_unchecked(), // Security: bind
        ) {
            (Some(filter_by), Some(value_unchecked)) => {
                let sql = format!(
                    r#"
                    SELECT
                        taxes.id as id,
                        taxes.rate as rate,
                        taxes.description as description,
                        taxes.country_code as country_code,
                        countries.name as country,
                        taxes.tax_category as tax_category,
                        taxes.is_rate_applicable as is_rate_applicable,
                        taxes.legal_text as legal_text,
                        taxes.reporting_code as reporting_code,
                taxes.account_id as account_id,
                taxes.supply_kind as supply_kind,
                        taxes.is_default as is_default,
                        taxes.status as status,
                        taxes.created_by_id as created_by_id,
                        users.last_name || ' ' || users.first_name as created_by,
                        taxes.created_at as created_at,
                        taxes.updated_at as updated_at,
                        taxes.deleted_at as deleted_at
                    FROM taxes
                    LEFT JOIN users ON taxes.created_by_id = users.id
                    LEFT JOIN countries ON taxes.country_code = countries.code
                    WHERE taxes.deleted_at IS NULL
                        AND ($1::TEXT IS NULL OR taxes.{filter_by}::TEXT ILIKE '%' || $1 || '%')
                    {order_by_clause}
                    LIMIT $2
                    OFFSET $3
                    "#
                );

                sqlx::query_as::<_, TaxResolved>(AssertSqlSafe(sql))
                    .bind(value_unchecked)
                    .bind(limit)
                    .bind(i32::try_from(query_params.paging().offset().unwrap_or(0))?)
                    .fetch_all(self)
                    .await?
            }
            (_, _) => {
                let sql = format!(
                    r#"
                    SELECT
                        taxes.id as id,
                        taxes.rate as rate,
                        taxes.description as description,
                        taxes.country_code as country_code,
                        countries.name as country,
                        taxes.tax_category as tax_category,
                        taxes.is_rate_applicable as is_rate_applicable,
                        taxes.legal_text as legal_text,
                        taxes.reporting_code as reporting_code,
                taxes.account_id as account_id,
                taxes.supply_kind as supply_kind,
                        taxes.is_default as is_default,
                        taxes.status as status,
                        taxes.created_by_id as created_by_id,
                        users.last_name || ' ' || users.first_name as created_by,
                        taxes.created_at as created_at,
                        taxes.updated_at as updated_at,
                        taxes.deleted_at as deleted_at
                    FROM taxes
                    LEFT JOIN users ON taxes.created_by_id = users.id
                    LEFT JOIN countries ON taxes.country_code = countries.code
                    WHERE taxes.deleted_at IS NULL
                    {order_by_clause}
                    LIMIT $1
                    OFFSET $2
                    "#
                );

                sqlx::query_as::<_, TaxResolved>(AssertSqlSafe(sql))
                    .bind(limit)
                    .bind(i32::try_from(query_params.paging().offset().unwrap_or(0))?)
                    .fetch_all(self)
                    .await?
            }
        };

        Ok((
            PaginatorMeta {
                page: query_params.paging().page().unwrap_or(1).try_into()?,
                limit,
                total: total.0,
            },
            taxes,
        ))
    }
    async fn insert(&self, tax_user_input: &TaxUserInput, sub: Uuid) -> RepositoryResult<Tax> {
        let rate = match &tax_user_input.rate {
            None => None,
            Some(v) => Some(v.as_decimal()?.clone()),
        };
        Ok(sqlx::query_as::<_, Tax>(
            "INSERT INTO taxes (
                rate,
                description,
                country_code,
                tax_category,
                is_rate_applicable,
                legal_text,
                reporting_code,
                is_default,
                status,
                created_by_id,
                account_id,
                supply_kind
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) RETURNING *",
        )
        .bind(rate)
        .bind(tax_user_input.description.as_str()?)
        .bind(tax_user_input.country_code.as_str()?)
        .bind(tax_user_input.tax_category.as_str()?)
        .bind(tax_user_input.is_rate_applicable)
        .bind(tax_user_input.legal_text.as_str())
        .bind(tax_user_input.reporting_code.as_str())
        .bind(tax_user_input.is_default)
        .bind(tax_user_input.status.as_str()?)
        .bind(sub)
        .bind(tax_user_input.account_id)
        .bind(&tax_user_input.supply_kind)
        .fetch_one(self)
        .await?)
    }

    async fn update(&self, tax_user_input: &TaxUserInput) -> RepositoryResult<Tax> {
        let id = tax_user_input
            .id
            .as_uuid()
            .ok_or_else(|| RepositoryError::InvalidInput("id".to_string()))?;
        let tax_rate = match &tax_user_input.rate {
            Some(v) => Some(v.as_decimal()?.clone()),
            None => None,
        };
        // The supply kind and the rate decide the VAT return grids: fixed
        // once a final document with recorded grids uses the tax, so the
        // return cannot drift from the books (the taxes_vat_facts_guard
        // trigger enforces the same).
        let fixed: Option<bool> = sqlx::query_scalar(
            "SELECT (supply_kind IS DISTINCT FROM $2 OR rate IS DISTINCT FROM $3::numeric
                     OR is_rate_applicable IS DISTINCT FROM $4)
                    AND tax_vat_facts_fixed(id)
             FROM taxes WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(id)
        .bind(&tax_user_input.supply_kind)
        .bind(&tax_rate)
        .bind(tax_user_input.is_rate_applicable)
        .fetch_optional(self)
        .await?;
        if fixed == Some(true) {
            return Err(RepositoryError::VatRule(TAX_VAT_FACTS_FIXED));
        }
        Ok(sqlx::query_as::<_, Tax>(
            r#"
            UPDATE taxes
            SET rate = $1,
                description = $2,
                country_code = $3,
                tax_category = $4,
                is_rate_applicable = $5,
                legal_text = $6,
                reporting_code = $7,
                is_default = $8,
                status = $9,
                account_id = $11,
                supply_kind = $12
            WHERE id = $10
                AND deleted_at IS NULL
            RETURNING *
            "#,
        )
        .bind(tax_rate)
        .bind(tax_user_input.description.as_str()?)
        .bind(tax_user_input.country_code.as_str()?)
        .bind(tax_user_input.tax_category.as_str()?)
        .bind(tax_user_input.is_rate_applicable)
        .bind(tax_user_input.legal_text.as_str())
        .bind(tax_user_input.reporting_code.as_str())
        .bind(tax_user_input.is_default)
        .bind(tax_user_input.status.as_str()?)
        .bind(id)
        .bind(tax_user_input.account_id)
        .bind(&tax_user_input.supply_kind)
        .fetch_one(self)
        .await?)
    }

    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()> {
        sqlx::query(
            r#"
            UPDATE taxes
            SET deleted_at = NOW()
            WHERE id = $1 
                AND deleted_at IS NULL
            "#,
        )
        .bind(id)
        .execute(self)
        .await?;

        Ok(())
    }
}
