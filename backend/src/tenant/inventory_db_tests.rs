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

//! Stock reservations and movements on a real database (issue #8): the
//! repositories, the triggers that keep quantity_reserved and
//! quantity_on_hand, and check_quantity_available. Needs a scratch database
//! with all tenant migrations and nothing else (never a real tenant):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_stock \
//!     cargo test inventory_db_tests -- --ignored
//!
//! Each test seeds its own inventory, so they can share one database.

use crate::common::error::RepositoryError;
use crate::tenant::inventory_movements::dto::user_input::{
    InventoryMovementUserInput, InventoryMovementUserInputHelper,
};
use crate::tenant::inventory_movements::repository::InventoryMovementsRepository;
use crate::tenant::inventory_reservations::dto::user_input::{
    InventoryReservationUserInput, InventoryReservationUserInputHelper,
};
use crate::tenant::inventory_reservations::repository::InventoryReservationsRepository;
use bigdecimal::BigDecimal;
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

async fn pool() -> Option<PgPool> {
    let url = std::env::var("OBVIA_TEST_DATABASE_URL").ok()?;
    Some(
        PgPoolOptions::new()
            .max_connections(4)
            .connect(&url)
            .await
            .unwrap(),
    )
}

struct Stock {
    user: Uuid,
    inventory: Uuid,
    tax: Uuid,
}

/// A product in a warehouse with `on_hand` booked in by a movement.
async fn stock(pool: &PgPool, on_hand: &str) -> Stock {
    let user = Uuid::now_v7();
    let unit = Uuid::now_v7();
    let product = Uuid::now_v7();
    let warehouse = Uuid::now_v7();
    let tax = Uuid::now_v7();
    let inventory = Uuid::now_v7();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        r#"
        INSERT INTO users (id, email) VALUES ('{user}', '{user}@example.com');
        INSERT INTO units_of_measure (id, unit_of_measure, created_by_id) VALUES ('{unit}', 'st {unit}', '{user}');
        INSERT INTO products (id, name, unit_of_measure_id, created_by_id) VALUES ('{product}', 'Bolt', '{unit}', '{user}');
        INSERT INTO warehouses (id, name, created_by_id) VALUES ('{warehouse}', 'Main', '{user}');
        INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id)
            VALUES ('{tax}', 21, '21%', 'BE', 'standard', '{user}') ON CONFLICT DO NOTHING;
        INSERT INTO inventory (id, product_id, warehouse_id, currency_code, created_by_id)
            VALUES ('{inventory}', '{product}', '{warehouse}', 'EUR', '{user}');
        "#
    )))
    .execute(pool)
    .await
    .unwrap();
    // One 21% rate per database: a second seed reuses the first.
    let tax: Uuid = sqlx::query_scalar(
        "SELECT id FROM taxes WHERE rate = 21 AND country_code = 'BE' AND tax_category = 'standard' AND deleted_at IS NULL",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let s = Stock {
        user,
        inventory,
        tax,
    };
    InventoryMovementsRepository::insert(pool, &movement(&s, None, "in", on_hand), user)
        .await
        .unwrap();
    s
}

fn movement(s: &Stock, id: Option<Uuid>, kind: &str, quantity: &str) -> InventoryMovementUserInput {
    InventoryMovementUserInput::try_from(InventoryMovementUserInputHelper {
        id: id.map(|id| id.to_string()),
        inventory_id: s.inventory.to_string(),
        movement_type: kind.to_string(),
        quantity: quantity.to_string(),
        reference_type: String::new(),
        reference_id: String::new(),
        unit_price: "2".to_string(),
        tax_id: s.tax.to_string(),
    })
    .unwrap()
}

fn reservation(
    inventory: Uuid,
    id: Option<Uuid>,
    reference: Uuid,
    quantity: &str,
    status: &str,
) -> InventoryReservationUserInput {
    InventoryReservationUserInput::try_from(InventoryReservationUserInputHelper {
        id: id.map(|id| id.to_string()),
        inventory_id: inventory.to_string(),
        quantity: quantity.to_string(),
        reference_type: "worksheets".to_string(),
        reference_id: reference.to_string(),
        reserved_until: "2099-12-31".to_string(),
        status: status.to_string(),
    })
    .unwrap()
}

/// (on hand, reserved, available) of the inventory.
async fn balances(pool: &PgPool, inventory: Uuid) -> (BigDecimal, BigDecimal, BigDecimal) {
    sqlx::query_as(
        "SELECT quantity_on_hand, quantity_reserved, quantity_available FROM inventory WHERE id = $1",
    )
    .bind(inventory)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn d(v: &str) -> BigDecimal {
    v.parse().unwrap()
}

fn is_out_of_stock(e: &RepositoryError) -> bool {
    matches!(
        e,
        RepositoryError::Database(sqlx::Error::Database(db))
            if db.constraint() == Some("check_quantity_available")
    )
}

#[tokio::test]
#[ignore]
async fn reservation_update_respects_the_available_stock() {
    let Some(pool) = pool().await else {
        return;
    };
    let s = stock(&pool, "10").await;
    let reference = Uuid::now_v7();
    let created = InventoryReservationsRepository::insert(
        &pool,
        reservation(s.inventory, None, reference, "3", "active"),
        s.user,
    )
    .await
    .unwrap();
    assert_eq!(
        balances(&pool, s.inventory).await,
        (d("10"), d("3"), d("7"))
    );

    // 3 -> 5: 5 remain available.
    let updated = InventoryReservationsRepository::update(
        &pool,
        &reservation(s.inventory, Some(created.id), reference, "5", "active"),
    )
    .await
    .unwrap();
    assert_eq!(updated.id, created.id);
    assert_eq!(updated.quantity, d("5"));
    assert_eq!(
        balances(&pool, s.inventory).await,
        (d("10"), d("5"), d("5"))
    );
    let read_back = InventoryReservationsRepository::get_by_id(&pool, created.id)
        .await
        .unwrap();
    assert_eq!(read_back.quantity, d("5"));

    // 11 is more than on hand: refused, nothing changes.
    let e = InventoryReservationsRepository::update(
        &pool,
        &reservation(s.inventory, Some(created.id), reference, "11", "active"),
    )
    .await
    .unwrap_err();
    assert!(is_out_of_stock(&e), "{e}");
    assert_eq!(
        balances(&pool, s.inventory).await,
        (d("10"), d("5"), d("5"))
    );
    let read_back = InventoryReservationsRepository::get_by_id(&pool, created.id)
        .await
        .unwrap();
    assert_eq!(read_back.quantity, d("5"));

    // A new reservation of 11 is refused too.
    let e = InventoryReservationsRepository::insert(
        &pool,
        reservation(s.inventory, None, Uuid::now_v7(), "11", "active"),
        s.user,
    )
    .await
    .unwrap_err();
    assert!(is_out_of_stock(&e), "{e}");
    assert_eq!(
        balances(&pool, s.inventory).await,
        (d("10"), d("5"), d("5"))
    );

    // Cancelling releases the stock.
    InventoryReservationsRepository::update(
        &pool,
        &reservation(s.inventory, Some(created.id), reference, "5", "cancelled"),
    )
    .await
    .unwrap();
    assert_eq!(
        balances(&pool, s.inventory).await,
        (d("10"), d("0"), d("10"))
    );
}

#[tokio::test]
#[ignore]
async fn reservation_stays_on_its_inventory() {
    let Some(pool) = pool().await else {
        return;
    };
    let a = stock(&pool, "10").await;
    let b = stock(&pool, "10").await;
    let reference = Uuid::now_v7();
    let created = InventoryReservationsRepository::insert(
        &pool,
        reservation(a.inventory, None, reference, "3", "active"),
        a.user,
    )
    .await
    .unwrap();
    let e = InventoryReservationsRepository::update(
        &pool,
        &reservation(b.inventory, Some(created.id), reference, "4", "active"),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(e, RepositoryError::Database(sqlx::Error::RowNotFound)),
        "{e}"
    );
    assert_eq!(
        balances(&pool, a.inventory).await,
        (d("10"), d("3"), d("7"))
    );
    assert_eq!(
        balances(&pool, b.inventory).await,
        (d("10"), d("0"), d("10"))
    );
}

/// Two reservations of 6 at the same time on 10 in stock: one is refused.
#[tokio::test]
#[ignore]
async fn concurrent_reservations_do_not_overbook() {
    let Some(pool) = pool().await else {
        return;
    };
    let s = stock(&pool, "10").await;
    for _ in 0..5 {
        let first = InventoryReservationsRepository::insert(
            &pool,
            reservation(s.inventory, None, Uuid::now_v7(), "6", "active"),
            s.user,
        );
        let second = InventoryReservationsRepository::insert(
            &pool,
            reservation(s.inventory, None, Uuid::now_v7(), "6", "active"),
            s.user,
        );
        let (first, second) = tokio::join!(first, second);
        assert_eq!(
            first.is_ok() as u8 + second.is_ok() as u8,
            1,
            "{first:?} {second:?}"
        );
        let ok = first.or(second).unwrap();
        assert_eq!(
            balances(&pool, s.inventory).await,
            (d("10"), d("6"), d("4"))
        );
        sqlx::query("DELETE FROM inventory_reservations WHERE id = $1")
            .bind(ok.id)
            .execute(&pool)
            .await
            .unwrap();
    }
}

#[tokio::test]
#[ignore]
async fn booked_movement_is_not_updated() {
    let Some(pool) = pool().await else {
        return;
    };
    let s = stock(&pool, "10").await;
    let booked =
        InventoryMovementsRepository::insert(&pool, &movement(&s, None, "out", "4"), s.user)
            .await
            .unwrap();
    let e = InventoryMovementsRepository::update(&pool, &movement(&s, Some(booked.id), "out", "1"))
        .await
        .unwrap_err();
    assert!(matches!(e, RepositoryError::InvalidState(_)), "{e}");
    let read_back = InventoryMovementsRepository::get_by_id(&pool, booked.id)
        .await
        .unwrap();
    assert_eq!(read_back.quantity, d("-4"));
    assert_eq!(balances(&pool, s.inventory).await.0, d("6"));

    // The correction: a movement in the other direction and a new one.
    InventoryMovementsRepository::insert(&pool, &movement(&s, None, "in", "4"), s.user)
        .await
        .unwrap();
    InventoryMovementsRepository::insert(&pool, &movement(&s, None, "out", "1"), s.user)
        .await
        .unwrap();
    assert_eq!(balances(&pool, s.inventory).await.0, d("9"));
}

/// A movement that would leave less on hand than is reserved is refused.
#[tokio::test]
#[ignore]
async fn movement_below_reserved_is_refused() {
    let Some(pool) = pool().await else {
        return;
    };
    let s = stock(&pool, "10").await;
    InventoryReservationsRepository::insert(
        &pool,
        reservation(s.inventory, None, Uuid::now_v7(), "8", "active"),
        s.user,
    )
    .await
    .unwrap();
    let e = InventoryMovementsRepository::insert(&pool, &movement(&s, None, "out", "3"), s.user)
        .await
        .unwrap_err();
    assert!(is_out_of_stock(&e), "{e}");
    assert_eq!(
        balances(&pool, s.inventory).await,
        (d("10"), d("8"), d("2"))
    );
}

/// Runs `second` (autocommit, on its own connection) while a transaction
/// holding `first` is open, then commits `first` and returns the result of
/// `second`: the trigger of `second` has to wait for the inventory row.
async fn while_open(pool: &PgPool, first: &str, second: &str) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(first.to_string()))
        .execute(&mut *tx)
        .await
        .unwrap();
    let other = pool.clone();
    let second = second.to_string();
    let waiting = tokio::spawn(async move {
        sqlx::raw_sql(sqlx::AssertSqlSafe(second))
            .execute(&other)
            .await
            .map(|_| ())
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    tx.commit().await.unwrap();
    waiting.await.unwrap()
}

/// Two out movements of 6 on 10 in stock at the same time: the second sees
/// the first once it may write the inventory row, and is refused.
#[tokio::test]
#[ignore]
async fn concurrent_movements_do_not_go_below_zero() {
    let Some(pool) = pool().await else {
        return;
    };
    let s = stock(&pool, "10").await;
    let out = format!(
        "INSERT INTO inventory_movements (inventory_id, movement_type, quantity, tax_id, created_by_id)
         VALUES ('{}', 'out', -6, '{}', '{}')",
        s.inventory, s.tax, s.user
    );
    let second = while_open(&pool, &out, &out).await;
    assert!(second.is_err(), "the second movement was accepted");
    assert_eq!(balances(&pool, s.inventory).await.0, d("4"));
}

/// A reservation deleted while another is being added: quantity_reserved
/// counts the one added.
#[tokio::test]
#[ignore]
async fn concurrent_reservation_changes_keep_the_reserved_quantity() {
    let Some(pool) = pool().await else {
        return;
    };
    let s = stock(&pool, "10").await;
    let small = InventoryReservationsRepository::insert(
        &pool,
        reservation(s.inventory, None, Uuid::now_v7(), "3", "active"),
        s.user,
    )
    .await
    .unwrap();
    let add = format!(
        "INSERT INTO inventory_reservations (inventory_id, quantity, reference_type, reference_id, status, created_by_id)
         VALUES ('{}', 6, 'worksheets', '{}', 'active', '{}')",
        s.inventory,
        Uuid::now_v7(),
        s.user
    );
    let delete = format!(
        "DELETE FROM inventory_reservations WHERE id = '{}'",
        small.id
    );
    while_open(&pool, &add, &delete).await.unwrap();
    assert_eq!(
        balances(&pool, s.inventory).await,
        (d("10"), d("6"), d("4"))
    );
}

/// One active reservation per reference; cancelled ones may repeat. The
/// database rules become 422 messages, not a 500.
#[tokio::test]
#[ignore]
async fn reservation_rules_become_messages() {
    use crate::tenant::inventory_reservations::service::{
        InventoryReservationsServiceError, db_rule,
    };
    let Some(pool) = pool().await else {
        return;
    };
    let s = stock(&pool, "10").await;
    let reference = Uuid::now_v7();
    let first = InventoryReservationsRepository::insert(
        &pool,
        reservation(s.inventory, None, reference, "2", "active"),
        s.user,
    )
    .await
    .unwrap();
    let e = InventoryReservationsRepository::insert(
        &pool,
        reservation(s.inventory, None, reference, "1", "active"),
        s.user,
    )
    .await
    .unwrap_err();
    assert!(matches!(
        db_rule(e),
        InventoryReservationsServiceError::AlreadyReserved
    ));

    // Two cancelled reservations of the same reference are fine.
    InventoryReservationsRepository::update(
        &pool,
        &reservation(s.inventory, Some(first.id), reference, "2", "cancelled"),
    )
    .await
    .unwrap();
    let second = InventoryReservationsRepository::insert(
        &pool,
        reservation(s.inventory, None, reference, "1", "active"),
        s.user,
    )
    .await
    .unwrap();
    InventoryReservationsRepository::update(
        &pool,
        &reservation(s.inventory, Some(second.id), reference, "1", "cancelled"),
    )
    .await
    .unwrap();

    // An end before the reservation was made. The input only takes dates
    // after today, so this is the database rule behind it.
    let e = sqlx::query(
        "UPDATE inventory_reservations SET reserved_until = '2020-01-01' WHERE id = $1",
    )
    .bind(second.id)
    .execute(&pool)
    .await
    .map(|_| ())
    .map_err(RepositoryError::Database)
    .unwrap_err();
    assert!(matches!(
        db_rule(e),
        InventoryReservationsServiceError::ReservedUntilPast
    ));
    assert_eq!(
        balances(&pool, s.inventory).await,
        (d("10"), d("0"), d("10"))
    );
    // Delete takes the same locks and keeps the quantities.
    InventoryReservationsRepository::delete_by_id(&pool, second.id)
        .await
        .unwrap();
    InventoryReservationsRepository::delete_by_id(&pool, second.id)
        .await
        .unwrap();
}
