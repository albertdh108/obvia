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

//! The purchase orders on the company database: requests for quotation
//! and orders, vendor prices, settings, receipts and returns, bills. Each
//! function runs in the caller's transaction. Changes lock the order
//! first, then its receipts (the order the bills keep too).

use crate::dto::*;
use crate::engine::{self, LineQuantities, VendorPrice};
use crate::model::*;
use bigdecimal::{BigDecimal, Zero};
use chrono::{Datelike, Days, NaiveDate};
use obvia::common::error::RepositoryError;
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia::tenant::sales::repository::next_document_number;
use serde_json::{Map, Value, json};
use sqlx::{AssertSqlSafe, PgConnection};
use std::collections::HashMap;
use uuid::Uuid;

pub type R<T> = Result<T, E>;

pub const ORDER_CHANGED: &str = "A beszerzési rendelés időközben módosult, töltse be újra";
pub const ONLY_RFQ: &str = "Csak ajánlatkérés módosítható";
pub const NOT_CONFIRMED: &str = "Ez csak visszaigazolt beszerzési rendelésnél lehetséges";
pub const NOT_CONFIRMABLE: &str = "Csak ajánlatkérés igazolható vissza";
pub const NOT_TO_APPROVE: &str = "A beszerzési rendelés nem vár jóváhagyásra";
pub const CANCEL_RECEIVED: &str =
    "A rendeléshez érvényesített bevételezés tartozik; a rendelés nem törölhető";
pub const CANCEL_BILLED: &str =
    "A rendeléshez számla tartozik; előbb azt kell törölni vagy jóváírni";
pub const CANCEL_LOCKED: &str = "Zárolt rendelés nem törölhető; előbb oldja fel a zárolást";
pub const DELETE_NOT_CANCELLED: &str =
    "Beszerzési rendelés csak törlés (sztornó) után távolítható el";
pub const NOT_CANCELLED: &str = "Csak törölt rendelés állítható vissza ajánlatkérésre";
pub const NOT_LOCKED: &str = "A rendelés nincs zárolva";
pub const NOTHING_TO_RECEIVE: &str = "A rendelésen nincs több bevételezendő termék";
pub const NOTHING_TO_BILL: &str = "A rendelésen nincs számlázandó tétel";
pub const EXPENSE_ACCOUNT_REQUIRED: &str =
    "Adjon meg ráfordításszámlát a szállítónál vagy a beszerzési beállításokban";
pub const SUPPLIER_NOT_FOUND: &str = "A szállító nem található";
pub const NOT_A_SUPPLIER: &str = "A partner nincs szállítóként megjelölve";
pub const TAX_UNUSABLE: &str = "Ez az adókulcs nem használható";
pub const NO_LINES: &str = "Legalább egy sor szükséges";
pub const REQUIRED: &str = obvia::common::value_object::ValueObjectError::REQUIRED;
pub const INVALID_NUMBER: &str = "Érvénytelen szám";
pub const QUANTITY_ZERO: &str = "A mennyiség legyen nagyobb nullánál";
pub const GOODS_DECIMALS: &str = "Termék mennyisége legfeljebb 2 tizedesjegy lehet";
pub const PERCENT_TOO_LARGE: &str = "A kedvezmény legfeljebb 100% lehet";
pub const PLANNED_BEFORE_ORDER: &str = "A várható érkezés nem lehet a rendelés dátuma előtt";
pub const POLICY_INVALID: &str = "Ismeretlen számlázási mód";
pub const RECEIPT_CHANGED: &str = "A bevételezés időközben módosult, töltse be újra";
pub const RECEIPT_DONE: &str = "Az érvényesített bevételezés nem módosítható";
pub const NO_WAREHOUSE: &str = "Válasszon raktárt";
pub const WAREHOUSE_NOT_ACTIVE: &str = "A raktár nem található vagy nem aktív";
pub const NO_QUANTITY: &str = "Legalább egy sorban adjon meg mennyiséget";
pub const UNKNOWN_LINE: &str = "Ez a sor nem szerepel a bevételezésen";
pub const TOO_MUCH: &str = "Több, mint amennyi még nyitott: {0}";
pub const NOT_ENOUGH_STOCK: &str = "Nincs elég készlet a raktárban: {0}";
pub const RETURN_ONLY_DONE: &str = "Csak érvényesített bevételezésből lehet visszaküldeni";
pub const NOTHING_TO_RETURN: &str = "Ebből a bevételezésből nincs több visszaküldhető termék";
pub const BILL_NOT_DRAFT: &str = "Csak tervezet számla kapcsolható rendeléshez";
pub const BILL_NOT_INVOICE: &str = "Jóváíró számla nem kapcsolható rendeléshez";
pub const BILL_OTHER_SUPPLIER: &str = "A számla szállítója nem a rendelés szállítója";
pub const BILL_OTHER_ORDER: &str = "A számla már egy másik rendeléshez kapcsolódik";
pub const PRICE_OFF: &str = "Egy számlasor ára a tűréshatáron túl eltér a rendelés árától";
pub const DATES_REVERSED: &str = "A záró dátum nem lehet a kezdő dátum előtt";

/// The reference of the stock movements of receipts and returns.
pub const MOVEMENT_REFERENCE: &str = obvia_stock_valuation::repository::PURCHASE_RECEIPTS;

pub fn db(e: sqlx::Error) -> E {
    E::Repository(RepositoryError::from(e))
}

fn messages(format: &str, value: &str) -> E {
    E::Messages(vec![obvia::common::i18n::tr_format(format, value)])
}

/// A decimal of at most `int` integer and `dec` decimal digits; empty:
/// none.
pub fn decimal(text: &str, int: usize, dec: usize) -> Result<Option<BigDecimal>, &'static str> {
    obvia::tenant::sales::calc::parse_decimal(text, int, dec)
}

fn field(name: &'static str, message: &'static str) -> E {
    E::Fields(json!({ name: message }))
}

// -------------------------------------------------------------- settings

pub async fn settings(conn: &mut PgConnection) -> R<PurchaseSettings> {
    sqlx::query_as(
        "SELECT bill_policy, lock_confirmed, approval_enabled, approval_amount,
                price_tolerance_percent, price_tolerance_block, expense_account_id, updated_at
         FROM purchase_settings",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

pub const APPROVAL_SETTINGS: &str =
    "A beszerzési rendelések jóváhagyását csak az módosíthatja, aki jóváhagyhat";

/// Whether `input` changes the approval of orders (on or off, or the
/// amount): only for who holds `purchase_orders.approve` (decision 31).
pub fn approval_changes(current: &PurchaseSettings, input: &SettingsInput) -> bool {
    let amount = decimal(&input.approval_amount, 13, 2)
        .ok()
        .flatten()
        .unwrap_or_default();
    current.approval_enabled != input.approval_enabled
        || (input.approval_enabled && current.approval_amount != amount)
}

pub async fn save_settings(conn: &mut PgConnection, input: &SettingsInput) -> R<PurchaseSettings> {
    if !matches!(input.bill_policy.as_str(), "received" | "ordered") {
        return Err(field("bill_policy", POLICY_INVALID));
    }
    let amount = decimal(&input.approval_amount, 13, 2)
        .map_err(|m| field("approval_amount", m))?
        .unwrap_or_default();
    let tolerance = decimal(&input.price_tolerance_percent, 3, 2)
        .map_err(|m| field("price_tolerance_percent", m))?
        .unwrap_or_default();
    if amount < BigDecimal::zero() {
        return Err(field("approval_amount", INVALID_NUMBER));
    }
    if tolerance < BigDecimal::zero() || tolerance > 100 {
        return Err(field("price_tolerance_percent", INVALID_NUMBER));
    }
    sqlx::query(
        "UPDATE purchase_settings SET bill_policy = $1, lock_confirmed = $2,
             approval_enabled = $3, approval_amount = $4, price_tolerance_percent = $5,
             price_tolerance_block = $6, expense_account_id = $7, updated_at = now()",
    )
    .bind(&input.bill_policy)
    .bind(input.lock_confirmed)
    .bind(input.approval_enabled)
    .bind(&amount)
    .bind(&tolerance)
    .bind(input.price_tolerance_block)
    .bind(input.expense_account_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    settings(conn).await
}

/// A unit cost of the order currency in company currency, four decimals.
pub fn company_unit_cost(unit_price: &BigDecimal, rate: &BigDecimal) -> BigDecimal {
    if rate == &BigDecimal::from(1) {
        return unit_price.clone();
    }
    obvia::tenant::document_currency::convert(unit_price, rate, 4)
}

/// The company's currency: the pack's; euro without a pack.
pub async fn company_currency(conn: &mut PgConnection) -> R<String> {
    obvia::tenant::document_currency::company_currency(conn)
        .await
        .map_err(E::Repository)
}

// ---------------------------------------------------------- vendor prices

const PRICE_SELECT: &str = "SELECT sp.id, sp.supplier_id, c.name AS supplier_name, sp.product_id,
        pr.name AS product_name, sp.vendor_code, sp.vendor_name, sp.min_qty, sp.price,
        sp.discount_percent, sp.currency_code, sp.date_start, sp.date_end, sp.delay_days,
        sp.sequence, sp.updated_at
     FROM purchase_supplier_prices sp
     JOIN customers c ON c.id = sp.supplier_id
     JOIN products pr ON pr.id = sp.product_id";

pub async fn supplier_prices(
    conn: &mut PgConnection,
    query: &PricesQuery,
) -> R<Vec<SupplierPrice>> {
    sqlx::query_as(AssertSqlSafe(format!(
        "{PRICE_SELECT}
         WHERE ($1::uuid IS NULL OR sp.supplier_id = $1) AND ($2::uuid IS NULL OR sp.product_id = $2)
         ORDER BY pr.name, c.name, sp.sequence, sp.min_qty DESC, sp.price LIMIT 1000"
    )))
    .bind(query.supplier_id)
    .bind(query.product_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

pub async fn supplier_price(conn: &mut PgConnection, id: Uuid) -> R<SupplierPrice> {
    sqlx::query_as(AssertSqlSafe(format!("{PRICE_SELECT} WHERE sp.id = $1")))
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
}

async fn check_supplier(conn: &mut PgConnection, id: Uuid) -> R<(Option<String>, Option<i32>)> {
    let row: Option<(bool, Option<String>, Option<i32>)> = sqlx::query_as(
        "SELECT is_supplier, language, payment_days FROM customers
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match row {
        None => Err(field("supplier_id", SUPPLIER_NOT_FOUND)),
        Some((false, _, _)) => Err(field("supplier_id", NOT_A_SUPPLIER)),
        Some((true, language, days)) => Ok((language, days)),
    }
}

pub async fn save_supplier_price(
    conn: &mut PgConnection,
    input: &SupplierPriceInput,
    sub: Uuid,
) -> R<SupplierPrice> {
    check_supplier(conn, input.supplier_id).await?;
    let mut errors = Map::new();
    let mut number = |name: &str, text: &str, int, dec| match decimal(text, int, dec) {
        Ok(v) => v.unwrap_or_default(),
        Err(m) => {
            errors.insert(name.into(), m.into());
            BigDecimal::zero()
        }
    };
    let min_qty = number("min_qty", &input.min_qty, 12, 3);
    let discount = number("discount_percent", &input.discount_percent, 3, 2);
    let price = match decimal(&input.price, 11, 4) {
        Ok(Some(p)) => p,
        Ok(None) => {
            errors.insert("price".into(), REQUIRED.into());
            BigDecimal::zero()
        }
        Err(m) => {
            errors.insert("price".into(), m.into());
            BigDecimal::zero()
        }
    };
    if discount > 100 {
        errors.insert("discount_percent".into(), PERCENT_TOO_LARGE.into());
    }
    if let (Some(start), Some(end)) = (input.date_start, input.date_end)
        && end < start
    {
        errors.insert("date_end".into(), DATES_REVERSED.into());
    }
    if !errors.is_empty() {
        return Err(E::Fields(Value::Object(errors)));
    }
    let currency = match input.currency_code.trim() {
        "" => company_currency(conn).await?,
        code => code.to_ascii_uppercase(),
    };
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO purchase_supplier_prices (id, supplier_id, product_id, vendor_code, vendor_name,
             min_qty, price, discount_percent, currency_code, date_start, date_end, delay_days,
             sequence, created_by_id)
         VALUES (coalesce($1, uuidv7()), $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
         ON CONFLICT (id) DO UPDATE SET supplier_id = $2, product_id = $3, vendor_code = $4,
             vendor_name = $5, min_qty = $6, price = $7, discount_percent = $8,
             currency_code = $9, date_start = $10,
             date_end = $11, delay_days = $12, sequence = $13, updated_at = now()
         RETURNING id",
    )
    .bind(input.id)
    .bind(input.supplier_id)
    .bind(input.product_id)
    .bind(input.vendor_code.trim().chars().take(100).collect::<String>())
    .bind(input.vendor_name.trim().chars().take(255).collect::<String>())
    .bind(&min_qty)
    .bind(&price)
    .bind(&discount)
    .bind(&currency)
    .bind(input.date_start)
    .bind(input.date_end)
    .bind(input.delay_days.unwrap_or(0).clamp(0, 3650))
    .bind(input.sequence.unwrap_or(1))
    .bind(sub)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    supplier_price(conn, id).await
}

pub async fn delete_supplier_price(conn: &mut PgConnection, id: Uuid) -> R<()> {
    let done = sqlx::query("DELETE FROM purchase_supplier_prices WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    if done.rows_affected() == 0 {
        return Err(db(sqlx::Error::RowNotFound));
    }
    Ok(())
}

/// The price of a new line (Odoo: the line's vendor, else the product's
/// cost): unit price, discount, planned date and the vendor's name.
#[allow(clippy::type_complexity)]
pub async fn propose_price(
    conn: &mut PgConnection,
    supplier_id: Uuid,
    product_id: Uuid,
    quantity: &BigDecimal,
    date: NaiveDate,
    currency: Option<&str>,
) -> R<PriceProposal> {
    let company = company_currency(conn).await?;
    let currency = currency.map(str::to_string).unwrap_or(company.clone());
    let rows: Vec<(
        Uuid,
        Uuid,
        Uuid,
        BigDecimal,
        BigDecimal,
        BigDecimal,
        Option<NaiveDate>,
        Option<NaiveDate>,
        i32,
        i32,
        String,
    )> = sqlx::query_as(
        "SELECT id, supplier_id, product_id, min_qty, price, discount_percent, date_start,
                    date_end, delay_days, sequence, vendor_name
             FROM purchase_supplier_prices
             WHERE supplier_id = $1 AND product_id = $2 AND currency_code = $3",
    )
    .bind(supplier_id)
    .bind(product_id)
    .bind(&currency)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let prices: Vec<VendorPrice> = rows
        .iter()
        .map(|r| VendorPrice {
            id: r.0,
            supplier_id: r.1,
            product_id: r.2,
            min_qty: r.3.clone(),
            price: r.4.clone(),
            discount_percent: r.5.clone(),
            date_start: r.6,
            date_end: r.7,
            delay_days: r.8,
            sequence: r.9,
        })
        .collect();
    if let Some(p) = engine::select_price(&prices, supplier_id, product_id, quantity, date) {
        let name = rows
            .iter()
            .find(|r| r.0 == p.id)
            .map(|r| r.10.clone())
            .filter(|n| !n.is_empty());
        return Ok(PriceProposal {
            unit_price: p.price.clone(),
            discount_percent: p.discount_percent.clone(),
            planned_date: date
                .checked_add_days(Days::new(u64::try_from(p.delay_days.max(0)).unwrap_or(0)))
                .unwrap_or(date),
            supplier_price_id: Some(p.id),
            description: name,
        });
    }
    // No vendor price: the product's cost of the stock valuation, in the
    // order currency at the rate of the day (none without a rate).
    let mut cost: Option<BigDecimal> =
        sqlx::query_scalar("SELECT cost FROM stock_valuation_products WHERE product_id = $1")
            .bind(product_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    if currency != company {
        let rate = obvia::tenant::document_currency::indicative_rate(conn, &currency, date)
            .await
            .map_err(E::Repository)?;
        cost = match (cost, rate) {
            (Some(cost), Some((rate, _))) => Some(obvia::tenant::document_currency::to_document(
                &cost, &rate, 4,
            )),
            _ => None,
        };
    }
    Ok(PriceProposal {
        unit_price: cost.unwrap_or_default(),
        discount_percent: BigDecimal::zero(),
        planned_date: date,
        supplier_price_id: None,
        description: None,
    })
}

// ----------------------------------------------------------------- orders

pub fn order_number_sql(alias: &str) -> String {
    format!(
        "'P' || {alias}.year || '/' || lpad({alias}.number::TEXT, greatest(5, length({alias}.number::TEXT)), '0')"
    )
}

/// The list row of an order, with the statuses computed by the rules of
/// `engine::receipt_status` and `engine::billing_status`.
pub fn order_select() -> String {
    format!(
        "SELECT o.id, o.number, o.year, {num} AS display_number,
            o.supplier_id, c.name AS supplier_name, c.email AS supplier_email,
            o.order_date, o.planned_date, o.vendor_reference, o.payment_days,
            o.currency_code::text AS currency_code, o.currency_rate, o.currency_rate_date,
            o.currency_rate_manual, o.language, o.warehouse_id, w.name AS warehouse_name, o.status,
            CASE WHEN o.status IN ('purchase', 'done') THEN 'order'
                 WHEN o.status = 'cancel' THEN 'cancel' ELSE 'rfq' END AS stage,
            CASE WHEN NOT EXISTS (SELECT 1 FROM purchase_receipts r
                                  WHERE r.purchase_order_id = o.id AND r.kind = 'receipt') THEN NULL
                 WHEN NOT EXISTS (SELECT 1 FROM purchase_receipts r WHERE r.purchase_order_id = o.id
                                    AND r.kind = 'receipt' AND r.status = 'ready') THEN 'full'
                 WHEN EXISTS (SELECT 1 FROM purchase_receipts r WHERE r.purchase_order_id = o.id
                                AND r.kind = 'receipt' AND r.status = 'done') THEN 'partial'
                 ELSE 'pending' END AS receipt_status,
            CASE WHEN o.status NOT IN ('purchase', 'done') THEN 'no'
                 WHEN EXISTS (SELECT 1 FROM purchase_order_line_quantities q
                              WHERE q.purchase_order_id = o.id
                                AND CASE WHEN q.bill_policy = 'received' THEN q.received
                                         ELSE q.quantity END <> q.billed) THEN 'to_bill'
                 WHEN EXISTS (SELECT 1 FROM purchase_invoices pi
                              WHERE pi.purchase_order_id = o.id) THEN 'billed'
                 ELSE 'no' END AS billing_status,
            o.notes, o.confirmed_at,
            coalesce(u.last_name || ' ' || u.first_name, '') AS created_by,
            o.created_at, o.updated_at,
            t.total_net, t.total_vat, (t.total_net + t.total_vat)::NUMERIC(15, 2) AS total
         FROM purchase_orders o
         JOIN customers c ON c.id = o.supplier_id
         LEFT JOIN warehouses w ON w.id = o.warehouse_id
         LEFT JOIN users u ON u.id = o.created_by_id
         LEFT JOIN LATERAL (
             SELECT coalesce(sum(g.base), 0)::NUMERIC(15, 2) AS total_net,
                    coalesce(sum(g.vat), 0)::NUMERIC(15, 2) AS total_vat
             FROM (SELECT sum(l.net) AS base, round(sum(l.net) * coalesce(l.vat_rate, 0) / 100, 2) AS vat
                   FROM purchase_order_lines l WHERE l.purchase_order_id = o.id
                   GROUP BY l.tax_id, l.vat_rate) g
         ) t ON TRUE",
        num = order_number_sql("o")
    )
}

pub async fn order_head(conn: &mut PgConnection, id: Uuid) -> R<OrderHead> {
    sqlx::query_as(AssertSqlSafe(format!(
        "SELECT * FROM ({}) d WHERE d.id = $1",
        order_select()
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

pub async fn order_lines(conn: &mut PgConnection, id: Uuid, status: &str) -> R<Vec<OrderLine>> {
    let mut lines: Vec<OrderLine> = sqlx::query_as(
        "SELECT l.id, l.line_no, l.product_id, l.description, l.quantity, l.unit_price,
                l.discount_percent, l.tax_id, l.tax_label, l.vat_rate, l.net, l.planned_date,
                l.bill_policy, q.received, q.billed, 0::NUMERIC AS to_bill
         FROM purchase_order_lines l JOIN purchase_order_line_quantities q ON q.id = l.id
         WHERE l.purchase_order_id = $1 ORDER BY l.line_no",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for line in &mut lines {
        line.to_bill = engine::to_bill(status, &quantities(line));
    }
    Ok(lines)
}

pub fn quantities(line: &OrderLine) -> LineQuantities {
    LineQuantities {
        quantity: line.quantity.clone(),
        received: line.received.clone(),
        billed: line.billed.clone(),
        bill_policy: line.bill_policy.clone(),
    }
}

pub async fn order_full(conn: &mut PgConnection, id: Uuid, may_approve: bool) -> R<OrderFull> {
    let order = order_head(conn, id).await?;
    let lines = order_lines(conn, id, &order.status).await?;
    let vat_breakdown: Vec<OrderVat> = sqlx::query_as(
        "SELECT l.tax_id, min(l.tax_label) AS description, l.vat_rate AS rate,
                sum(l.net)::NUMERIC(15, 2) AS base,
                round(sum(l.net) * coalesce(l.vat_rate, 0) / 100, 2)::NUMERIC(15, 2) AS vat
         FROM purchase_order_lines l WHERE l.purchase_order_id = $1
         GROUP BY l.tax_id, l.vat_rate ORDER BY l.vat_rate NULLS FIRST",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let receipts: Vec<LinkedDocument> = sqlx::query_as(
        "SELECT r.id, r.kind,
                CASE WHEN r.number IS NULL THEN NULL
                     ELSE CASE WHEN r.kind = 'return' THEN 'RR' ELSE 'R' END || r.year || '/'
                          || lpad(r.number::TEXT, greatest(5, length(r.number::TEXT)), '0') END
                    AS display_number,
                r.status, r.done_date AS date
         FROM purchase_receipts r WHERE r.purchase_order_id = $1 ORDER BY r.created_at",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let bills: Vec<LinkedDocument> = sqlx::query_as(
        "SELECT p.id, p.kind,
                CASE WHEN p.number IS NULL THEN NULL
                     ELSE j.code || '/' || p.year || '/' || lpad(p.number::TEXT, greatest(5, length(p.number::TEXT)), '0') END
                    AS display_number,
                p.status, p.invoice_date AS date
         FROM purchase_invoices p
         LEFT JOIN accounting_entries e ON e.id = p.journal_entry_id
         LEFT JOIN accounting_journals j ON j.id = e.journal_id
         WHERE p.purchase_order_id = $1 ORDER BY p.created_at",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let s = settings(conn).await?;
    let approval_needed = matches!(order.status.as_str(), "draft" | "sent" | "to_approve")
        && engine::needs_approval(
            s.approval_enabled,
            &s.approval_amount,
            &order.total,
            may_approve,
        );
    Ok(OrderFull {
        order,
        lines,
        vat_breakdown,
        receipts,
        bills,
        approval_needed,
    })
}

/// Locks the order and gives its status and version.
async fn lock_order(
    conn: &mut PgConnection,
    id: Uuid,
) -> R<(String, chrono::DateTime<chrono::Utc>)> {
    sqlx::query_as("SELECT status, updated_at FROM purchase_orders WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
}

/// A line ready to be stored.
struct LineRow {
    product_id: Option<Uuid>,
    description: String,
    quantity: BigDecimal,
    unit_price: BigDecimal,
    discount_percent: BigDecimal,
    tax_id: Uuid,
    net: BigDecimal,
    planned_date: NaiveDate,
    bill_policy: String,
}

/// The only active warehouse, if there is exactly one.
async fn only_warehouse(conn: &mut PgConnection) -> R<Option<Uuid>> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM warehouses WHERE deleted_at IS NULL AND status = 'active' LIMIT 2",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok((ids.len() == 1).then(|| ids[0]))
}

async fn warehouse_active(conn: &mut PgConnection, id: Uuid) -> R<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM warehouses
                        WHERE id = $1 AND deleted_at IS NULL AND status = 'active')",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

/// Checks and completes the lines of an order (vendor price, tax of the
/// product, planned date, bill control).
async fn complete_lines(
    conn: &mut PgConnection,
    input: &OrderInput,
    order_date: NaiveDate,
    planned_date: NaiveDate,
) -> R<Vec<LineRow>> {
    if input.lines.is_empty() {
        return Err(E::Rule(NO_LINES));
    }
    let defaults = settings(conn).await?;
    // The currency of the prices: as sent, else the stored order's.
    let currency: Option<String> = match input.currency_code.trim() {
        "" => match input.id {
            Some(id) => {
                sqlx::query_scalar("SELECT currency_code::text FROM purchase_orders WHERE id = $1")
                    .bind(id)
                    .fetch_optional(&mut *conn)
                    .await
                    .map_err(db)?
            }
            None => None,
        },
        code => Some(code.to_ascii_uppercase()),
    };
    let mut rows = Vec::new();
    let mut errors: Vec<Value> = Vec::new();
    for line in &input.lines {
        let mut error = Map::new();
        let mut description = line.description.trim().to_string();
        let quantity = match decimal(&line.quantity, 12, 3) {
            Ok(Some(q)) if q > BigDecimal::zero() => Some(q),
            Ok(Some(_)) => {
                error.insert("quantity".into(), QUANTITY_ZERO.into());
                None
            }
            Ok(None) => {
                error.insert("quantity".into(), REQUIRED.into());
                None
            }
            Err(m) => {
                error.insert("quantity".into(), m.into());
                None
            }
        };
        if let (Some(q), Some(_)) = (&quantity, line.product_id)
            && *q != q.round(2)
        {
            error.insert("quantity".into(), GOODS_DECIMALS.into());
        }
        let mut proposal = None;
        if let (Some(product), Some(q)) = (line.product_id, &quantity) {
            proposal = Some(
                propose_price(
                    conn,
                    input.supplier_id,
                    product,
                    q,
                    order_date,
                    currency.as_deref(),
                )
                .await?,
            );
        }
        let unit_price = match decimal(&line.unit_price, 11, 4) {
            Ok(Some(p)) => Some(p),
            Ok(None) => Some(
                proposal
                    .as_ref()
                    .map(|p| p.unit_price.clone())
                    .unwrap_or_default(),
            ),
            Err(m) => {
                error.insert("unit_price".into(), m.into());
                None
            }
        };
        let discount = match decimal(&line.discount_percent, 3, 2) {
            Ok(Some(d)) if d > 100 => {
                error.insert("discount_percent".into(), PERCENT_TOO_LARGE.into());
                None
            }
            Ok(Some(d)) => Some(d),
            // The vendor's discount only with the vendor's price.
            Ok(None) if line.unit_price.trim().is_empty() => Some(
                proposal
                    .as_ref()
                    .map(|p| p.discount_percent.clone())
                    .unwrap_or_default(),
            ),
            Ok(None) => Some(BigDecimal::zero()),
            Err(m) => {
                error.insert("discount_percent".into(), m.into());
                None
            }
        };
        if description.is_empty() {
            if let Some(product) = line.product_id {
                let name: Option<String> =
                    sqlx::query_scalar("SELECT name FROM products WHERE id = $1")
                        .bind(product)
                        .fetch_optional(&mut *conn)
                        .await
                        .map_err(db)?;
                description = proposal
                    .as_ref()
                    .and_then(|p| p.description.clone())
                    .or(name)
                    .unwrap_or_default();
            }
            if description.is_empty() {
                error.insert("description".into(), REQUIRED.into());
            }
        }
        let tax_id = match line.tax_id {
            Some(t) => Some(t),
            None => match line.product_id {
                Some(product) => sqlx::query_scalar::<_, Option<Uuid>>(
                    "SELECT default_tax_id FROM products WHERE id = $1",
                )
                .bind(product)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?
                .flatten(),
                None => None,
            },
        };
        let tax_id = match tax_id {
            None => {
                error.insert("tax_id".into(), REQUIRED.into());
                None
            }
            Some(t) => {
                let usable: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM taxes WHERE id = $1 AND deleted_at IS NULL
                                    AND status = 'active')",
                )
                .bind(t)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
                if !usable {
                    error.insert("tax_id".into(), TAX_UNUSABLE.into());
                }
                Some(t)
            }
        };
        let bill_policy = match (line.bill_policy.trim(), line.product_id) {
            (_, None) => "ordered".to_string(),
            ("", Some(_)) => defaults.bill_policy.clone(),
            (p @ ("received" | "ordered"), Some(_)) => p.to_string(),
            _ => {
                error.insert("bill_policy".into(), POLICY_INVALID.into());
                String::new()
            }
        };
        let line_planned = line
            .planned_date
            .or_else(|| {
                proposal
                    .as_ref()
                    .filter(|p| p.supplier_price_id.is_some() && p.planned_date > planned_date)
                    .map(|p| p.planned_date)
            })
            .unwrap_or(planned_date);
        if line_planned < order_date {
            error.insert("planned_date".into(), PLANNED_BEFORE_ORDER.into());
        }
        if description.chars().count() > 500 {
            description = description.chars().take(500).collect();
        }
        match (quantity, unit_price, discount, tax_id) {
            (Some(quantity), Some(unit_price), Some(discount_percent), Some(tax_id))
                if error.is_empty() =>
            {
                let net = engine::line_net(&quantity, &unit_price, &discount_percent);
                rows.push(LineRow {
                    product_id: line.product_id,
                    description,
                    quantity,
                    unit_price,
                    discount_percent,
                    tax_id,
                    net,
                    planned_date: line_planned,
                    bill_policy,
                });
                errors.push(Value::Null);
            }
            _ => errors.push(Value::Object(error)),
        }
    }
    if errors.iter().any(|e| !e.is_null()) {
        return Err(E::Fields(json!({ "line_errors": errors })));
    }
    Ok(rows)
}

async fn insert_lines(conn: &mut PgConnection, order_id: Uuid, rows: &[LineRow]) -> R<()> {
    for (i, row) in rows.iter().enumerate() {
        sqlx::query(
            "INSERT INTO purchase_order_lines (purchase_order_id, line_no, product_id, description,
                 quantity, unit_price, discount_percent, tax_id, vat_rate, tax_label, net,
                 planned_date, bill_policy)
             SELECT $1, $2, $3, $4, $5, $6, $7, t.id,
                    CASE WHEN t.is_rate_applicable THEN t.rate END, t.description, $9, $10, $11
             FROM taxes t WHERE t.id = $8",
        )
        .bind(order_id)
        .bind(i32::try_from(i + 1).unwrap_or(i32::MAX))
        .bind(row.product_id)
        .bind(&row.description)
        .bind(&row.quantity)
        .bind(&row.unit_price)
        .bind(&row.discount_percent)
        .bind(row.tax_id)
        .bind(&row.net)
        .bind(row.planned_date)
        .bind(&row.bill_policy)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Creates a request for quotation (it gets its number now, as in Odoo)
/// or replaces header and lines of one.
pub async fn save_order(
    conn: &mut PgConnection,
    input: &OrderInput,
    today: NaiveDate,
    sub: Uuid,
) -> R<Uuid> {
    let (supplier_language, supplier_days) = check_supplier(conn, input.supplier_id).await?;
    let order_date = input.order_date.unwrap_or(today);
    let planned_date = input.planned_date.unwrap_or(order_date);
    if planned_date < order_date {
        return Err(field("planned_date", PLANNED_BEFORE_ORDER));
    }
    if let Some(w) = input.warehouse_id
        && !warehouse_active(conn, w).await?
    {
        return Err(field("warehouse_id", WAREHOUSE_NOT_ACTIVE));
    }
    let language = match input.language.trim() {
        l @ ("nl" | "en" | "fr" | "hu") => l.to_string(),
        _ => match supplier_language {
            Some(l) => l,
            None => sqlx::query_scalar::<_, String>(
                "SELECT language FROM invoicing_settings ORDER BY id LIMIT 1",
            )
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .unwrap_or_else(|| "nl".to_string()),
        },
    };
    let payment_days = input
        .payment_days
        .or(supplier_days)
        .map(|d| d.clamp(0, 365));
    let vendor_reference: String = input.vendor_reference.trim().chars().take(100).collect();
    let notes: String = input.notes.trim().chars().take(4000).collect();
    let rows = complete_lines(conn, input, order_date, planned_date).await?;
    let warehouse_id = match input.warehouse_id {
        Some(w) => Some(w),
        None => only_warehouse(conn).await?,
    };
    let id = match input.id {
        None => {
            let year = order_date.year();
            let number = next_document_number(conn, "purchase_order", year)
                .await
                .map_err(E::Repository)?;
            let currency = company_currency(conn).await?;
            sqlx::query_scalar(
                "INSERT INTO purchase_orders (number, year, supplier_id, order_date, planned_date,
                     vendor_reference, payment_days, currency_code, language, warehouse_id, notes,
                     created_by_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) RETURNING id",
            )
            .bind(number)
            .bind(year)
            .bind(input.supplier_id)
            .bind(order_date)
            .bind(planned_date)
            .bind(&vendor_reference)
            .bind(payment_days)
            .bind(&currency)
            .bind(&language)
            .bind(warehouse_id)
            .bind(&notes)
            .bind(sub)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?
        }
        Some(id) => {
            let (status, _) = lock_order(conn, id).await?;
            if !matches!(status.as_str(), "draft" | "sent") {
                return Err(E::Rule(ONLY_RFQ));
            }
            sqlx::query(
                "UPDATE purchase_orders SET supplier_id = $2, order_date = $3, planned_date = $4,
                     vendor_reference = $5, payment_days = $6, language = $7, warehouse_id = $8,
                     notes = $9, updated_at = clock_timestamp()
                 WHERE id = $1",
            )
            .bind(id)
            .bind(input.supplier_id)
            .bind(order_date)
            .bind(planned_date)
            .bind(&vendor_reference)
            .bind(payment_days)
            .bind(&language)
            .bind(warehouse_id)
            .bind(&notes)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            sqlx::query("DELETE FROM purchase_order_lines WHERE purchase_order_id = $1")
                .bind(id)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            id
        }
    };
    insert_lines(conn, id, &rows).await?;
    let mut fields = Map::new();
    let currency = obvia::tenant::document_currency::parse_currency_input(
        &input.currency_code,
        &input.currency_rate,
        &mut fields,
    );
    if !fields.is_empty() {
        return Err(E::Fields(Value::Object(fields)));
    }
    obvia::tenant::document_currency::store_draft(
        conn,
        obvia::tenant::document_currency::DocumentTable::PurchaseOrders,
        id,
        order_date,
        &currency,
    )
    .await
    .map_err(rule_or_db)?;
    Ok(id)
}

/// A rule of the core (a currency the company cannot use) as a rule of
/// this module.
fn rule_or_db(e: obvia::common::error::RepositoryError) -> E {
    match e {
        obvia::common::error::RepositoryError::VatRule(m) => E::Rule(m),
        e => E::Repository(e),
    }
}

/// Deletes a cancelled order (Odoo: an order is cancelled before it is
/// deleted).
pub async fn delete_order(conn: &mut PgConnection, id: Uuid) -> R<()> {
    let (status, _) = lock_order(conn, id).await?;
    if status != "cancel" {
        return Err(E::Rule(DELETE_NOT_CANCELLED));
    }
    let linked: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM purchase_invoices WHERE purchase_order_id = $1)
             OR EXISTS (SELECT 1 FROM purchase_receipts WHERE purchase_order_id = $1)",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if linked {
        return Err(E::Rule(CANCEL_BILLED));
    }
    sqlx::query("DELETE FROM purchase_orders WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(())
}

/// Marks a request for quotation sent (Odoo: RFQ Sent after e-mailing it).
pub async fn mark_sent(conn: &mut PgConnection, id: Uuid) -> R<()> {
    sqlx::query(
        "UPDATE purchase_orders SET status = 'sent', updated_at = clock_timestamp()
         WHERE id = $1 AND status = 'draft'",
    )
    .bind(id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Confirms a request for quotation (Odoo `button_confirm`): a purchase
/// order (locked at once with the setting), or to approve when the
/// amount needs an approval the user cannot give. The receipt of the
/// goods is made with the order.
pub async fn confirm(
    conn: &mut PgConnection,
    input: &VersionInput,
    may_approve: bool,
    today: NaiveDate,
    sub: Uuid,
) -> R<()> {
    let (status, updated_at) = lock_order(conn, input.id).await?;
    if !matches!(status.as_str(), "draft" | "sent") {
        return Err(E::Rule(NOT_CONFIRMABLE));
    }
    if updated_at != input.updated_at {
        return Err(E::Conflict(ORDER_CHANGED));
    }
    let head = order_head(conn, input.id).await?;
    let lines: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM purchase_order_lines WHERE purchase_order_id = $1",
    )
    .bind(input.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if lines == 0 {
        return Err(E::Rule(NO_LINES));
    }
    let s = settings(conn).await?;
    if engine::needs_approval(
        s.approval_enabled,
        &s.approval_amount,
        &head.total,
        may_approve,
    ) {
        sqlx::query(
            "UPDATE purchase_orders SET status = 'to_approve', updated_at = clock_timestamp()
             WHERE id = $1",
        )
        .bind(input.id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        return Ok(());
    }
    approve_now(conn, input.id, s.lock_confirmed, None, today, sub).await
}

/// Approves an order waiting for approval (Odoo `button_approve`).
pub async fn approve(
    conn: &mut PgConnection,
    input: &VersionInput,
    today: NaiveDate,
    sub: Uuid,
) -> R<()> {
    let (status, updated_at) = lock_order(conn, input.id).await?;
    if status != "to_approve" {
        return Err(E::Rule(NOT_TO_APPROVE));
    }
    if updated_at != input.updated_at {
        return Err(E::Conflict(ORDER_CHANGED));
    }
    let lock = settings(conn).await?.lock_confirmed;
    approve_now(conn, input.id, lock, Some(sub), today, sub).await
}

async fn approve_now(
    conn: &mut PgConnection,
    id: Uuid,
    lock: bool,
    approved_by: Option<Uuid>,
    today: NaiveDate,
    sub: Uuid,
) -> R<()> {
    // The rate of the order date (or the agreed one) is fixed now: the
    // receipts value the goods at it (docs/currency.md).
    let order_date: NaiveDate =
        sqlx::query_scalar("SELECT order_date FROM purchase_orders WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    if let obvia::tenant::document_currency::Resolved::Refused(message) =
        obvia::tenant::document_currency::finalize_currency(
            conn,
            obvia::tenant::document_currency::DocumentTable::PurchaseOrders,
            id,
            order_date,
        )
        .await
        .map_err(E::Repository)?
    {
        return Err(E::Rule(message));
    }
    sqlx::query(
        "UPDATE purchase_orders SET status = $2, confirmed_at = now(), approved_by_id = $3,
             updated_at = clock_timestamp()
         WHERE id = $1",
    )
    .bind(id)
    .bind(if lock { "done" } else { "purchase" })
    .bind(approved_by)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    create_receipt(conn, id, None, today, sub).await?;
    Ok(())
}

/// Cancels an order (Odoo `button_cancel`): refused with a validated
/// receipt or a bill; its ready receipts are deleted.
pub async fn cancel(conn: &mut PgConnection, id: Uuid) -> R<()> {
    let (status, _) = lock_order(conn, id).await?;
    match status.as_str() {
        "cancel" => return Ok(()),
        "done" => return Err(E::Rule(CANCEL_LOCKED)),
        _ => {}
    }
    let (received, billed): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM purchase_receipts WHERE purchase_order_id = $1 AND status = 'done'),
                EXISTS (SELECT 1 FROM purchase_invoices WHERE purchase_order_id = $1
                          AND status <> 'draft')",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if received {
        return Err(E::Rule(CANCEL_RECEIVED));
    }
    if billed {
        return Err(E::Rule(CANCEL_BILLED));
    }
    sqlx::query("DELETE FROM purchase_receipts WHERE purchase_order_id = $1 AND status = 'ready'")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    sqlx::query(
        "UPDATE purchase_orders SET status = 'cancel', updated_at = clock_timestamp() WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// A cancelled order back to a request for quotation (Odoo `button_draft`).
pub async fn set_draft(conn: &mut PgConnection, id: Uuid) -> R<()> {
    let (status, _) = lock_order(conn, id).await?;
    if status != "cancel" {
        return Err(E::Rule(NOT_CANCELLED));
    }
    sqlx::query(
        "UPDATE purchase_orders SET status = 'draft', confirmed_at = NULL, approved_by_id = NULL,
             updated_at = clock_timestamp()
         WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Locks (Odoo `button_done`) or unlocks (`button_unlock`) a confirmed
/// order.
pub async fn set_locked(conn: &mut PgConnection, id: Uuid, locked: bool) -> R<()> {
    let (status, _) = lock_order(conn, id).await?;
    let (from, to) = if locked {
        ("purchase", "done")
    } else {
        ("done", "purchase")
    };
    if status != from {
        return Err(E::Rule(if locked { NOT_CONFIRMED } else { NOT_LOCKED }));
    }
    sqlx::query(
        "UPDATE purchase_orders SET status = $2, updated_at = clock_timestamp() WHERE id = $1",
    )
    .bind(id)
    .bind(to)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

pub async fn counts(conn: &mut PgConnection) -> R<OrderCounts> {
    let (to_bill, to_approve): (i64, i64) = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT count(*) FILTER (WHERE d.billing_status = 'to_bill'),
                count(*) FILTER (WHERE d.status = 'to_approve')
         FROM ({}) d",
        order_select()
    )))
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let price_differences: i64 =
        sqlx::query_scalar("SELECT count(*) FROM purchase_price_difference_failures")
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    Ok(OrderCounts {
        to_bill,
        to_approve,
        price_differences,
    })
}

// --------------------------------------------------------------- receipts

pub fn receipt_select() -> String {
    format!(
        "SELECT r.id, r.kind,
            CASE WHEN r.number IS NULL THEN NULL
                 ELSE CASE WHEN r.kind = 'return' THEN 'RR' ELSE 'R' END || r.year || '/'
                      || lpad(r.number::TEXT, greatest(5, length(r.number::TEXT)), '0') END
                AS display_number,
            r.purchase_order_id, {num} AS order_display_number,
            o.supplier_id, c.name AS supplier_name, r.origin_id,
            CASE WHEN og.number IS NULL THEN NULL
                 ELSE 'R' || og.year || '/' || lpad(og.number::TEXT, greatest(5, length(og.number::TEXT)), '0') END
                AS origin_display_number,
            r.warehouse_id, w.name AS warehouse_name, r.planned_date, r.done_date, r.status, r.notes,
            CASE WHEN r.status <> 'ready' THEN 'all'
                 ELSE 'all open'
                     || CASE WHEN r.planned_date <= current_date THEN ' today' ELSE '' END
                     || CASE WHEN r.planned_date <= date_trunc('week', current_date)::date + 6
                             THEN ' week' ELSE '' END
            END AS agenda,
            r.validated_at, r.created_at, r.updated_at
         FROM purchase_receipts r
         JOIN purchase_orders o ON o.id = r.purchase_order_id
         JOIN customers c ON c.id = o.supplier_id
         LEFT JOIN purchase_receipts og ON og.id = r.origin_id
         LEFT JOIN warehouses w ON w.id = r.warehouse_id",
        num = order_number_sql("o")
    )
}

/// The lines of a receipt with what may still be received (or sent back)
/// besides this receipt (and the other ready receipts of the order).
async fn receipt_lines(conn: &mut PgConnection, id: Uuid) -> R<Vec<ReceiptLine>> {
    let rows: Vec<ReceiptLineRow> = sqlx::query_as(
        "SELECT rl.id, rl.line_no, rl.purchase_order_line_id, rl.origin_line_id, rl.product_id,
                rl.description, rl.quantity, ol.quantity AS ordered,
                CASE WHEN r.kind = 'receipt'
                     THEN q.received - CASE WHEN r.status = 'done' THEN rl.quantity ELSE 0 END
                          -- and what other ready receipts of the line hold,
                          -- so the receipts together never pass the order
                          + coalesce((SELECT sum(x.quantity) FROM purchase_receipt_lines x
                                      JOIN purchase_receipts xr ON xr.id = x.receipt_id
                                      WHERE x.purchase_order_line_id = rl.purchase_order_line_id
                                        AND xr.kind = 'receipt' AND xr.status = 'ready'
                                        AND xr.id <> r.id), 0)
                     ELSE 0 END AS received_other
         FROM purchase_receipt_lines rl
         JOIN purchase_receipts r ON r.id = rl.receipt_id
         JOIN purchase_order_lines ol ON ol.id = rl.purchase_order_line_id
         JOIN purchase_order_line_quantities q ON q.id = rl.purchase_order_line_id
         WHERE rl.receipt_id = $1 ORDER BY rl.line_no",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|row| ReceiptLine {
            id: row.id,
            line_no: row.line_no,
            purchase_order_line_id: row.purchase_order_line_id,
            origin_line_id: row.origin_line_id,
            product_id: row.product_id,
            description: row.description,
            quantity: row.quantity,
            open: (&row.ordered - &row.received_other).max(BigDecimal::zero()),
            ordered: row.ordered,
        })
        .collect())
}

#[derive(sqlx::FromRow)]
struct ReceiptLineRow {
    id: Uuid,
    line_no: i32,
    purchase_order_line_id: Uuid,
    origin_line_id: Option<Uuid>,
    product_id: Uuid,
    description: String,
    quantity: BigDecimal,
    ordered: BigDecimal,
    received_other: BigDecimal,
}

/// What may still be sent back of receipt line `origin`: received minus
/// returned (validated returns, and ready returns other than `except`).
async fn returnable(conn: &mut PgConnection, origin: Uuid, except: Option<Uuid>) -> R<BigDecimal> {
    sqlx::query_scalar(
        "SELECT o.quantity - coalesce((SELECT sum(x.quantity) FROM purchase_receipt_lines x
                                       JOIN purchase_receipts xr ON xr.id = x.receipt_id
                                       WHERE x.origin_line_id = o.id
                                         AND xr.id IS DISTINCT FROM $2), 0)
         FROM purchase_receipt_lines o WHERE o.id = $1",
    )
    .bind(origin)
    .bind(except)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

pub async fn receipt_full(conn: &mut PgConnection, id: Uuid) -> R<ReceiptFull> {
    let receipt: ReceiptHead = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT * FROM ({}) d WHERE d.id = $1",
        receipt_select()
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let mut lines = receipt_lines(conn, id).await?;
    if receipt.kind == "return" {
        for line in &mut lines {
            if let Some(origin) = line.origin_line_id {
                line.open = returnable(conn, origin, Some(id)).await?;
            }
        }
    }
    Ok(ReceiptFull { receipt, lines })
}

/// Makes a ready receipt of what is still to receive on the goods lines
/// of a confirmed order and on no ready receipt; none when nothing is
/// left. The order is locked by the caller.
pub async fn create_receipt(
    conn: &mut PgConnection,
    order_id: Uuid,
    warehouse_id: Option<Uuid>,
    today: NaiveDate,
    sub: Uuid,
) -> R<Option<Uuid>> {
    let open: Vec<(Uuid, Uuid, String, BigDecimal, NaiveDate)> = sqlx::query_as(
        "SELECT l.id, l.product_id, l.description,
                l.quantity - q.received
                - coalesce((SELECT sum(rl.quantity) FROM purchase_receipt_lines rl
                            JOIN purchase_receipts r ON r.id = rl.receipt_id
                            WHERE rl.purchase_order_line_id = l.id AND r.status = 'ready'
                              AND r.kind = 'receipt'), 0) AS open,
                l.planned_date
         FROM purchase_order_lines l JOIN purchase_order_line_quantities q ON q.id = l.id
         WHERE l.purchase_order_id = $1 AND l.product_id IS NOT NULL
         ORDER BY l.line_no",
    )
    .bind(order_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let open: Vec<_> = open
        .into_iter()
        .filter(|l| l.3 > BigDecimal::zero())
        .collect();
    if open.is_empty() {
        return Ok(None);
    }
    let (order_warehouse, planned): (Option<Uuid>, NaiveDate) =
        sqlx::query_as("SELECT warehouse_id, planned_date FROM purchase_orders WHERE id = $1")
            .bind(order_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let warehouse = match warehouse_id.or(order_warehouse) {
        Some(w) => Some(w),
        None => only_warehouse(conn).await?,
    };
    let planned = open.iter().map(|l| l.4).min().unwrap_or(planned).max(today);
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO purchase_receipts (purchase_order_id, warehouse_id, planned_date, done_date,
             created_by_id)
         VALUES ($1, $2, $3, $3, $4) RETURNING id",
    )
    .bind(order_id)
    .bind(warehouse)
    .bind(planned)
    .bind(sub)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    for (i, (line_id, product_id, description, quantity, _)) in open.iter().enumerate() {
        sqlx::query(
            "INSERT INTO purchase_receipt_lines (receipt_id, purchase_order_line_id, line_no,
                 product_id, description, quantity)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(line_id)
        .bind(i32::try_from(i + 1).unwrap_or(i32::MAX))
        .bind(product_id)
        .bind(description)
        .bind(quantity.round(2))
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(Some(id))
}

/// `Ontvangst maken` on a confirmed order (when the ready receipt was
/// deleted, or no backorder was made).
pub async fn to_receipt(
    conn: &mut PgConnection,
    input: &ToReceiptInput,
    today: NaiveDate,
    sub: Uuid,
) -> R<Uuid> {
    let (status, _) = lock_order(conn, input.id).await?;
    if !engine::is_confirmed(&status) {
        return Err(E::Rule(NOT_CONFIRMED));
    }
    if let Some(w) = input.warehouse_id
        && !warehouse_active(conn, w).await?
    {
        return Err(field("warehouse_id", WAREHOUSE_NOT_ACTIVE));
    }
    create_receipt(conn, input.id, input.warehouse_id, today, sub)
        .await?
        .ok_or(E::Rule(NOTHING_TO_RECEIVE))
}

#[derive(sqlx::FromRow)]
struct ReceiptLock {
    kind: String,
    status: String,
    updated_at: chrono::DateTime<chrono::Utc>,
    warehouse_id: Option<Uuid>,
    purchase_order_id: Uuid,
    planned_date: NaiveDate,
}

/// Locks the order of receipt `id`, then the receipt.
async fn lock_receipt(conn: &mut PgConnection, id: Uuid) -> R<(String, ReceiptLock)> {
    let order: Uuid =
        sqlx::query_scalar("SELECT purchase_order_id FROM purchase_receipts WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let (status, _) = lock_order(conn, order).await?;
    let receipt: ReceiptLock = sqlx::query_as(
        "SELECT kind, status, updated_at, warehouse_id, purchase_order_id, planned_date
         FROM purchase_receipts WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok((status, receipt))
}

/// The open quantity per line of a ready receipt or return.
async fn open_per_line(
    conn: &mut PgConnection,
    id: Uuid,
) -> R<HashMap<Uuid, (BigDecimal, String)>> {
    let full = receipt_full(conn, id).await?;
    Ok(full
        .lines
        .into_iter()
        .map(|l| (l.id, (l.open, l.description)))
        .collect())
}

pub async fn update_receipt(conn: &mut PgConnection, input: &ReceiptInput) -> R<()> {
    let (_, head) = lock_receipt(conn, input.id).await?;
    if head.status != "ready" {
        return Err(E::Rule(RECEIPT_DONE));
    }
    if head.updated_at != input.updated_at {
        return Err(E::Conflict(RECEIPT_CHANGED));
    }
    if let Some(w) = input.warehouse_id
        && !warehouse_active(conn, w).await?
    {
        return Err(field("warehouse_id", WAREHOUSE_NOT_ACTIVE));
    }
    let open = open_per_line(conn, input.id).await?;
    for line in &input.lines {
        let Some((limit, description)) = open.get(&line.id) else {
            return Err(E::Rule(UNKNOWN_LINE));
        };
        let quantity = match decimal(&line.quantity, 13, 2) {
            Ok(q) => q.unwrap_or_default(),
            Err(m) => return Err(field("quantity", m)),
        };
        if quantity < BigDecimal::zero() {
            return Err(field("quantity", INVALID_NUMBER));
        }
        if quantity > *limit {
            return Err(messages(TOO_MUCH, description));
        }
        sqlx::query("UPDATE purchase_receipt_lines SET quantity = $2 WHERE id = $1")
            .bind(line.id)
            .bind(&quantity)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    // A return leaves from the warehouse of its receipt.
    let warehouse = if head.kind == "return" {
        head.warehouse_id
    } else {
        input.warehouse_id
    };
    sqlx::query(
        "UPDATE purchase_receipts SET warehouse_id = $2, planned_date = $3, done_date = $3,
             notes = $4, updated_at = clock_timestamp()
         WHERE id = $1",
    )
    .bind(input.id)
    .bind(warehouse)
    .bind(input.planned_date)
    .bind(input.notes.trim().chars().take(4000).collect::<String>())
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

pub async fn delete_receipt(conn: &mut PgConnection, id: Uuid) -> R<()> {
    let (_, head) = lock_receipt(conn, id).await?;
    if head.status != "ready" {
        return Err(E::Rule(RECEIPT_DONE));
    }
    sqlx::query("DELETE FROM purchase_receipts WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(())
}

/// The stock record of a product in a warehouse, made when missing (in
/// the company's currency), locked.
async fn stock_record(
    conn: &mut PgConnection,
    product_id: Uuid,
    warehouse_id: Uuid,
    sub: Uuid,
) -> R<(Uuid, BigDecimal)> {
    let found: Option<(Uuid, BigDecimal)> = sqlx::query_as(
        "SELECT id, quantity_available FROM inventory
         WHERE product_id = $1 AND warehouse_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(product_id)
    .bind(warehouse_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(found) = found {
        return Ok(found);
    }
    let currency = company_currency(conn).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO inventory (product_id, warehouse_id, currency_code, created_by_id)
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(product_id)
    .bind(warehouse_id)
    .bind(currency)
    .bind(sub)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok((id, BigDecimal::zero()))
}

/// Validates a ready receipt (stock in at the order price) or return
/// (stock out); a receipt leaves what is not received to a new ready
/// receipt (backorder) unless `backorder` is false.
pub async fn validate(
    conn: &mut PgConnection,
    input: &ValidateInput,
    today: NaiveDate,
    sub: Uuid,
) -> R<()> {
    let (order_status, head) = lock_receipt(conn, input.id).await?;
    if head.status != "ready" {
        return Err(E::Rule(RECEIPT_DONE));
    }
    if head.updated_at != input.updated_at {
        return Err(E::Conflict(RECEIPT_CHANGED));
    }
    if !engine::is_confirmed(&order_status) {
        return Err(E::Rule(NOT_CONFIRMED));
    }
    let Some(warehouse_id) = head.warehouse_id else {
        return Err(field("warehouse_id", NO_WAREHOUSE));
    };
    if !warehouse_active(conn, warehouse_id).await? {
        return Err(field("warehouse_id", WAREHOUSE_NOT_ACTIVE));
    }
    let full = receipt_full(conn, input.id).await?;
    let lines: Vec<&ReceiptLine> = full
        .lines
        .iter()
        .filter(|l| l.quantity > BigDecimal::zero())
        .collect();
    if lines.is_empty() {
        return Err(E::Rule(NO_QUANTITY));
    }
    if let Some(line) = lines.iter().find(|l| l.quantity > l.open) {
        return Err(messages(TOO_MUCH, &line.description));
    }
    let is_return = head.kind == "return";
    // Lock the existing stock rows in id order first (integrity point 3):
    // two receipts with the same products in another order wait for each
    // other instead of deadlocking.
    let products: Vec<Uuid> = lines.iter().map(|l| l.product_id).collect();
    sqlx::query(
        "SELECT id FROM inventory
         WHERE product_id = ANY($1) AND warehouse_id = $2 AND deleted_at IS NULL
         ORDER BY id FOR UPDATE",
    )
    .bind(&products)
    .bind(warehouse_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for line in &lines {
        let (inventory_id, available) =
            stock_record(conn, line.product_id, warehouse_id, sub).await?;
        // The cost in company currency at the rate of the order
        // (docs/currency.md): its FIFO layer is in company currency.
        let (tax_id, unit_price, discount, rate): (Uuid, BigDecimal, BigDecimal, BigDecimal) =
            sqlx::query_as(
                "SELECT l.tax_id, l.unit_price, l.discount_percent, o.currency_rate
                 FROM purchase_order_lines l JOIN purchase_orders o ON o.id = l.purchase_order_id
                 WHERE l.id = $1",
            )
            .bind(line.purchase_order_line_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        let movement: Uuid = if is_return {
            if available < line.quantity {
                return Err(messages(NOT_ENOUGH_STOCK, &line.description));
            }
            sqlx::query_scalar(
                "INSERT INTO inventory_movements (inventory_id, movement_type, quantity,
                     reference_type, reference_id, tax_id, created_by_id)
                 VALUES ($1, 'out', $2, $3, $4, $5, $6) RETURNING id",
            )
            .bind(inventory_id)
            .bind(-line.quantity.clone())
            .bind(MOVEMENT_REFERENCE)
            .bind(input.id)
            .bind(tax_id)
            .bind(sub)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?
        } else {
            // The unit cost of the receipt: the order price after discount.
            sqlx::query_scalar(
                "INSERT INTO inventory_movements (inventory_id, movement_type, quantity,
                     unit_price, reference_type, reference_id, tax_id, created_by_id)
                 VALUES ($1, 'in', $2, $3, $4, $5, $6, $7) RETURNING id",
            )
            .bind(inventory_id)
            .bind(&line.quantity)
            .bind(company_unit_cost(
                &engine::net_unit_price(&unit_price, &discount),
                &rate,
            ))
            .bind(MOVEMENT_REFERENCE)
            .bind(input.id)
            .bind(tax_id)
            .bind(sub)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?
        };
        sqlx::query("UPDATE purchase_receipt_lines SET movement_id = $2 WHERE id = $1")
            .bind(line.id)
            .bind(movement)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    sqlx::query("DELETE FROM purchase_receipt_lines WHERE receipt_id = $1 AND quantity = 0")
        .bind(input.id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let year = today.year();
    let counter = if is_return {
        "purchase_return"
    } else {
        "purchase_receipt"
    };
    let number = next_document_number(conn, counter, year)
        .await
        .map_err(E::Repository)?;
    sqlx::query(
        "UPDATE purchase_receipts SET status = 'done', number = $2, year = $3, done_date = $4,
             validated_at = now(), validated_by_id = $5, updated_at = clock_timestamp()
         WHERE id = $1",
    )
    .bind(input.id)
    .bind(number)
    .bind(year)
    .bind(today)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    if !is_return
        && input.backorder
        && let Some(backorder) =
            create_receipt(conn, head.purchase_order_id, Some(warehouse_id), today, sub).await?
    {
        // The backorder keeps the planned day of the receipt it comes from.
        sqlx::query("UPDATE purchase_receipts SET planned_date = $2, done_date = $2 WHERE id = $1")
            .bind(backorder)
            .bind(head.planned_date.max(today))
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    // New goods (or goods gone back): the bill lines of these order lines
    // that could match no more are looked at again by the job.
    sqlx::query(
        "DELETE FROM purchase_price_match_closed WHERE purchase_order_line_id IN
             (SELECT purchase_order_line_id FROM purchase_receipt_lines WHERE receipt_id = $1)",
    )
    .bind(input.id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// A ready return of a validated receipt (Odoo: Return on a done
/// receipt), with what may still be sent back of each line.
pub async fn create_return(
    conn: &mut PgConnection,
    receipt_id: Uuid,
    today: NaiveDate,
    sub: Uuid,
) -> R<Uuid> {
    let (order_status, head) = lock_receipt(conn, receipt_id).await?;
    if head.kind != "receipt" || head.status != "done" {
        return Err(E::Rule(RETURN_ONLY_DONE));
    }
    if !engine::is_confirmed(&order_status) {
        return Err(E::Rule(NOT_CONFIRMED));
    }
    let lines: Vec<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT id, purchase_order_line_id, product_id, description FROM purchase_receipt_lines
         WHERE receipt_id = $1 ORDER BY line_no",
    )
    .bind(receipt_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut open = Vec::new();
    for line in lines {
        let quantity = returnable(conn, line.0, None).await?;
        if quantity > BigDecimal::zero() {
            open.push((line, quantity));
        }
    }
    if open.is_empty() {
        return Err(E::Rule(NOTHING_TO_RETURN));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO purchase_receipts (kind, purchase_order_id, origin_id, warehouse_id,
             planned_date, done_date, created_by_id)
         VALUES ('return', $1, $2, $3, $4, $4, $5) RETURNING id",
    )
    .bind(head.purchase_order_id)
    .bind(receipt_id)
    .bind(head.warehouse_id)
    .bind(today)
    .bind(sub)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    for (i, ((origin, order_line, product, description), quantity)) in open.iter().enumerate() {
        sqlx::query(
            "INSERT INTO purchase_receipt_lines (receipt_id, purchase_order_line_id, origin_line_id,
                 line_no, product_id, description, quantity)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(order_line)
        .bind(origin)
        .bind(i32::try_from(i + 1).unwrap_or(i32::MAX))
        .bind(product)
        .bind(description)
        .bind(quantity)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(id)
}

pub async fn receipt_counts(conn: &mut PgConnection) -> R<ReceiptCounts> {
    let ready: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM purchase_receipts WHERE status = 'ready' AND planned_date <= current_date",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(ReceiptCounts { ready })
}

// ------------------------------------------------------------------ bills

/// The draft bill of what is to bill on a confirmed order (Odoo
/// `action_create_invoice`): the lines with a positive quantity to bill,
/// at the order price after discount, on the supplier's expense account
/// (else the settings'). Made by the purchase invoices of the core,
/// which check the links again.
pub async fn bill_draft(
    conn: &mut PgConnection,
    order_id: Uuid,
    today: NaiveDate,
) -> R<obvia::tenant::purchase_invoices::dto::PurchaseDraft> {
    use obvia::tenant::purchase_invoices::dto::{PurchaseDraft, PurchaseDraftLine};
    let order = order_head(conn, order_id).await?;
    if !engine::is_confirmed(&order.status) {
        return Err(E::Rule(NOT_CONFIRMED));
    }
    let lines = order_lines(conn, order_id, &order.status).await?;
    let (supplier_account, vat_number, supplier_days): (Option<Uuid>, Option<String>, Option<i32>) =
        sqlx::query_as(
            "SELECT expense_account_id, vat_number, payment_days FROM customers WHERE id = $1",
        )
        .bind(order.supplier_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let account = match supplier_account {
        Some(a) => a,
        None => settings(conn)
            .await?
            .expense_account_id
            .ok_or(E::Rule(EXPENSE_ACCOUNT_REQUIRED))?,
    };
    // Under perpetual valuation the goods go to the stock input account of
    // their category (Odoo: the bill of a storable product posts to stock
    // input, which the receipt credited); services and free text keep the
    // supplier's (or the settings') expense account.
    let valued = crate::matching::valuation_running(conn).await?;
    let mut draft_lines = Vec::new();
    for line in lines.iter().filter(|l| l.to_bill > BigDecimal::zero()) {
        let unit_price = engine::net_unit_price(&line.unit_price, &line.discount_percent);
        let account = match line.product_id {
            Some(product) if valued => {
                obvia_stock_valuation::repository::stock_input_account(conn, product)
                    .await?
                    .unwrap_or(account)
            }
            _ => account,
        };
        draft_lines.push(PurchaseDraftLine {
            description: line.description.clone(),
            quantity: line.to_bill.clone(),
            net: engine::cents(&(&line.to_bill * &unit_price)),
            unit_price,
            tax_id: line.tax_id,
            deductible_percent: BigDecimal::from(100),
            expense_account_id: account,
            purchase_order_line_id: Some(line.id),
            keep_order_link: false,
        });
    }
    if draft_lines.is_empty() {
        return Err(E::Rule(NOTHING_TO_BILL));
    }
    let days = match order.payment_days.or(supplier_days) {
        Some(d) => d,
        None => sqlx::query_scalar::<_, i32>(
            "SELECT payment_days FROM invoicing_settings ORDER BY id LIMIT 1",
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .unwrap_or(30),
    };
    let home = obvia::countries::company_country(conn)
        .await
        .map_err(E::Repository)?;
    let reverse_charge = obvia::tenant::purchase_invoices::calc::default_reverse_charge(
        vat_number.as_deref(),
        home.as_deref(),
        today,
    );
    // The supplier's own number comes later, typed from his invoice; a
    // unique placeholder until then.
    let bills: i64 =
        sqlx::query_scalar("SELECT count(*) FROM purchase_invoices WHERE purchase_order_id = $1")
            .bind(order_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let supplier_number = match order.vendor_reference.as_str() {
        "" => format!("{}-{}", order.display_number, bills + 1),
        reference => format!("{reference} ({}-{})", order.display_number, bills + 1),
    };
    Ok(PurchaseDraft {
        id: None,
        supplier_id: order.supplier_id,
        supplier_number: supplier_number.chars().take(100).collect(),
        invoice_date: today,
        due_date: today
            .checked_add_days(Days::new(u64::try_from(days.max(0)).unwrap_or(0)))
            .unwrap_or(today),
        reverse_charge,
        notes: String::new(),
        payment_reference: None,
        purchase_order_id: Some(order_id),
        lines: draft_lines,
        // The order's currency; the rate of the bill date (docs/currency.md).
        currency: obvia::tenant::document_currency::CurrencyInput {
            code: Some(order.currency_code.clone()),
            rate: None,
        },
    })
}

/// Links the lines of a draft bill to the lines of a confirmed order of
/// the same supplier (a bill typed in or received over Peppol).
pub async fn link_bill(conn: &mut PgConnection, input: &LinkBillInput) -> R<()> {
    let (status, _) = lock_order(conn, input.purchase_order_id).await?;
    if !engine::is_confirmed(&status) {
        return Err(E::Rule(NOT_CONFIRMED));
    }
    let (kind, bill_status, supplier, linked): (String, String, Uuid, Option<Uuid>) =
        sqlx::query_as(
            "SELECT kind, status, supplier_id, purchase_order_id FROM purchase_invoices
             WHERE id = $1 FOR UPDATE",
        )
        .bind(input.purchase_invoice_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if bill_status != "draft" {
        return Err(E::Rule(BILL_NOT_DRAFT));
    }
    if kind != "invoice" {
        return Err(E::Rule(BILL_NOT_INVOICE));
    }
    if linked.is_some_and(|o| o != input.purchase_order_id) {
        return Err(E::Rule(BILL_OTHER_ORDER));
    }
    let order_supplier: Uuid =
        sqlx::query_scalar("SELECT supplier_id FROM purchase_orders WHERE id = $1")
            .bind(input.purchase_order_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    if order_supplier != supplier {
        return Err(E::Rule(BILL_OTHER_SUPPLIER));
    }
    sqlx::query("UPDATE purchase_invoices SET purchase_order_id = $2, updated_at = clock_timestamp() WHERE id = $1")
        .bind(input.purchase_invoice_id)
        .bind(input.purchase_order_id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    for line in &input.lines {
        let done = sqlx::query(
            "UPDATE purchase_invoice_lines SET purchase_order_line_id = $3
             WHERE id = $1 AND purchase_invoice_id = $2",
        )
        .bind(line.line_id)
        .bind(input.purchase_invoice_id)
        .bind(line.purchase_order_line_id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        if done.rows_affected() == 0 {
            return Err(E::Rule(UNKNOWN_LINE));
        }
    }
    check_links(
        conn,
        input.purchase_invoice_id,
        Some(input.purchase_order_id),
        None,
    )
    .await
    .map_err(E::Repository)
}

/// Unlinks draft bill `invoice_id` from its order (linked to the wrong
/// one): the bill and its lines lose their order links. The order first,
/// then the bill, as linking and finalizing lock them.
pub async fn unlink_bill(conn: &mut PgConnection, invoice_id: Uuid) -> R<()> {
    let order: Option<Uuid> =
        sqlx::query_scalar("SELECT purchase_order_id FROM purchase_invoices WHERE id = $1")
            .bind(invoice_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let Some(order) = order else {
        return Ok(());
    };
    lock_order(conn, order).await?;
    let (bill_status, linked): (String, Option<Uuid>) = sqlx::query_as(
        "SELECT status, purchase_order_id FROM purchase_invoices WHERE id = $1 FOR UPDATE",
    )
    .bind(invoice_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if bill_status != "draft" {
        return Err(E::Rule(BILL_NOT_DRAFT));
    }
    if linked != Some(order) {
        return Err(E::Conflict(ORDER_CHANGED));
    }
    sqlx::query(
        "UPDATE purchase_invoice_lines SET purchase_order_line_id = NULL WHERE purchase_invoice_id = $1",
    )
    .bind(invoice_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query(
        "UPDATE purchase_invoices SET purchase_order_id = NULL, updated_at = clock_timestamp()
         WHERE id = $1",
    )
    .bind(invoice_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// The order links of a stored document against what may be billed.
pub async fn check_links(
    conn: &mut PgConnection,
    invoice_id: Uuid,
    order_id: Option<Uuid>,
    credited: Option<Uuid>,
) -> Result<(), RepositoryError> {
    let lines: Vec<(Option<Uuid>, BigDecimal)> = sqlx::query_as(
        "SELECT purchase_order_line_id, quantity FROM purchase_invoice_lines
         WHERE purchase_invoice_id = $1",
    )
    .bind(invoice_id)
    .fetch_all(&mut *conn)
    .await?;
    let held = obvia::tenant::purchase_invoices::order_links::quantities_per_order_line(
        lines.iter().map(|(l, q)| (*l, q)),
    );
    obvia::tenant::purchase_invoices::order_links::check(
        conn,
        Some(invoice_id),
        order_id,
        credited,
        &held,
    )
    .await
}

/// The three-way match of a bill: per line the order line, what is
/// ordered, received and billed, and the price against the tolerance.
#[allow(clippy::type_complexity)]
pub async fn bill_match(conn: &mut PgConnection, invoice_id: Uuid) -> R<BillMatch> {
    let (order_id, number): (Option<Uuid>, Option<String>) =
        sqlx::query_as(AssertSqlSafe(format!(
            "SELECT p.purchase_order_id, CASE WHEN o.id IS NULL THEN NULL ELSE {} END
         FROM purchase_invoices p LEFT JOIN purchase_orders o ON o.id = p.purchase_order_id
         WHERE p.id = $1",
            order_number_sql("o")
        )))
        .bind(invoice_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let tolerance = settings(conn).await?.price_tolerance_percent;
    let rows: Vec<(
        Uuid,
        i32,
        String,
        Option<Uuid>,
        BigDecimal,
        BigDecimal,
        Option<BigDecimal>,
        Option<BigDecimal>,
        Option<BigDecimal>,
        Option<BigDecimal>,
        Option<BigDecimal>,
        Option<String>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT il.id, il.line_no, il.description, il.purchase_order_line_id, il.quantity,
                    il.unit_price, q.quantity, q.received, q.billed, ol.unit_price,
                    ol.discount_percent, q.bill_policy, f.error
             FROM purchase_invoice_lines il
             LEFT JOIN purchase_price_difference_failures f ON f.purchase_invoice_line_id = il.id
             LEFT JOIN purchase_order_lines ol ON ol.id = il.purchase_order_line_id
             LEFT JOIN purchase_order_line_quantities q ON q.id = il.purchase_order_line_id
             WHERE il.purchase_invoice_id = $1 ORDER BY il.line_no",
    )
    .bind(invoice_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let lines = rows
        .into_iter()
        .map(|r| {
            let order_price = r.9.as_ref().map(|p| {
                engine::net_unit_price(p, r.10.as_ref().unwrap_or(&BigDecimal::zero()))
            });
            MatchLine {
                line_id: r.0,
                line_no: r.1,
                description: r.2,
                purchase_order_line_id: r.3,
                billed_quantity: r.4,
                price_off: order_price
                    .as_ref()
                    .is_some_and(|p| engine::price_off(p, &r.5, &tolerance)),
                billed_price: r.5,
                ordered: r.6,
                over_received: matches!((&r.7, &r.8), (Some(received), Some(billed)) if billed > received)
                    && r.11.as_deref() == Some("received"),
                received: r.7,
                order_price,
                bill_policy: r.11,
                difference_error: r.12,
            }
        })
        .collect();
    Ok(BillMatch {
        purchase_invoice_id: invoice_id,
        purchase_order_id: order_id,
        purchase_order_display_number: number,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn current(enabled: bool, amount: &str) -> PurchaseSettings {
        PurchaseSettings {
            bill_policy: "received".into(),
            lock_confirmed: false,
            approval_enabled: enabled,
            approval_amount: amount.parse().unwrap(),
            price_tolerance_percent: BigDecimal::from(2),
            price_tolerance_block: false,
            expense_account_id: None,
            updated_at: chrono::Utc::now(),
        }
    }

    fn input(enabled: bool, amount: &str) -> SettingsInput {
        SettingsInput {
            bill_policy: "ordered".into(),
            lock_confirmed: true,
            approval_enabled: enabled,
            approval_amount: amount.into(),
            price_tolerance_percent: "5".into(),
            price_tolerance_block: true,
            expense_account_id: None,
        }
    }

    /// Switching the approval on or off, or changing its amount while it
    /// is on, needs approve (decision 31); the other settings do not.
    #[test]
    fn what_changes_the_approval() {
        assert!(!approval_changes(
            &current(true, "5000"),
            &input(true, "5000.00")
        ));
        assert!(approval_changes(
            &current(true, "5000"),
            &input(false, "5000")
        ));
        assert!(approval_changes(
            &current(true, "5000"),
            &input(true, "50000")
        ));
        assert!(approval_changes(&current(false, "0"), &input(true, "0")));
        // An amount typed while the approval stays off changes nothing.
        assert!(!approval_changes(
            &current(false, "0"),
            &input(false, "100")
        ));
    }
}
