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
use crate::tenant::inventory_reservations::dto::user_input::InventoryReservationUserInput;
use crate::tenant::inventory_reservations::model::{
    InventoryReservation, InventoryReservationResolved,
};
use crate::tenant::inventory_reservations::types::{
    InventoryReservationFilterBy, InventoryReservationOrderBy,
};
use async_trait::async_trait;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{AssertSqlSafe, PgPool, Postgres, Transaction};
use uuid::Uuid;

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait InventoryReservationsRepository: Send + Sync {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<InventoryReservation>;
    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<InventoryReservationResolved>;
    async fn get_paged(
        &self,
        query_params: &ResourceQuery<InventoryReservationOrderBy, InventoryReservationFilterBy>,
        inventory_id: Uuid,
    ) -> RepositoryResult<(PaginatorMeta, Vec<InventoryReservationResolved>)>;
    async fn insert(
        &self,
        inventory_reservation_user_input: InventoryReservationUserInput,
        sub: Uuid,
    ) -> RepositoryResult<InventoryReservation>;
    async fn update(
        &self,
        inventory_reservation_user_input: &InventoryReservationUserInput,
    ) -> RepositoryResult<InventoryReservation>;
    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()>;
}

#[async_trait]
impl InventoryReservationsRepository for PgPool {
    async fn get_by_id(&self, id: Uuid) -> RepositoryResult<InventoryReservation> {
        Ok(sqlx::query_as::<_, InventoryReservation>(
            r#"
            SELECT *
            FROM inventory_reservations
            WHERE id = $1
            "#,
        )
        .bind(id)
        .fetch_one(self)
        .await?)
    }

    async fn get_resolved_by_id(&self, id: Uuid) -> RepositoryResult<InventoryReservationResolved> {
        Ok(sqlx::query_as::<_, InventoryReservationResolved>(
            r#"
            SELECT
                inventory_reservations.id,
                inventory_reservations.inventory_id,
                inventory_reservations.quantity,
                inventory_reservations.reference_type,
                inventory_reservations.reference_id, 
                inventory_reservations.reserved_until,
                inventory_reservations.status,
                inventory_reservations.created_by_id,
                (users.last_name || ' ' || users.first_name) AS created_by,
                inventory_reservations.created_at,
                inventory_reservations.updated_at
            FROM inventory_reservations
            LEFT JOIN users ON inventory_reservations.created_by_id = users.id
            WHERE inventory_reservations.id = $1
            "#,
        )
        .bind(id)
        .fetch_one(self)
        .await?)
    }

    async fn get_paged(
        &self,
        query_params: &ResourceQuery<InventoryReservationOrderBy, InventoryReservationFilterBy>,
        inventory_id: Uuid,
    ) -> RepositoryResult<(PaginatorMeta, Vec<InventoryReservationResolved>)> {
        let total: (i64,) = match (
            query_params.filtering().filter_by(), // Security: ValueObject
            query_params.filtering().value_unchecked(), // Security: bind
        ) {
            (Some(filter_by), Some(value_unchecked)) => {
                sqlx::query_as(AssertSqlSafe(format!(
                    r#"
                    SELECT COUNT(*)
                    FROM inventory_reservations
                    WHERE inventory_id = $1
                        AND ($2::TEXT IS NULL OR inventory_reservations.{filter_by}::TEXT ILIKE '%' || $2 || '%')
                    "#,
                )))
                .bind(inventory_id)
                .bind(value_unchecked)
                .fetch_one(self)
                .await?
            }
            (_, _) => {
                sqlx::query_as(
                    r#"
                    SELECT COUNT(*)
                    FROM inventory_reservations
                    WHERE inventory_id = $1
                    "#,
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
                format!("ORDER BY inventory_reservations.{order_by} {order}")
            }
            (_, _) => "ORDER BY inventory_reservations.updated_at DESC".to_string(),
        };

        let limit = i32::try_from(query_params.paging().limit().unwrap_or(25))?;

        let inventory_reservations = match (
            query_params.filtering().filter_by(), // Security: ValueObject
            query_params.filtering().value_unchecked(), // Security: bind
        ) {
            (Some(filter_by), Some(value_unchecked)) => {
                let query = format!(
                    r#"
                    SELECT
                        inventory_reservations.id,
                        inventory_reservations.inventory_id,
                        inventory_reservations.quantity,
                        inventory_reservations.reference_type,
                        inventory_reservations.reference_id,
                        inventory_reservations.reserved_until,
                        inventory_reservations.status,
                        inventory_reservations.created_by_id,
                        (users.last_name || ' ' || users.first_name) AS created_by,
                        inventory_reservations.created_at,
                        inventory_reservations.updated_at
                    FROM inventory_reservations
                    LEFT JOIN users ON inventory_reservations.created_by_id = users.id
                    WHERE inventory_reservations.inventory_id = $1
                        AND ($2::TEXT IS NULL OR inventory_reservations.{filter_by}::TEXT ILIKE '%' || $2 || '%')
                    {order_by_clause}
                    LIMIT $3
                    OFFSET $4
                    "#
                );

                sqlx::query_as::<_, InventoryReservationResolved>(AssertSqlSafe(query))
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
                        inventory_reservations.id,
                        inventory_reservations.inventory_id,
                        inventory_reservations.quantity,
                        inventory_reservations.reference_type,
                        inventory_reservations.reference_id,
                        inventory_reservations.reserved_until,
                        inventory_reservations.status,
                        inventory_reservations.created_by_id,
                        (users.last_name || ' ' || users.first_name) AS created_by,
                        inventory_reservations.created_at,
                        inventory_reservations.updated_at
                    FROM inventory_reservations
                    LEFT JOIN users ON inventory_reservations.created_by_id = users.id
                    WHERE inventory_reservations.inventory_id = $1
                    {order_by_clause}
                    LIMIT $2
                    OFFSET $3
                    "#
                );

                sqlx::query_as::<_, InventoryReservationResolved>(AssertSqlSafe(query))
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
            inventory_reservations,
        ))
    }

    async fn insert(
        &self,
        inventory_reservation_user_input: InventoryReservationUserInput,
        sub: Uuid,
    ) -> RepositoryResult<InventoryReservation> {
        let reference_type = match &inventory_reservation_user_input.reference_type {
            Some(v) => Some(v.as_str()?),
            None => None,
        };
        let inventory_id = inventory_reservation_user_input.inventory_id.as_uuid()?;
        let mut tx = self.begin().await?;
        lock_inventory(&mut tx, inventory_id).await?;
        let reservation = sqlx::query_as::<_, InventoryReservation>(
            r#"
            INSERT INTO inventory_reservations (
                inventory_id, quantity, reference_type, reference_id, reserved_until,
                status, created_by_id
            ) VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING *
            "#,
        )
        .bind(inventory_id)
        .bind(inventory_reservation_user_input.quantity.as_decimal()?)
        .bind(reference_type)
        .bind(inventory_reservation_user_input.reference_id.as_uuid())
        .bind(
            inventory_reservation_user_input
                .reserved_until
                .as_date_naive()?,
        )
        .bind(inventory_reservation_user_input.status.as_str()?)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(reservation)
    }

    /// Changes quantity, reference, date and status of a reservation. The
    /// inventory of a reservation does not change: a reservation with another
    /// inventory_id is not found. The trigger on inventory_reservations
    /// recomputes quantity_reserved; check_quantity_available on inventory
    /// refuses the statement (and so the whole change) when the reservations
    /// would exceed the stock on hand.
    async fn update(
        &self,
        inventory_reservation_user_input: &InventoryReservationUserInput,
    ) -> RepositoryResult<InventoryReservation> {
        let id = inventory_reservation_user_input
            .id
            .as_uuid()
            .ok_or_else(|| RepositoryError::InvalidInput("id".to_string()))?;
        let reference_type = match &inventory_reservation_user_input.reference_type {
            Some(v) => Some(v.as_str()?),
            None => None,
        };
        let inventory_id = inventory_reservation_user_input.inventory_id.as_uuid()?;
        let mut tx = self.begin().await?;
        // Same order as a delete (reservation, then its inventory through the
        // trigger), so the two cannot deadlock.
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM inventory_reservations WHERE id = $1 AND inventory_id = $2 FOR UPDATE",
        )
        .bind(id)
        .bind(inventory_id)
        .fetch_one(&mut *tx)
        .await?;
        lock_inventory(&mut tx, inventory_id).await?;
        let reservation = sqlx::query_as::<_, InventoryReservation>(
            r#"
            UPDATE inventory_reservations
            SET quantity = $3,
                reference_type = $4,
                reference_id = $5,
                reserved_until = $6,
                status = $7
            WHERE id = $1 AND inventory_id = $2
            RETURNING *
            "#,
        )
        .bind(id)
        .bind(inventory_id)
        .bind(inventory_reservation_user_input.quantity.as_decimal()?)
        .bind(reference_type)
        .bind(inventory_reservation_user_input.reference_id.as_uuid())
        .bind(
            inventory_reservation_user_input
                .reserved_until
                .as_date_naive()?,
        )
        .bind(inventory_reservation_user_input.status.as_str()?)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(reservation)
    }

    /// Locks the reservation, then its inventory (the order of update), so
    /// quantity_reserved is summed after concurrent changes.
    async fn delete_by_id(&self, id: Uuid) -> RepositoryResult<()> {
        let mut tx = self.begin().await?;
        let inventory_id = sqlx::query_scalar::<_, Uuid>(
            "SELECT inventory_id FROM inventory_reservations WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(inventory_id) = inventory_id {
            lock_inventory(&mut tx, inventory_id).await?;
            sqlx::query("DELETE FROM inventory_reservations WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

/// Locks the inventory row, so reservations of one inventory are written one
/// after the other: each statement then sees the reservations committed
/// before it when the trigger sums them.
async fn lock_inventory(
    tx: &mut Transaction<'_, Postgres>,
    inventory_id: Uuid,
) -> RepositoryResult<()> {
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM inventory WHERE id = $1 FOR UPDATE")
        .bind(inventory_id)
        .fetch_one(&mut **tx)
        .await?;
    Ok(())
}
