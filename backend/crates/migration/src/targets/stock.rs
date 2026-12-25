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

//! Stock on hand with a unit cost (Odoo: stock.quant and the product's
//! cost). Per row the stock of the product in the warehouse is set by an
//! incoming movement dated before the valuation start date (the inventory
//! repository, as a count on the stock screen would), and at the end the
//! opening layer of each product is made by the stock valuation's own
//! opening (`obvia_stock_valuation::repository::opening`): the first FIFO
//! layer, at the weighted cost of the rows of that product. Nothing is
//! booked: the stock account holds its balance through the opening
//! balance, as with the opening on the valuation screen.
//!
//! A product that already has stock before the start (movements that
//! the valuation's own opening proposal counts) is refused: the import
//! would add to it, and its layer would no longer equal the stock on
//! hand. Its opening is made on the valuation screen, from that stock.

use super::{
    Ctx, Done, Importer, Outcome, Problem, Problems, Row, db_problem, fill, lookup, problems_of,
};
use crate::messages::{
    COST_NOT_NEGATIVE, DUPLICATE_IN_FILE, NO_STANDARD_TAX, NO_WAREHOUSE, QUANTITY_POSITIVE,
    STOCK_ALREADY_OTHER, STOCK_ON_HAND, WAREHOUSE_NOT_FOUND,
};
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
use obvia::tenant::inventory::dto::user_input::{InventoryUserInput, InventoryUserInputHelper};
use obvia::tenant::inventory_movements::dto::user_input::{
    InventoryMovementUserInput, InventoryMovementUserInputHelper,
};
use obvia_stock_valuation::dto::{OpeningInput, OpeningLineInput};
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

const MODEL: &str = "stock.quant";

pub struct Stock {
    start: NaiveDate,
    currency: String,
    tax: Uuid,
    /// Warehouses by lower-case name; the only one when there is one.
    warehouses: HashMap<String, Uuid>,
    only_warehouse: Option<Uuid>,
    /// Per product: quantity and value of the rows, for its opening layer.
    opening: Vec<(Uuid, BigDecimal, BigDecimal)>,
    seen: HashMap<(Uuid, Uuid), usize>,
    /// The company's time zone: the day of a movement, as the valuation
    /// counts it.
    time_zone: String,
}

impl Stock {
    pub async fn new(conn: &mut PgConnection) -> Result<Self, Problem> {
        let start: Option<NaiveDate> =
            sqlx::query_scalar("SELECT start_date FROM stock_valuation_settings")
                .fetch_optional(&mut *conn)
                .await
                .map_err(db_problem)?
                .flatten();
        let Some(start) = start else {
            return Err(Problem::error(
                None,
                obvia_stock_valuation::repository::NOT_STARTED,
            ));
        };
        let currency = obvia::countries::pack_for(conn)
            .await
            .map_err(db_problem)?
            .setup()
            .map(|s| s.currency.clone())
            .unwrap_or_else(|| "EUR".to_string());
        let tax: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM taxes WHERE deleted_at IS NULL AND status = 'active'
             ORDER BY is_default DESC, (tax_category IN ('S', 'standard')) DESC, created_at LIMIT 1",
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db_problem)?;
        let Some(tax) = tax else {
            return Err(Problem::error(None, NO_STANDARD_TAX));
        };
        let time_zone = obvia::countries::company_time_zone(conn)
            .await
            .map_err(db_problem)?
            .name()
            .to_string();
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, name FROM warehouses WHERE deleted_at IS NULL AND status = 'active' ORDER BY created_at",
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db_problem)?;
        Ok(Stock {
            start,
            currency,
            tax,
            only_warehouse: (rows.len() == 1).then(|| rows[0].0),
            warehouses: rows
                .into_iter()
                .map(|(id, name)| (name.trim().to_lowercase(), id))
                .collect(),
            opening: Vec::new(),
            seen: HashMap::new(),
            time_zone,
        })
    }

    fn warehouse(&self, ctx: &Ctx, row: &Row) -> Result<Uuid, Problem> {
        let _ = ctx;
        match row.text("warehouse") {
            Some(name) => self
                .warehouses
                .get(&name.to_lowercase())
                .copied()
                .ok_or_else(|| {
                    Problem::error(Some("warehouse"), WAREHOUSE_NOT_FOUND).with_value(name)
                }),
            None => self
                .only_warehouse
                .ok_or_else(|| Problem::error(Some("warehouse"), NO_WAREHOUSE)),
        }
    }
}

fn key(product: Uuid, warehouse: Uuid) -> String {
    format!("{product}/{warehouse}")
}

#[async_trait]
impl Importer for Stock {
    async fn row(
        &mut self,
        conn: &mut PgConnection,
        ctx: &Ctx,
        row: &Row,
    ) -> Result<Done, Vec<Problem>> {
        let mut p = Problems::default();
        let product = match ctx.required(row, "product") {
            Ok(value) => p.take(lookup::product(conn, &ctx.source, value, "product").await),
            Err(problem) => {
                p.push(problem);
                None
            }
        };
        let warehouse = p.take(self.warehouse(ctx, row));
        let quantity = p
            .take(ctx.required(row, "quantity").map(|_| ()))
            .and(p.take(ctx.decimal(row, "quantity")).flatten());
        let cost = p
            .take(ctx.required(row, "unit_cost").map(|_| ()))
            .and(p.take(ctx.decimal(row, "unit_cost")).flatten());
        if quantity.as_ref().is_some_and(|q| *q <= BigDecimal::zero()) {
            p.push(Problem::error(Some("quantity"), QUANTITY_POSITIVE));
        }
        if cost.as_ref().is_some_and(|c| *c < BigDecimal::zero()) {
            p.push(Problem::error(Some("unit_cost"), COST_NOT_NEGATIVE));
        }
        p.into_result()?;
        let (product, warehouse) = (product.unwrap_or_default(), warehouse.unwrap_or_default());
        let quantity = quantity
            .unwrap_or_default()
            .with_scale_round(2, bigdecimal::RoundingMode::HalfUp);
        let cost = cost
            .unwrap_or_default()
            .with_scale_round(4, bigdecimal::RoundingMode::HalfUp);
        if let Some(first) = self.seen.get(&(product, warehouse)) {
            return Err(vec![Problem::error(
                None,
                fill(DUPLICATE_IN_FILE, &[&first.to_string()]),
            )]);
        }

        let opened: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM stock_valuation_layers WHERE product_id = $1 AND kind = 'opening')",
        )
        .bind(product)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| vec![db_problem(e)])?;
        if opened {
            // Imported before: the same quantity and cost is no change;
            // anything else is a correction for the valuation screen.
            let earlier = lookup::find(
                conn,
                &ctx.source,
                MODEL,
                &key(product, warehouse),
                None,
                "inventory",
            )
            .await
            .map_err(|e| vec![db_problem(e)])?;
            let same: Option<bool> = match earlier {
                None => None,
                Some(inventory) => sqlx::query_scalar(
                    "SELECT quantity = $2 AND coalesce(unit_price, 0) = $3 FROM inventory_movements
                     WHERE inventory_id = $1 AND movement_type = 'in' AND reference_type IS NULL
                     ORDER BY movement_date, created_at LIMIT 1",
                )
                .bind(inventory)
                .bind(&quantity)
                .bind(&cost)
                .fetch_optional(&mut *conn)
                .await
                .map_err(|e| vec![db_problem(e)])?,
            };
            return match same {
                Some(true) => {
                    self.seen.insert((product, warehouse), row.number);
                    Ok(Done::from(Outcome::Unchanged))
                }
                _ => Err(vec![Problem::error(Some("product"), STOCK_ALREADY_OTHER)]),
            };
        }
        // Stock before the start that this job did not make (its own rows
        // of the product in other warehouses are in `opening`).
        if !self.opening.iter().any(|o| o.0 == product) {
            let on_hand: BigDecimal = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT coalesce(sum(m.quantity), 0) FROM inventory_movements m
                 JOIN inventory i ON i.id = m.inventory_id
                 WHERE i.product_id = $1 AND m.movement_type <> 'transfer'
                   AND (m.movement_date AT TIME ZONE '{}')::date < $2",
                self.time_zone.replace('\'', "")
            )))
            .bind(product)
            .bind(self.start)
            .fetch_one(&mut *conn)
            .await
            .map_err(|e| vec![db_problem(e)])?;
            if !on_hand.is_zero() {
                return Err(vec![
                    Problem::error(Some("product"), STOCK_ON_HAND)
                        .with_value(&on_hand.normalized().to_plain_string()),
                ]);
            }
        }

        let existing: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM inventory WHERE product_id = $1 AND warehouse_id = $2 AND deleted_at IS NULL",
        )
        .bind(product)
        .bind(warehouse)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| vec![db_problem(e)])?;
        let inventory = match existing {
            Some(id) => id,
            None => {
                let input = InventoryUserInput::try_from(InventoryUserInputHelper {
                    id: None,
                    product_id: product.to_string(),
                    warehouse_id: warehouse.to_string(),
                    minimum_stock: String::new(),
                    maximum_stock: String::new(),
                    currency_code: self.currency.clone(),
                    status: "active".into(),
                })
                .map_err(|e| problems_of(&serde_json::to_value(&e).unwrap_or_default(), ""))?;
                obvia::tenant::inventory::repository::insert_on(&mut *conn, &input, ctx.user)
                    .await
                    .map_err(|e| vec![db_problem(e)])?
                    .id
            }
        };
        let movement = InventoryMovementUserInput::try_from(InventoryMovementUserInputHelper {
            id: None,
            inventory_id: inventory.to_string(),
            movement_type: "in".into(),
            quantity: quantity.to_plain_string(),
            reference_type: String::new(),
            reference_id: String::new(),
            unit_price: cost.to_plain_string(),
            tax_id: self.tax.to_string(),
        })
        .map_err(|e| problems_of(&serde_json::to_value(&e).unwrap_or_default(), ""))?;
        let made = obvia::tenant::inventory_movements::repository::insert_on(
            &mut *conn, &movement, ctx.user,
        )
        .await
        .map_err(|e| vec![db_problem(e)])?;
        // The stock was there before the valuation started: the valuation
        // run leaves the movement alone, the opening layer values it.
        // Exact amounts (the value object stores a float).
        sqlx::query(
            "UPDATE inventory_movements SET movement_date = ($2::date - 1)::timestamptz,
                    quantity = $3, unit_price = $4 WHERE id = $1",
        )
        .bind(made.id)
        .bind(self.start)
        .bind(&quantity)
        .bind(&cost)
        .execute(&mut *conn)
        .await
        .map_err(|e| vec![db_problem(e)])?;
        lookup::remember(
            conn,
            &ctx.source,
            MODEL,
            &key(product, warehouse),
            None,
            "inventory",
            inventory,
            ctx.job,
        )
        .await
        .map_err(|e| vec![db_problem(e)])?;
        // Kept only now, when the row can no longer fail.
        self.seen.insert((product, warehouse), row.number);
        let value = &quantity * &cost;
        match self.opening.iter_mut().find(|o| o.0 == product) {
            Some(o) => {
                o.1 += &quantity;
                o.2 += value;
            }
            None => self.opening.push((product, quantity, value)),
        }
        Ok(Done::from(Outcome::Created))
    }

    async fn finish(
        &mut self,
        conn: &mut PgConnection,
        ctx: &Ctx,
    ) -> Result<Vec<Problem>, Vec<Problem>> {
        if self.opening.is_empty() {
            return Ok(Vec::new());
        }
        let lines = self
            .opening
            .iter()
            .map(|(product, quantity, value)| OpeningLineInput {
                product_id: *product,
                quantity: quantity.normalized().to_plain_string(),
                unit_cost: (value / quantity)
                    .with_scale_round(4, bigdecimal::RoundingMode::HalfUp)
                    .to_plain_string(),
            })
            .collect();
        obvia_stock_valuation::repository::opening(
            conn,
            &OpeningInput { lines, book: false },
            ctx.user,
        )
        .await
        .map(|_| Vec::new())
        .map_err(|e| {
            let text = match e {
                obvia::tenant::accounting_error::AccountingServiceError::Rule(message) => {
                    message.to_string()
                }
                other => other.to_string(),
            };
            vec![Problem::error(None, text)]
        })
    }
}
