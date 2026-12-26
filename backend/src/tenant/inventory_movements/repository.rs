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
use crate::common::query_parser::ResourceQuery;
use crate::tenant::inventory_movements::dto::user_input::InventoryMovementUserInput;
use crate::tenant::inventory_movements::model::{InventoryMovement, InventoryMovementResolved};
use crate::tenant::inventory_movements::types::{
    InventoryMovementFilterBy, InventoryMovementOrderBy,
};
use async_trait::async_trait;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

/// The movement of a document (a delivery note) changes only through it.
/// The movement has a valuation layer (docs/stock-valuation.md).
pub const VALUED_MOVEMENT: &str =
    "Ez a készletmozgás már értékelve van; javítsa egy ellentétes mozgással";

pub const DOCUMENT_MOVEMENT: &str =
    "Ez a készletmozgás egy bizonylathoz tartozik; csak a bizonylaton keresztül módosítható";

/// The references of movements that a document makes and undoes itself.
pub const DOCUMENT_REFERENCES: &[&str] = &["delivery_notes"];

/// Whether a movement with this reference belongs to a document.
pub fn is_document_reference(reference_type: Option<&str>) -> bool {
    reference_type.is_some_and(|r| DOCUMENT_REFERENCES.contains(&r))
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait InventoryMovementsRepository: Send + Sync {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<InventoryMovement>;
    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<InventoryMovementResolved>;
    async fn get_resolved_by_worksheet_id(
        &self,
        worksheet_id: Uuid,
    ) -> RepositoryResult<Vec<InventoryMovementResolved>>;
    async fn get_paged(
        &self,
        query_params: &ResourceQuery<InventoryMovementOrderBy, InventoryMovementFilterBy>,
        inventory_id: Uuid,
    ) -> RepositoryResult<(PaginatorMeta, Vec<InventoryMovementResolved>)>;
    async fn insert(
        &self,
        inventory_movement_user_input: &InventoryMovementUserInput,
        sub: Uuid,
    ) -> RepositoryResult<InventoryMovement>;
    async fn update(
        &self,
        inventory_movement_user_input: &InventoryMovementUserInput,
    ) -> RepositoryResult<InventoryMovement>;
    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()>;
}

#[async_trait]
impl InventoryMovementsRepository for PgPool {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<InventoryMovement> {
        Ok(sqlx::query_as::<_, InventoryMovement>(
            r#"
            SELECT *
            FROM inventory_movements
            WHERE id = $1
            "#,
        )
        .bind(id)
        .fetch_one(self)
        .await?)
    }

    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<InventoryMovementResolved> {
        Ok(sqlx::query_as::<_, InventoryMovementResolved>(
            r#"
            SELECT
                inventory_movements.id,
                inventory_movements.inventory_id,
                inventory_movements.movement_type,
                inventory_movements.quantity,
                inventory_movements.reference_type,
                inventory_movements.reference_id,
                inventory_movements.unit_price,
                inventory_movements.total_price,
                inventory_movements.tax_id,
                taxes.description as tax,
                inventory_movements.movement_date,
                inventory_movements.created_by_id,
                (users.last_name || ' ' || users.first_name) AS created_by,
                inventory_movements.created_at
            FROM inventory_movements
            LEFT JOIN taxes ON inventory_movements.tax_id = taxes.id
            LEFT JOIN users ON inventory_movements.created_by_id = users.id
            WHERE inventory_movements.id = $1
            "#,
        )
        .bind(id)
        .fetch_one(self)
        .await?)
    }
    async fn get_resolved_by_worksheet_id(
        &self,
        worksheet_id: Uuid,
    ) -> RepositoryResult<Vec<InventoryMovementResolved>> {
        Ok(sqlx::query_as::<_, InventoryMovementResolved>(
            r#"
            SELECT
                inventory_movements.id,
                inventory_movements.inventory_id,
                inventory_movements.movement_type,
                inventory_movements.quantity,
                inventory_movements.reference_type,
                inventory_movements.reference_id,
                inventory_movements.unit_price,
                inventory_movements.total_price,
                inventory_movements.tax_id,
                taxes.description as tax,
                inventory_movements.movement_date,
                inventory_movements.created_by_id,
                (users.last_name || ' ' || users.first_name) AS created_by,
                inventory_movements.created_at
            FROM inventory_movements
            LEFT JOIN taxes ON inventory_movements.tax_id = taxes.id
            LEFT JOIN users ON inventory_movements.created_by_id = users.id
            WHERE inventory_movements.reference_id = $1
            AND inventory_movements.reference_type = 'worksheets'
            AND inventory_movements.movement_type = 'out'
            "#,
        )
        .bind(worksheet_id)
        .fetch_all(self)
        .await?)
    }
    async fn get_paged(
        &self,
        query_params: &ResourceQuery<InventoryMovementOrderBy, InventoryMovementFilterBy>,
        inventory_id: Uuid,
    ) -> RepositoryResult<(PaginatorMeta, Vec<InventoryMovementResolved>)> {
        let total: (i64,) = match (
            query_params.filtering().filter_by(), // Security: ValueObject
            query_params.filtering().value_unchecked(), // Security: bind
        ) {
            (Some(filter_by), Some(value_unchecked)) => {
                sqlx::query_as(AssertSqlSafe(format!(
                    r#"SELECT COUNT(*) FROM inventory_movements
                        WHERE inventory_id = $1
                            AND ($2::TEXT IS NULL OR inventory_movements.{filter_by}::TEXT ILIKE '%' || $2 || '%')"#,
                )))
                    .bind(inventory_id)
                    .bind(value_unchecked)
                    .fetch_one(self)
                    .await?
            },
            (_, _) => {
                sqlx::query_as(
                    r#"SELECT COUNT(*) FROM inventory_movements
                        WHERE inventory_id = $1"#,
                )
                    .bind(inventory_id)
                    .fetch_one(self)
                    .await?
            }
        };

        let order_by_clause = match (
            query_params.ordering().order_by(), // Security: ValueObject
            query_params.ordering().order(),    // Security: enum
        ) {
            (Some(order_by), Some(order)) => {
                format!("ORDER BY inventory_movements.{order_by} {order}")
            }
            (_, _) => "ORDER BY inventory_movements.created_at DESC".to_string(),
        };

        let limit = i32::try_from(query_params.paging().limit().unwrap_or(25))?;

        let inventory_movements = match (
            query_params.filtering().filter_by(), // Security: ValueObject
            query_params.filtering().value_unchecked(), // Security: bind
        ) {
            (Some(filter_by), Some(value_unchecked)) => {
                let query = format!(
                    r#"
                    SELECT
                        inventory_movements.id,
                        inventory_movements.inventory_id,
                        inventory_movements.movement_type,
                        inventory_movements.quantity,
                        inventory_movements.reference_type,
                        inventory_movements.reference_id,
                        inventory_movements.unit_price,
                        inventory_movements.total_price,
                        inventory_movements.tax_id,
                        taxes.description as tax,
                        inventory_movements.movement_date,
                        inventory_movements.created_by_id,
                        (users.last_name || ' ' || users.first_name) AS created_by,
                        inventory_movements.created_at
                    FROM inventory_movements
                    LEFT JOIN taxes ON inventory_movements.tax_id = taxes.id
                    LEFT JOIN users ON inventory_movements.created_by_id = users.id
                    WHERE inventory_movements.inventory_id = $1
                        AND ($2::TEXT IS NULL OR inventory_movements.{filter_by}::TEXT ILIKE '%' || $2 || '%')
                    {order_by_clause}
                    LIMIT $3
                    OFFSET $4
                    "#
                );

                sqlx::query_as::<_, InventoryMovementResolved>(AssertSqlSafe(query))
                    .bind(inventory_id)
                    .bind(value_unchecked)
                    .bind(limit)
                    .bind(i32::try_from(query_params.paging().offset().unwrap_or(0))?)
                    .fetch_all(self)
                    .await?
            }
            (_, _) => {
                let query = format!(
                    r#"
                    SELECT
                        inventory_movements.id,
                        inventory_movements.inventory_id,
                        inventory_movements.movement_type,
                        inventory_movements.quantity,
                        inventory_movements.reference_type,
                        inventory_movements.reference_id,
                        inventory_movements.unit_price,
                        inventory_movements.total_price,
                        inventory_movements.tax_id,
                        taxes.description as tax,
                        inventory_movements.movement_date,
                        inventory_movements.created_by_id,
                        (users.last_name || ' ' || users.first_name) AS created_by,
                        inventory_movements.created_at
                    FROM inventory_movements
                    LEFT JOIN taxes ON inventory_movements.tax_id = taxes.id
                    LEFT JOIN users ON inventory_movements.created_by_id = users.id
                    WHERE inventory_movements.inventory_id = $1
                    {order_by_clause}
                    LIMIT $2
                    OFFSET $3
                    "#
                );

                sqlx::query_as::<_, InventoryMovementResolved>(AssertSqlSafe(query))
                    .bind(inventory_id)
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
            inventory_movements,
        ))
    }

    async fn insert(
        &self,
        inventory_movement_user_input: &InventoryMovementUserInput,
        sub: Uuid,
    ) -> RepositoryResult<InventoryMovement> {
        insert_on(self, inventory_movement_user_input, sub).await
    }

    /// Booked movements are not changed (see the service): a correction is a
    /// new movement. Kept in the trait so callers get an error, not a panic.
    async fn update(
        &self,
        _inventory_movement_user_input: &InventoryMovementUserInput,
    ) -> RepositoryResult<InventoryMovement> {
        Err(RepositoryError::InvalidState(
            "inventory movements are not updated; book a correcting movement",
        ))
    }

    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()> {
        let mut tx = self.begin().await?;
        let reference: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT reference_type FROM inventory_movements WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((reference_type,)) = reference else {
            return Err(sqlx::Error::RowNotFound.into());
        };
        if is_document_reference(reference_type.as_deref()) {
            return Err(RepositoryError::VatRule(DOCUMENT_MOVEMENT));
        }
        let valued: Option<(Uuid,)> = sqlx::query_as(
            "SELECT movement_id FROM stock_valuation_movements WHERE movement_id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if valued.is_some() {
            return Err(RepositoryError::VatRule(VALUED_MOVEMENT));
        }
        sqlx::query("DELETE FROM inventory_movements WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

/// The insert on any executor: the pool, or the caller's transaction
/// (the data import, `obvia-migration`).
pub async fn insert_on<'e, E>(
    executor: E,
    inventory_movement_user_input: &InventoryMovementUserInput,
    sub: Uuid,
) -> RepositoryResult<InventoryMovement>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let reference_type = match &inventory_movement_user_input.reference_type {
        Some(v) => Some(v.as_str()?),
        None => None,
    };
    Ok(sqlx::query_as::<_, InventoryMovement>(
        r#"
        INSERT INTO inventory_movements (
            inventory_id, movement_type, quantity, reference_type, reference_id, unit_price,
            tax_id, created_by_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING *
        "#,
    )
    .bind(inventory_movement_user_input.inventory_id.as_uuid()?)
    .bind(inventory_movement_user_input.movement_type.as_str()?)
    .bind(
        inventory_movement_user_input
            .quantity(inventory_movement_user_input.movement_type.as_str()? == "out")
            .map_err(|_| RepositoryError::InvalidInput("quantity".to_string()))?,
    )
    .bind(reference_type)
    .bind(inventory_movement_user_input.reference_id.as_uuid())
    .bind(inventory_movement_user_input.unit_price.as_decimal())
    .bind(inventory_movement_user_input.tax_id.as_uuid()?)
    .bind(sub)
    .fetch_one(executor)
    .await?)
}

#[cfg(test)]
mod document_tests {
    use super::*;

    #[test]
    fn test_only_movements_of_a_document_are_locked() {
        assert!(is_document_reference(Some("delivery_notes")));
        assert!(!is_document_reference(Some("worksheets")));
        assert!(!is_document_reference(None));
    }
}
