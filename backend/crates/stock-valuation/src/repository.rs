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

//! The stock valuation on the company database: settings, categories,
//! the valuation of the movements (layers), the entries of automated
//! categories, the opening stock, price differences, landed costs, the
//! report and the closing entry of a manual (periodic) valuation. Every
//! function runs in the caller's transaction.

#![allow(clippy::type_complexity)]

use crate::dto::*;
use crate::engine::{self, CostMethod, NegativeLayer, OpenLayer, ProductState, money, unit};
use crate::landed::{self, SplitMethod, Target};
use crate::model::*;
use bigdecimal::{BigDecimal, Zero};
use chrono::{Datelike, NaiveDate};
use obvia::common::error::RepositoryError;
use obvia::common::i18n::{tr, tr_format};
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia::tenant::journal_entries::dto::user_input::JournalEntryLineInput;
use obvia::tenant::journal_entries::repository::{GeneratedEntry, post_generated_entry};
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

pub type R<T> = Result<T, E>;

/// The entry kind of the valuation entries (layers, price differences,
/// landed costs): no VAT, so the VAT lock lets them through and they keep
/// their date (Odoo's tax lock date only stops entries with taxes).
pub const STOCK_KIND: &str = "stock_valuation";

pub const NOT_STARTED: &str = "A készletértékelés nincs elindítva; adja meg a kezdő dátumot";
pub const START_FIXED: &str = "A kezdő dátum már nem módosítható: vannak értékelési rétegek";
pub const JOURNAL_REQUIRED: &str = "Válasszon naplót az értékelési tételekhez";
pub const CATEGORY_ACCOUNTS: &str =
    "Az automatikus értékeléshez a készlet-, a bevételezési és a kiadási számla is szükséges";
pub const METHOD_FIXED: &str =
    "A költségszámítási módszer nem módosítható, amíg a kategória termékeinek vannak rétegei";
pub const CATEGORY_IN_USE: &str = "A kategóriát termékek használják";
pub const CATEGORY_NAME: &str = "Adja meg a kategória nevét";
pub const CATEGORY_DUPLICATE: &str = "Ilyen nevű kategória már létezik";
pub const INVALID_METHOD: &str = "Ismeretlen költségszámítási vagy értékelési mód";
pub const INVALID_NUMBER: &str = "Érvénytelen szám";
pub const COST_ONLY_STANDARD: &str =
    "Az önköltség kézzel csak standard árnál módosítható, és csak készlet nélkül";
pub const NOT_A_RECEIPT: &str = "Árkülönbözet csak beérkezés rétegéhez adható";
pub const STANDARD_NO_DIFFERENCE: &str =
    "Standard árnál az árkülönbözet a költségeken marad; nincs mit módosítani";
pub const ALREADY_DIFFERENCE: &str = "Ehhez a beérkezéshez már van árkülönbözet";
pub const NO_FISCAL_YEAR: &str = "Nincs nyitott üzleti év erre a dátumra";
pub const NOT_DRAFT: &str = "Csak tervezet módosítható";
pub const NO_RECEIPTS: &str = "Válasszon legalább egy beérkezést";
pub const NO_COST_LINES: &str = "Adjon meg legalább egy költségsort nem nulla összeggel";
pub const RECEIPT_NOT_VALUED: &str =
    "Csak FIFO vagy átlagár szerint értékelt termék beérkezése választható";
pub const CLOSING_EXISTS: &str = "Erre a dátumra már van zárótétel";
pub const CLOSING_ACCOUNTS: &str =
    "A manuális kategóriákhoz készlet- és bevételezési (változás) számla szükséges";
pub const NOTHING_TO_BOOK: &str = "Nincs könyvelendő különbözet";
pub const OPENING_QUANTITY: &str = "A nyitókészlet mennyisége pozitív legyen";
pub const ALREADY_OPENED: &str = "Ennek a terméknek már van nyitókészlete";
pub const CONFIGURATION_FIXED: &str = "Az értékelés módja és a számlák nem változtathatók, amíg a kategória termékeinek van készlete vagy könyvelésre váró tétele";
pub const PRODUCT_CATEGORY_FIXED: &str = "A termék nem tehető át más értékelésű kategóriába, amíg van készlete vagy könyvelésre váró tétele";
pub const OTHER_CURRENCY: &str =
    "A beérkezés ára nem a cég pénznemében van: a mozgás nem értékelhető";
pub const LANDED_TOO_LOW: &str =
    "A negatív mellékköltség nagyobb, mint a beérkezés készleten lévő értéke";
pub const DESC_VALUATION: &str = "Készletértékelés: {0}";
pub const DESC_PRICE_DIFFERENCE: &str = "Árkülönbözet: {0}";
pub const DESC_LANDED_COST: &str = "Beszerzési mellékköltség: {0}";
pub const DESC_CLOSING: &str = "Készletváltozás: {0}";
pub const DESC_OPENING: &str = "Nyitókészlet";
pub const DESC_NEGATIVE: &str = "Negatív készlet korrekciója";

fn db(e: sqlx::Error) -> E {
    E::Repository(RepositoryError::from(e))
}

/// A decimal from the screen (`,` or `.`), of any sign.
fn signed_amount(text: &str, field: &'static str) -> R<BigDecimal> {
    text.trim()
        .replace(',', ".")
        .parse::<BigDecimal>()
        .map_err(|_| E::Fields(serde_json::json!({ field: INVALID_NUMBER })))
}

/// The day of a stock movement in SQL (`m` is the movement): in the
/// company's time zone. The name comes from chrono_tz (letters, `/`, `_`,
/// `-`, `+`), safe to put in the query.
async fn movement_day(conn: &mut PgConnection) -> R<String> {
    let tz = obvia::countries::company_time_zone(conn)
        .await
        .map_err(E::Repository)?;
    Ok(format!(
        "(m.movement_date AT TIME ZONE '{}')::date",
        tz.name()
    ))
}

/// The text of an error kept for the report: a rule in the current
/// language, else the error itself.
fn error_text(e: &E) -> String {
    let text = match e {
        E::Rule(message) => tr(message),
        other => other.to_string(),
    };
    text.chars().take(255).collect()
}

/// A decimal from the screen (`,` or `.`), zero or more.
pub fn amount(text: &str, field: &'static str) -> R<BigDecimal> {
    let value = text
        .trim()
        .replace(',', ".")
        .parse::<BigDecimal>()
        .map_err(|_| E::Fields(serde_json::json!({ field: INVALID_NUMBER })))?;
    if value < BigDecimal::zero() {
        return Err(E::Fields(serde_json::json!({ field: INVALID_NUMBER })));
    }
    Ok(value)
}

// ------------------------------------------------------------------ settings

/// Movements not valued yet, layers waiting for an entry, whether any
/// layer exists, and how many movements or entries failed.
async fn counts(conn: &mut PgConnection) -> R<(i64, i64, bool, i64)> {
    let day = movement_day(conn).await?;
    let row: (i64, i64, bool, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT
           (SELECT count(*) FROM inventory_movements m, stock_valuation_settings s
            WHERE s.start_date IS NOT NULL
              AND {day} >= s.start_date
              AND NOT EXISTS (SELECT 1 FROM stock_valuation_movements v WHERE v.movement_id = m.id)),
           (SELECT count(*) FROM stock_valuation_layers WHERE needs_entry AND entry_id IS NULL),
           EXISTS (SELECT 1 FROM stock_valuation_layers),
           (SELECT count(*) FROM stock_valuation_failures)
             + (SELECT count(*) FROM stock_valuation_layers
                WHERE needs_entry AND entry_id IS NULL AND entry_error IS NOT NULL)"
    )))
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(row)
}

pub async fn settings(conn: &mut PgConnection) -> R<Settings> {
    let (start_date, journal_id, updated_at): (
        Option<NaiveDate>,
        Option<Uuid>,
        chrono::DateTime<chrono::Utc>,
    ) = sqlx::query_as("SELECT start_date, journal_id, updated_at FROM stock_valuation_settings")
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let (pending_movements, waiting_entries, has_layers, _) = counts(conn).await?;
    let pack = obvia::countries::pack_for(conn).await?;
    Ok(Settings {
        start_date,
        journal_id,
        updated_at,
        pending_movements,
        waiting_entries,
        has_layers,
        suggested_accounts: pack.stock_valuation().map(|s| s.accounts.clone()),
    })
}

/// The account with this code of the chart (or the first postable one
/// below it).
pub async fn account_by_code(conn: &mut PgConnection, code: &str) -> R<Option<Uuid>> {
    sqlx::query_scalar(
        "SELECT id FROM accounting_accounts
         WHERE is_active AND allows_posting AND (code = $1 OR code LIKE $1 || '%')
         ORDER BY length(code), code LIMIT 1",
    )
    .bind(code)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

pub async fn save_settings(
    conn: &mut PgConnection,
    input: &SettingsInput,
    sub: Uuid,
) -> R<Settings> {
    let current = settings(conn).await?;
    sqlx::query("SELECT 1 FROM stock_valuation_settings FOR UPDATE")
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    if current.has_layers && current.start_date != input.start_date {
        return Err(E::Rule(START_FIXED));
    }
    if input.start_date.is_some() && input.journal_id.is_none() {
        return Err(E::Fields(
            serde_json::json!({ "journal_id": JOURNAL_REQUIRED }),
        ));
    }
    sqlx::query(
        "UPDATE stock_valuation_settings SET start_date = $1, journal_id = $2, updated_at = now()",
    )
    .bind(input.start_date)
    .bind(input.journal_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    // A first start: a default category (FIFO, manual), with the pack's
    // accounts filled in for a later switch to automated.
    let any: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM stock_valuation_categories)")
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if !any && input.start_date.is_some() {
        let (mut stock, mut input_account, mut output) = (None, None, None);
        if let Some(accounts) = &current.suggested_accounts {
            stock = account_by_code(conn, &accounts.stock).await?;
            input_account = account_by_code(conn, &accounts.input).await?;
            output = account_by_code(conn, &accounts.output).await?;
        }
        sqlx::query(
            "INSERT INTO stock_valuation_categories
                 (name, cost_method, valuation, stock_account_id, input_account_id,
                  output_account_id, is_default, created_by_id)
             VALUES ($1, 'fifo', 'periodic', $2, $3, $4, true, $5)",
        )
        .bind(obvia::common::i18n::tr(DEFAULT_CATEGORY))
        .bind(stock)
        .bind(input_account)
        .bind(output)
        .bind(sub)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    settings(conn).await
}

pub const DEFAULT_CATEGORY: &str = "Összes termék";

// ---------------------------------------------------------------- categories

const CATEGORY_COLUMNS: &str = "c.id, c.name, c.cost_method, c.valuation, c.stock_account_id,
    c.input_account_id, c.output_account_id, c.is_default,
    (SELECT count(*) FROM stock_valuation_products p WHERE p.category_id = c.id) AS product_count,
    c.updated_at";

pub async fn categories(conn: &mut PgConnection) -> R<Vec<Category>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {CATEGORY_COLUMNS} FROM stock_valuation_categories c ORDER BY c.is_default DESC, lower(c.name)"
    )))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Whether products of the category (or, for the default category, the
/// products without one) have layers.
async fn category_has_layers(conn: &mut PgConnection, id: Uuid, is_default: bool) -> R<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM stock_valuation_layers l
             LEFT JOIN stock_valuation_products p ON p.product_id = l.product_id
             WHERE p.category_id = $1 OR ($2 AND p.category_id IS NULL))",
    )
    .bind(id)
    .bind(is_default)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

/// How a category values: method, valuation, stock, input and output
/// accounts.
type Configuration = (String, String, Option<Uuid>, Option<Uuid>, Option<Uuid>);

async fn configuration(conn: &mut PgConnection, id: Uuid) -> R<(Configuration, bool)> {
    let row: (String, String, Option<Uuid>, Option<Uuid>, Option<Uuid>, bool) = sqlx::query_as(
        "SELECT cost_method, valuation, stock_account_id, input_account_id, output_account_id, is_default
         FROM stock_valuation_categories WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(((row.0, row.1, row.2, row.3, row.4), row.5))
}

/// Whether products of the category (for the default category also the
/// products without one; with `only_without`, only those) have stock (a
/// quantity or a value) or a layer waiting for its entry. Their valuation
/// and accounts then stay as they are: the books hold their value on the
/// category's accounts (Odoo books a transfer between the accounts; Obvia
/// refuses, docs/stock-valuation.md).
async fn category_in_stock(conn: &mut PgConnection, id: Option<Uuid>, is_default: bool) -> R<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM stock_valuation_layers l
             LEFT JOIN stock_valuation_products p ON p.product_id = l.product_id
             WHERE p.category_id IS NOT DISTINCT FROM $1 OR ($2 AND p.category_id IS NULL)
             GROUP BY l.product_id
             HAVING sum(l.quantity) <> 0 OR sum(l.value) <> 0
                 OR bool_or(l.needs_entry AND l.entry_id IS NULL))",
    )
    .bind(id)
    .bind(is_default)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

pub async fn save_category(
    conn: &mut PgConnection,
    input: &CategoryInput,
    sub: Uuid,
) -> R<Category> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(E::Fields(serde_json::json!({ "name": CATEGORY_NAME })));
    }
    if CostMethod::parse(&input.cost_method).is_none()
        || !matches!(input.valuation.as_str(), "perpetual" | "periodic")
    {
        return Err(E::Rule(INVALID_METHOD));
    }
    if input.valuation == "perpetual"
        && (input.stock_account_id.is_none()
            || input.input_account_id.is_none()
            || input.output_account_id.is_none())
    {
        return Err(E::Rule(CATEGORY_ACCOUNTS));
    }
    let wanted: Configuration = (
        input.cost_method.clone(),
        input.valuation.clone(),
        input.stock_account_id,
        input.input_account_id,
        input.output_account_id,
    );
    // A new default category takes the products without a category: only
    // when they have no stock or it values them the same way.
    if input.is_default {
        let current: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM stock_valuation_categories WHERE is_default AND id IS DISTINCT FROM $1",
        )
        .bind(input.id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if let Some(current) = current {
            let (config, _) = configuration(conn, current).await?;
            if config != wanted && category_in_stock(conn, None, true).await? {
                return Err(E::Rule(PRODUCT_CATEGORY_FIXED));
            }
        }
        sqlx::query("UPDATE stock_valuation_categories SET is_default = false WHERE is_default AND id IS DISTINCT FROM $1")
            .bind(input.id)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    let id = match input.id {
        Some(id) => {
            let (config, was_default) = configuration(conn, id).await?;
            if config.0 != input.cost_method && category_has_layers(conn, id, was_default).await? {
                return Err(E::Rule(METHOD_FIXED));
            }
            if config != wanted && category_in_stock(conn, Some(id), was_default).await? {
                return Err(E::Rule(CONFIGURATION_FIXED));
            }
            sqlx::query(
                "UPDATE stock_valuation_categories SET name = $2, cost_method = $3, valuation = $4,
                     stock_account_id = $5, input_account_id = $6, output_account_id = $7,
                     is_default = $8
                 WHERE id = $1",
            )
            .bind(id)
            .bind(name)
            .bind(&input.cost_method)
            .bind(&input.valuation)
            .bind(input.stock_account_id)
            .bind(input.input_account_id)
            .bind(input.output_account_id)
            .bind(input.is_default || was_default)
            .execute(&mut *conn)
            .await
            .map_err(|e| E::duplicate_or(CATEGORY_DUPLICATE, "name")(RepositoryError::from(e)))?;
            id
        }
        None => sqlx::query_scalar(
            "INSERT INTO stock_valuation_categories
                 (name, cost_method, valuation, stock_account_id, input_account_id,
                  output_account_id, is_default, created_by_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
        )
        .bind(name)
        .bind(&input.cost_method)
        .bind(&input.valuation)
        .bind(input.stock_account_id)
        .bind(input.input_account_id)
        .bind(input.output_account_id)
        .bind(input.is_default)
        .bind(sub)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| E::duplicate_or(CATEGORY_DUPLICATE, "name")(RepositoryError::from(e)))?,
    };
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {CATEGORY_COLUMNS} FROM stock_valuation_categories c WHERE c.id = $1"
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

pub async fn delete_category(conn: &mut PgConnection, id: Uuid) -> R<()> {
    let used: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM stock_valuation_products WHERE category_id = $1)
             OR (SELECT is_default FROM stock_valuation_categories WHERE id = $1)",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if used {
        return Err(E::Rule(CATEGORY_IN_USE));
    }
    sqlx::query("DELETE FROM stock_valuation_categories WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(())
}

// ------------------------------------------------------------------ products

pub async fn products(conn: &mut PgConnection) -> R<Vec<ProductValuation>> {
    sqlx::query_as(
        "SELECT pr.id AS product_id, pr.name AS product_name, c.id AS category_id,
                c.name AS category_name, c.cost_method,
                coalesce(vp.cost, 0) AS cost, coalesce(vp.weight, 0) AS weight,
                coalesce(vp.volume, 0) AS volume,
                coalesce((SELECT sum(quantity) FROM stock_valuation_layers l WHERE l.product_id = pr.id), 0) AS quantity,
                coalesce((SELECT sum(value) FROM stock_valuation_layers l WHERE l.product_id = pr.id), 0) AS value,
                coalesce((SELECT sum(quantity_on_hand) FROM inventory i
                          WHERE i.product_id = pr.id AND i.deleted_at IS NULL), 0) AS on_hand
         FROM products pr
         LEFT JOIN stock_valuation_products vp ON vp.product_id = pr.id
         LEFT JOIN stock_valuation_categories c
                ON c.id = coalesce(vp.category_id, (SELECT id FROM stock_valuation_categories WHERE is_default))
         WHERE pr.deleted_at IS NULL
         ORDER BY lower(pr.name)",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// The valuation data of one product (the row of [`products`]).
async fn product(conn: &mut PgConnection, product_id: Uuid) -> R<ProductValuation> {
    products(conn)
        .await?
        .into_iter()
        .find(|p| p.product_id == product_id)
        .ok_or_else(|| E::Repository(RepositoryError::from(sqlx::Error::RowNotFound)))
}

pub async fn save_product(conn: &mut PgConnection, input: &ProductInput) -> R<ProductValuation> {
    let cost = amount(&input.cost, "cost")?;
    let weight = amount(&input.weight, "weight")?;
    let volume = amount(&input.volume, "volume")?;
    let state = load_state(conn, input.product_id).await?;
    // The category the product goes to (none: the default one).
    let target: Option<Configuration> = sqlx::query_as(
        "SELECT cost_method, valuation, stock_account_id, input_account_id, output_account_id
         FROM stock_valuation_categories
         WHERE id = coalesce($1, (SELECT id FROM stock_valuation_categories WHERE is_default))",
    )
    .bind(input.category_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let method = target
        .as_ref()
        .and_then(|t| CostMethod::parse(&t.0))
        .unwrap_or(state.product.method);
    let current: Configuration = (
        state.product.method.key().to_string(),
        if state.valuation.perpetual {
            "perpetual".to_string()
        } else {
            "periodic".to_string()
        },
        state.valuation.stock,
        state.valuation.input,
        state.valuation.output,
    );
    let waiting: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM stock_valuation_layers
                        WHERE product_id = $1 AND needs_entry AND entry_id IS NULL)",
    )
    .bind(input.product_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let in_stock = !state.product.quantity.is_zero()
        || !state.product.value.is_zero()
        || !state.product.open.is_empty()
        || !state.product.negatives.is_empty()
        || waiting;
    // Odoo creates a revaluation layer when the standard price changes
    // with stock on hand; Obvia refuses (docs/stock-valuation.md).
    let cost_changed = unit(&cost) != unit(&state.product.cost);
    if cost_changed && (method != CostMethod::Standard || !state.product.quantity.is_zero()) {
        return Err(E::Rule(COST_ONLY_STANDARD));
    }
    if input.category_id != state.category_id
        && in_stock
        && target.as_ref().is_some_and(|t| *t != current)
    {
        return Err(E::Rule(PRODUCT_CATEGORY_FIXED));
    }
    sqlx::query(
        "UPDATE stock_valuation_products SET category_id = $2, cost = $3, weight = $4,
             volume = $5, updated_at = now()
         WHERE product_id = $1",
    )
    .bind(input.product_id)
    .bind(input.category_id)
    .bind(unit(&cost))
    .bind(&weight)
    .bind(&volume)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    product(conn, input.product_id).await
}

// ------------------------------------------------------------- product state

/// The category of a product as the valuation uses it.
#[derive(Clone, Debug)]
pub struct Valuation {
    pub perpetual: bool,
    pub stock: Option<Uuid>,
    pub input: Option<Uuid>,
    pub output: Option<Uuid>,
}

pub struct Loaded {
    pub product: ProductState,
    pub category_id: Option<Uuid>,
    pub valuation: Valuation,
}

/// The stock input account of a product when its category is valued
/// perpetually (Odoo: a vendor bill line of a storable product posts to
/// the stock input account); none otherwise. Reads only, no lock.
pub async fn stock_input_account(conn: &mut PgConnection, product_id: Uuid) -> R<Option<Uuid>> {
    let account: Option<Option<Uuid>> = sqlx::query_scalar(
        "SELECT c.input_account_id FROM stock_valuation_categories c
         WHERE c.valuation = 'perpetual'
           AND c.id = coalesce((SELECT category_id FROM stock_valuation_products
                                WHERE product_id = $1),
                               (SELECT id FROM stock_valuation_categories WHERE is_default))",
    )
    .bind(product_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(account.flatten())
}

/// The valuation state of a product, its row locked (made when missing).
pub async fn load_state(conn: &mut PgConnection, product_id: Uuid) -> R<Loaded> {
    sqlx::query(
        "INSERT INTO stock_valuation_products (product_id) VALUES ($1) ON CONFLICT DO NOTHING",
    )
    .bind(product_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    let (category_id, cost): (Option<Uuid>, BigDecimal) = sqlx::query_as(
        "SELECT category_id, cost FROM stock_valuation_products WHERE product_id = $1 FOR UPDATE",
    )
    .bind(product_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let category: Option<(String, String, Option<Uuid>, Option<Uuid>, Option<Uuid>)> =
        sqlx::query_as(
            "SELECT cost_method, valuation, stock_account_id, input_account_id, output_account_id
             FROM stock_valuation_categories
             WHERE id = coalesce($1, (SELECT id FROM stock_valuation_categories WHERE is_default))",
        )
        .bind(category_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    let (method, valuation) = match category {
        Some((method, valuation, stock, input, output)) => (
            CostMethod::parse(&method).unwrap_or(CostMethod::Fifo),
            Valuation {
                perpetual: valuation == "perpetual",
                stock,
                input,
                output,
            },
        ),
        None => (
            CostMethod::Fifo,
            Valuation {
                perpetual: false,
                stock: None,
                input: None,
                output: None,
            },
        ),
    };
    let (quantity, value): (BigDecimal, BigDecimal) = sqlx::query_as(
        "SELECT coalesce(sum(quantity), 0), coalesce(sum(value), 0)
         FROM stock_valuation_layers WHERE product_id = $1",
    )
    .bind(product_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let open: Vec<(Uuid, BigDecimal, BigDecimal)> = sqlx::query_as(
        "SELECT id, remaining_qty, remaining_value FROM stock_valuation_layers
         WHERE product_id = $1 AND remaining_qty > 0
         ORDER BY layer_date, (kind = 'opening') DESC, created_at, id",
    )
    .bind(product_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    // A negative layer with the part of its estimate not yet corrected.
    let negatives: Vec<(Uuid, BigDecimal, BigDecimal, BigDecimal)> = sqlx::query_as(
        "SELECT id, remaining_qty, unit_cost, remaining_value FROM stock_valuation_layers
         WHERE product_id = $1 AND kind = 'out' AND remaining_qty < 0
         ORDER BY layer_date, created_at, id",
    )
    .bind(product_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Loaded {
        product: ProductState {
            method,
            cost,
            quantity,
            value,
            open: open
                .into_iter()
                .map(|(id, remaining_qty, remaining_value)| OpenLayer {
                    id,
                    remaining_qty,
                    remaining_value,
                })
                .collect(),
            negatives: negatives
                .into_iter()
                .map(
                    |(id, remaining_qty, unit_cost, remaining_value)| NegativeLayer {
                        id,
                        remaining_qty,
                        unit_cost,
                        remaining_value,
                    },
                )
                .collect(),
        },
        category_id,
        valuation,
    })
}

/// Writes back what changed in the open and negative layers and the cost.
async fn store_state(
    conn: &mut PgConnection,
    product_id: Uuid,
    before: &ProductState,
    after: &ProductState,
) -> R<()> {
    for layer in &after.open {
        sqlx::query(
            "UPDATE stock_valuation_layers SET remaining_qty = $2, remaining_value = $3
             WHERE id = $1 AND (remaining_qty, remaining_value) IS DISTINCT FROM ($2, $3)",
        )
        .bind(layer.id)
        .bind(&layer.remaining_qty)
        .bind(&layer.remaining_value)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    for layer in &before.open {
        if !after.open.iter().any(|l| l.id == layer.id) {
            sqlx::query(
                "UPDATE stock_valuation_layers SET remaining_qty = 0, remaining_value = 0 WHERE id = $1",
            )
            .bind(layer.id)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
    }
    for layer in &after.negatives {
        sqlx::query(
            "UPDATE stock_valuation_layers SET remaining_qty = $2, remaining_value = $3 WHERE id = $1",
        )
        .bind(layer.id)
        .bind(&layer.remaining_qty)
        .bind(&layer.remaining_value)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    for layer in &before.negatives {
        if !after.negatives.iter().any(|l| l.id == layer.id) {
            sqlx::query(
                "UPDATE stock_valuation_layers SET remaining_qty = 0, remaining_value = 0 WHERE id = $1",
            )
                .bind(layer.id)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        }
    }
    sqlx::query(
        "UPDATE stock_valuation_products SET cost = $2, updated_at = now() WHERE product_id = $1",
    )
    .bind(product_id)
    .bind(&after.cost)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// A new layer.
struct NewLayer<'a> {
    id: Uuid,
    product_id: Uuid,
    warehouse_id: Option<Uuid>,
    movement_id: Option<Uuid>,
    parent_id: Option<Uuid>,
    kind: &'a str,
    date: NaiveDate,
    quantity: BigDecimal,
    unit_cost: BigDecimal,
    value: BigDecimal,
    remaining_qty: BigDecimal,
    remaining_value: BigDecimal,
    description: String,
    needs_entry: bool,
    landed_cost_id: Option<Uuid>,
    purchase_invoice_id: Option<Uuid>,
}

async fn insert_layer(conn: &mut PgConnection, l: NewLayer<'_>, sub: Uuid) -> R<()> {
    sqlx::query(
        "INSERT INTO stock_valuation_layers
             (id, product_id, warehouse_id, movement_id, parent_id, kind, layer_date, quantity,
              unit_cost, value, remaining_qty, remaining_value, description, needs_entry,
              landed_cost_id, purchase_invoice_id, created_by_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)",
    )
    .bind(l.id)
    .bind(l.product_id)
    .bind(l.warehouse_id)
    .bind(l.movement_id)
    .bind(l.parent_id)
    .bind(l.kind)
    .bind(l.date)
    .bind(&l.quantity)
    .bind(unit(&l.unit_cost))
    .bind(money(&l.value))
    .bind(&l.remaining_qty)
    .bind(money(&l.remaining_value))
    .bind(l.description.chars().take(255).collect::<String>())
    .bind(l.needs_entry && !l.value.is_zero())
    .bind(l.landed_cost_id)
    .bind(l.purchase_invoice_id)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Records an incoming quantity (a receipt, a return, the opening stock):
/// the layer, the corrections of negative layers it covers.
#[allow(clippy::too_many_arguments)]
async fn receive(
    conn: &mut PgConnection,
    loaded: &mut Loaded,
    product_id: Uuid,
    warehouse_id: Option<Uuid>,
    movement_id: Option<Uuid>,
    kind: &str,
    date: NaiveDate,
    quantity: &BigDecimal,
    unit_cost: &BigDecimal,
    book: bool,
    sub: Uuid,
) -> R<()> {
    let before = loaded.product.clone();
    let id = Uuid::now_v7();
    let incoming = loaded.product.incoming(id, quantity, unit_cost);
    let book = book && loaded.valuation.perpetual;
    insert_layer(
        conn,
        NewLayer {
            id,
            product_id,
            warehouse_id,
            movement_id,
            parent_id: None,
            kind,
            date,
            quantity: quantity.clone(),
            unit_cost: incoming.unit_cost.clone(),
            value: incoming.value.clone(),
            remaining_qty: incoming.remaining_qty.clone(),
            remaining_value: incoming.remaining_value.clone(),
            description: String::new(),
            needs_entry: book,
            landed_cost_id: None,
            purchase_invoice_id: None,
        },
        sub,
    )
    .await?;
    for v in &incoming.vacuum {
        if v.correction.is_zero() {
            continue;
        }
        insert_layer(
            conn,
            NewLayer {
                id: Uuid::now_v7(),
                product_id,
                warehouse_id,
                movement_id: None,
                parent_id: Some(v.negative_id),
                kind: "negative_correction",
                date,
                quantity: BigDecimal::zero(),
                unit_cost: BigDecimal::zero(),
                value: v.correction.clone(),
                remaining_qty: BigDecimal::zero(),
                remaining_value: BigDecimal::zero(),
                description: obvia::common::i18n::tr(DESC_NEGATIVE),
                needs_entry: loaded.valuation.perpetual,
                landed_cost_id: None,
                purchase_invoice_id: None,
            },
            sub,
        )
        .await?;
    }
    store_state(conn, product_id, &before, &loaded.product).await
}

// ----------------------------------------------------------------- valuation

struct Movement {
    id: Uuid,
    product_id: Uuid,
    warehouse_id: Uuid,
    movement_type: String,
    quantity: BigDecimal,
    unit_price: Option<BigDecimal>,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    date: NaiveDate,
}

/// The unit cost of goods coming back from a delivery note: what they
/// went out at (Odoo values a return at its origin move).
async fn return_cost(conn: &mut PgConnection, m: &Movement) -> R<Option<BigDecimal>> {
    let (value, quantity): (BigDecimal, BigDecimal) = sqlx::query_as(
        "SELECT coalesce(sum(-l.value), 0), coalesce(sum(-l.quantity), 0)
         FROM stock_valuation_layers l
         JOIN inventory_movements m ON m.id = l.movement_id
         WHERE m.reference_type = $1 AND m.reference_id = $2 AND l.product_id = $3 AND l.kind = 'out'",
    )
    .bind(&m.reference_type)
    .bind(m.reference_id)
    .bind(m.product_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let corrections: BigDecimal = sqlx::query_scalar(
        "SELECT coalesce(sum(-c.value), 0) FROM stock_valuation_layers c
         JOIN stock_valuation_layers l ON l.id = c.parent_id
         JOIN inventory_movements m ON m.id = l.movement_id
         WHERE m.reference_type = $1 AND m.reference_id = $2 AND l.product_id = $3",
    )
    .bind(&m.reference_type)
    .bind(m.reference_id)
    .bind(m.product_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if quantity <= BigDecimal::zero() {
        return Ok(None);
    }
    Ok(Some(unit(&((value + corrections) / quantity))))
}

async fn value_movement(conn: &mut PgConnection, m: &Movement, sub: Uuid) -> R<()> {
    // A transfer between warehouses changes no value (Odoo: an internal
    // move gets no layer).
    if m.movement_type == "transfer" || m.quantity.is_zero() {
        return Ok(());
    }
    let mut loaded = load_state(conn, m.product_id).await?;
    if m.quantity > BigDecimal::zero() {
        let is_return = m.reference_type.as_deref() == Some("delivery_notes");
        let cost = if is_return {
            return_cost(conn, m).await?
        } else {
            m.unit_price.clone()
        };
        let cost = cost.unwrap_or_else(|| loaded.product.cost.clone());
        receive(
            conn,
            &mut loaded,
            m.product_id,
            Some(m.warehouse_id),
            Some(m.id),
            if is_return { "return" } else { "in" },
            m.date,
            &m.quantity,
            &cost,
            true,
            sub,
        )
        .await
    } else {
        let before = loaded.product.clone();
        let id = Uuid::now_v7();
        let quantity = -m.quantity.clone();
        let out = loaded.product.outgoing(id, &quantity);
        insert_layer(
            conn,
            NewLayer {
                id,
                product_id: m.product_id,
                warehouse_id: Some(m.warehouse_id),
                movement_id: Some(m.id),
                parent_id: None,
                kind: "out",
                date: m.date,
                quantity: m.quantity.clone(),
                unit_cost: out.unit_cost.clone(),
                value: -out.value.clone(),
                remaining_qty: -out.missing.clone(),
                remaining_value: loaded
                    .product
                    .negatives
                    .iter()
                    .find(|n| n.id == id)
                    .map(|n| n.remaining_value.clone())
                    .unwrap_or_default(),
                description: String::new(),
                needs_entry: loaded.valuation.perpetual,
                landed_cost_id: None,
                purchase_invoice_id: None,
            },
            sub,
        )
        .await?;
        store_state(conn, m.product_id, &before, &loaded.product).await
    }
}

/// Values the movements since the start date that were not valued yet, in
/// the order they were made, and posts the entries due. Safe to repeat:
/// each movement is valued once (`stock_valuation_movements`), under a
/// lock of the whole valuation.
pub async fn run(conn: &mut PgConnection, sub: Uuid) -> R<RunResult> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('obvia_stock_valuation'))")
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let start: Option<NaiveDate> =
        sqlx::query_scalar("SELECT start_date FROM stock_valuation_settings")
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let mut valued = 0;
    if start.is_some() {
        let day = movement_day(conn).await?;
        // The company's currency: the pack's; a company of unknown country
        // (before the packs) counts in euro, as its bank statements do.
        let currency = Some(
            obvia::countries::pack_for(conn)
                .await
                .map_err(E::Repository)?
                .setup()
                .map(|s| s.currency.clone())
                .unwrap_or_else(|| "EUR".to_string()),
        );
        // Products whose movement failed: their later movements wait (the
        // order matters for FIFO), the other products go on.
        let mut blocked: Vec<Uuid> = Vec::new();
        loop {
            let batch: Vec<(
                Uuid,
                Uuid,
                Uuid,
                String,
                BigDecimal,
                Option<BigDecimal>,
                Option<String>,
                Option<Uuid>,
                NaiveDate,
                String,
            )> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT m.id, i.product_id, i.warehouse_id, m.movement_type, m.quantity,
                        m.unit_price, m.reference_type, m.reference_id, {day}, i.currency_code
                 FROM inventory_movements m
                 JOIN inventory i ON i.id = m.inventory_id
                 CROSS JOIN stock_valuation_settings s
                 WHERE {day} >= s.start_date
                   AND NOT EXISTS (SELECT 1 FROM stock_valuation_movements v WHERE v.movement_id = m.id)
                   AND NOT (i.product_id = ANY($1))
                 ORDER BY m.movement_date, m.created_at, m.id
                 LIMIT 500"
            )))
            .bind(&blocked)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            if batch.is_empty() {
                break;
            }
            for row in batch {
                if blocked.contains(&row.1) {
                    continue;
                }
                let m = Movement {
                    id: row.0,
                    product_id: row.1,
                    warehouse_id: row.2,
                    movement_type: row.3,
                    quantity: row.4,
                    unit_price: row.5,
                    reference_type: row.6,
                    reference_id: row.7,
                    date: row.8,
                };
                // Each movement in a savepoint: one that fails is kept
                // with its reason and tried again at the next run.
                let mut savepoint = sqlx::Connection::begin(&mut *conn).await.map_err(db)?;
                let result = value_one(&mut savepoint, &m, &row.9, currency.as_deref(), sub).await;
                match result {
                    Ok(()) => {
                        savepoint.commit().await.map_err(db)?;
                        valued += 1;
                    }
                    Err(e) => {
                        savepoint.rollback().await.map_err(db)?;
                        sqlx::query(
                            "INSERT INTO stock_valuation_failures (movement_id, product_id, error)
                             VALUES ($1, $2, $3)
                             ON CONFLICT (movement_id) DO UPDATE SET error = $3, failed_at = now()",
                        )
                        .bind(m.id)
                        .bind(m.product_id)
                        .bind(error_text(&e))
                        .execute(&mut *conn)
                        .await
                        .map_err(db)?;
                        blocked.push(m.product_id);
                    }
                }
            }
        }
    }
    let posted = post_waiting(conn, sub).await?;
    let (_, waiting, _, _) = counts(conn).await?;
    Ok(RunResult {
        valued,
        posted,
        waiting,
    })
}

/// Values one movement and marks it valued. A receipt priced in another
/// currency than the company's is refused: its price cannot be compared
/// with the others (no conversion; docs/stock-valuation.md).
async fn value_one(
    conn: &mut PgConnection,
    m: &Movement,
    movement_currency: &str,
    company_currency: Option<&str>,
    sub: Uuid,
) -> R<()> {
    if m.quantity > BigDecimal::zero()
        && m.unit_price.is_some()
        && m.reference_type.as_deref() != Some("delivery_notes")
        && company_currency.is_some_and(|c| c != movement_currency)
    {
        return Err(E::Rule(OTHER_CURRENCY));
    }
    value_movement(conn, m, sub).await?;
    sqlx::query("INSERT INTO stock_valuation_movements (movement_id) VALUES ($1)")
        .bind(m.id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    sqlx::query("DELETE FROM stock_valuation_failures WHERE movement_id = $1")
        .bind(m.id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(())
}

fn line(
    account: Uuid,
    debit: BigDecimal,
    credit: BigDecimal,
    description: &str,
) -> JournalEntryLineInput {
    JournalEntryLineInput {
        account_id: account,
        description: description.to_string(),
        debit,
        credit,
        customer_id: None,
        amount_currency: None,
    }
}

/// Lines of `value` between the stock account and `counter`: a positive
/// value raises the stock.
fn stock_lines(
    stock: Uuid,
    counter: Uuid,
    value: &BigDecimal,
    description: &str,
) -> Vec<JournalEntryLineInput> {
    let v = money(value);
    if v.is_zero() || stock == counter {
        return Vec::new();
    }
    let zero = BigDecimal::zero();
    if v > zero {
        vec![
            line(stock, v.clone(), zero.clone(), description),
            line(counter, zero, v, description),
        ]
    } else {
        let v = -v;
        vec![
            line(counter, v.clone(), zero.clone(), description),
            line(stock, zero, v, description),
        ]
    }
}

/// Adds up lines per account and side; drops what nets to zero.
fn merge(lines: Vec<JournalEntryLineInput>, description: &str) -> Vec<JournalEntryLineInput> {
    let mut net: BTreeMap<Uuid, BigDecimal> = BTreeMap::new();
    for l in lines {
        *net.entry(l.account_id).or_insert_with(BigDecimal::zero) += l.debit - l.credit;
    }
    let zero = BigDecimal::zero();
    let mut out: Vec<JournalEntryLineInput> = net
        .into_iter()
        .filter(|(_, v)| !money(v).is_zero())
        .map(|(account, v)| {
            if v > zero {
                line(account, money(&v), zero.clone(), description)
            } else {
                line(account, zero.clone(), money(&-v), description)
            }
        })
        .collect();
    // Debits first.
    out.sort_by_key(|l| l.debit.is_zero());
    out
}

async fn journal(conn: &mut PgConnection) -> R<Option<Uuid>> {
    sqlx::query_scalar("SELECT journal_id FROM stock_valuation_settings")
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
}

/// Posts the entries of the layers waiting for one (automated
/// categories), each in a savepoint: one that fails keeps its reason
/// (shown on the report) and waits, the others go on. A layer whose date
/// has no open fiscal year waits; in a closed VAT period it keeps its
/// date (no VAT).
pub async fn post_waiting(conn: &mut PgConnection, sub: Uuid) -> R<usize> {
    let Some(journal_id) = journal(conn).await? else {
        return Ok(0);
    };
    let layers: Vec<(Uuid, String, NaiveDate, BigDecimal, String, Option<Uuid>, Option<Uuid>, Option<Uuid>)> =
        sqlx::query_as(
            "SELECT l.id, l.kind, l.layer_date, l.value, pr.name,
                    c.stock_account_id, c.input_account_id, c.output_account_id
             FROM stock_valuation_layers l
             JOIN products pr ON pr.id = l.product_id
             LEFT JOIN stock_valuation_products vp ON vp.product_id = l.product_id
             LEFT JOIN stock_valuation_categories c
                    ON c.id = coalesce(vp.category_id, (SELECT id FROM stock_valuation_categories WHERE is_default))
             WHERE l.needs_entry AND l.entry_id IS NULL
             ORDER BY l.layer_date, l.created_at, l.id
             FOR UPDATE OF l",
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let mut posted = 0;
    for (id, kind, date, value, product, stock, input, output) in layers {
        let (Some(stock), Some(input), Some(output)) = (stock, input, output) else {
            // The category became manual or lost its accounts.
            sqlx::query("UPDATE stock_valuation_layers SET needs_entry = false WHERE id = $1")
                .bind(id)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            continue;
        };
        let counter = match kind.as_str() {
            "out" | "return" | "negative_correction" => output,
            _ => input,
        };
        let description = tr_format(DESC_VALUATION, &product);
        let lines = stock_lines(stock, counter, &value, &description);
        if lines.is_empty() {
            sqlx::query("UPDATE stock_valuation_layers SET needs_entry = false WHERE id = $1")
                .bind(id)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            continue;
        }
        let mut savepoint = sqlx::Connection::begin(&mut *conn).await.map_err(db)?;
        let result = post_generated_entry(
            &mut savepoint,
            journal_id,
            date,
            &description,
            lines,
            Some(STOCK_KIND),
            false,
            sub,
        )
        .await
        .map_err(E::Repository);
        let error = match result {
            Ok(GeneratedEntry::Posted(entry, _)) => {
                sqlx::query(
                    "UPDATE stock_valuation_layers SET entry_id = $2, entry_error = NULL WHERE id = $1",
                )
                .bind(id)
                .bind(entry)
                .execute(&mut *savepoint)
                .await
                .map_err(db)?;
                savepoint.commit().await.map_err(db)?;
                posted += 1;
                continue;
            }
            Ok(GeneratedEntry::Locked | GeneratedEntry::NoFiscalYear) => tr(NO_FISCAL_YEAR),
            Err(e) => error_text(&e),
        };
        savepoint.rollback().await.map_err(db)?;
        sqlx::query("UPDATE stock_valuation_layers SET entry_error = $2 WHERE id = $1")
            .bind(id)
            .bind(error)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    Ok(posted)
}

/// Posts an entry now or refuses (price difference, landed cost).
async fn post_now(
    conn: &mut PgConnection,
    date: NaiveDate,
    description: &str,
    lines: Vec<JournalEntryLineInput>,
    sub: Uuid,
) -> R<Option<Uuid>> {
    if lines.is_empty() {
        return Ok(None);
    }
    let journal_id = journal(conn).await?.ok_or(E::Rule(JOURNAL_REQUIRED))?;
    match post_generated_entry(
        conn,
        journal_id,
        date,
        description,
        lines,
        Some(STOCK_KIND),
        false,
        sub,
    )
    .await?
    {
        GeneratedEntry::Posted(id, _) => Ok(Some(id)),
        _ => Err(E::Rule(NO_FISCAL_YEAR)),
    }
}

// ------------------------------------------------------------ opening stock

async fn start_date(conn: &mut PgConnection) -> R<NaiveDate> {
    let start: Option<NaiveDate> =
        sqlx::query_scalar("SELECT start_date FROM stock_valuation_settings")
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    start.ok_or(E::Rule(NOT_STARTED))
}

/// Per product in stock: what was on hand on the start date.
pub async fn opening_proposal(conn: &mut PgConnection) -> R<Vec<OpeningProposal>> {
    let start = start_date(conn).await?;
    let day = movement_day(conn).await?;
    let rows: Vec<(Uuid, String, BigDecimal, BigDecimal, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT pr.id, pr.name,
                coalesce((SELECT sum(m.quantity) FROM inventory_movements m JOIN inventory i ON i.id = m.inventory_id
                          WHERE i.product_id = pr.id AND m.movement_type <> 'transfer'
                            AND {day} < $1), 0),
                coalesce(vp.cost, 0),
                EXISTS (SELECT 1 FROM stock_valuation_layers l WHERE l.product_id = pr.id AND l.kind = 'opening')
         FROM products pr
         LEFT JOIN stock_valuation_products vp ON vp.product_id = pr.id
         WHERE pr.deleted_at IS NULL
         ORDER BY lower(pr.name)"
    )))
    .bind(start)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .filter(|r| r.2 > BigDecimal::zero() || r.4)
        .map(
            |(product_id, product_name, quantity, cost, already_opened)| OpeningProposal {
                product_id,
                product_name,
                quantity,
                cost,
                already_opened,
            },
        )
        .collect())
}

/// The opening stock: a layer per line on the start date, at its unit
/// cost (the first layer of FIFO). Booked only when asked (automated
/// categories): usually the stock account already holds the balance.
pub async fn opening(conn: &mut PgConnection, input: &OpeningInput, sub: Uuid) -> R<RunResult> {
    let start = start_date(conn).await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('obvia_stock_valuation'))")
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    for l in &input.lines {
        let quantity = amount(&l.quantity, "quantity")?;
        let cost = amount(&l.unit_cost, "unit_cost")?;
        if quantity <= BigDecimal::zero() {
            return Err(E::Rule(OPENING_QUANTITY));
        }
        let mut loaded = load_state(conn, l.product_id).await?;
        // Once per product (also twice in the same request).
        let opened: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM stock_valuation_layers WHERE product_id = $1 AND kind = 'opening')",
        )
        .bind(l.product_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if opened {
            return Err(E::Rule(ALREADY_OPENED));
        }
        receive(
            conn,
            &mut loaded,
            l.product_id,
            None,
            None,
            "opening",
            start,
            &quantity,
            &cost,
            input.book,
            sub,
        )
        .await?;
    }
    sqlx::query(
        "UPDATE stock_valuation_layers SET description = $1 WHERE kind = 'opening' AND description = ''",
    )
    .bind(obvia::common::i18n::tr(DESC_OPENING))
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    run(conn, sub).await
}

// ---------------------------------------------------------- price difference

/// The vendor bill price differs from the receipt price (Odoo: price
/// difference on a bill linked to a receipt): the part still in stock
/// goes to the layer, the part sold to the cost of goods sold. The manual
/// action, once per receipt; a receipt of a purchase order gets its price
/// difference from the bill instead (`obvia-purchase-orders`).
pub async fn price_difference(
    conn: &mut PgConnection,
    input: &PriceDifferenceInput,
    sub: Uuid,
) -> R<Option<Uuid>> {
    let billed = amount(&input.unit_cost, "unit_cost")?;
    let row: Option<(String, BigDecimal, BigDecimal, Option<String>)> = sqlx::query_as(
        "SELECT l.kind, l.quantity, l.unit_cost, m.reference_type
         FROM stock_valuation_layers l LEFT JOIN inventory_movements m ON m.id = l.movement_id
         WHERE l.id = $1",
    )
    .bind(input.layer_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((kind, quantity, received, reference)) = row else {
        return Err(E::Repository(RepositoryError::from(
            sqlx::Error::RowNotFound,
        )));
    };
    if kind != "in" {
        return Err(E::Rule(NOT_A_RECEIPT));
    }
    if reference.as_deref() == Some(PURCHASE_RECEIPTS) {
        return Err(E::Rule(FROM_PURCHASE_ORDER));
    }
    let done: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM stock_valuation_layers WHERE parent_id = $1 AND kind = 'price_difference')",
    )
    .bind(input.layer_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if done {
        return Err(E::Rule(ALREADY_DIFFERENCE));
    }
    let product = layer_product(conn, input.layer_id).await?;
    let method = load_state(conn, product).await?.product.method;
    if method == CostMethod::Standard {
        return Err(E::Rule(STANDARD_NO_DIFFERENCE));
    }
    let remaining: BigDecimal =
        sqlx::query_scalar("SELECT remaining_qty FROM stock_valuation_layers WHERE id = $1")
            .bind(input.layer_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let (in_stock, consumed) = engine::price_difference(&quantity, &remaining, &received, &billed);
    if in_stock.is_zero() && consumed.is_zero() {
        return Err(E::Rule(NOTHING_TO_BOOK));
    }
    book_price_difference(
        conn,
        input.layer_id,
        &in_stock,
        &consumed,
        input.date,
        input.purchase_invoice_id,
        sub,
    )
    .await
}

/// The stock movements of the receipts of purchase orders carry this
/// reference (`obvia-purchase-orders`).
pub const PURCHASE_RECEIPTS: &str = "purchase_receipts";
pub const FROM_PURCHASE_ORDER: &str =
    "Ez a beérkezés beszerzési rendelésből jön: az árkülönbözetét a szállítói számla könyveli";

async fn layer_product(conn: &mut PgConnection, layer_id: Uuid) -> R<Uuid> {
    sqlx::query_scalar("SELECT product_id FROM stock_valuation_layers WHERE id = $1")
        .bind(layer_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
}

/// Books a price difference of receipt layer `layer_id`: `in_stock` on the
/// layer (and the stock account), `consumed` to the stock output account,
/// both against the stock input account (automated valuation only). The
/// value-only layer's id; none when both are zero. Runs under the
/// valuation lock of the caller.
pub async fn book_price_difference(
    conn: &mut PgConnection,
    layer_id: Uuid,
    in_stock: &BigDecimal,
    consumed: &BigDecimal,
    date: NaiveDate,
    purchase_invoice_id: Option<Uuid>,
    sub: Uuid,
) -> R<Option<Uuid>> {
    if in_stock.is_zero() && consumed.is_zero() {
        return Ok(None);
    }
    let (product_id, warehouse_id, product): (Uuid, Option<Uuid>, String) = sqlx::query_as(
        "SELECT l.product_id, l.warehouse_id, pr.name
         FROM stock_valuation_layers l JOIN products pr ON pr.id = l.product_id
         WHERE l.id = $1",
    )
    .bind(layer_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let mut loaded = load_state(conn, product_id).await?;
    let description = tr_format(DESC_PRICE_DIFFERENCE, &product);
    let mut entry = None;
    if loaded.valuation.perpetual
        && let (Some(stock), Some(input_account), Some(output)) = (
            loaded.valuation.stock,
            loaded.valuation.input,
            loaded.valuation.output,
        )
    {
        let mut lines = stock_lines(stock, input_account, in_stock, &description);
        // The part already sold: from the price difference (stock input)
        // to the cost of goods sold (stock output).
        lines.extend(stock_lines(output, input_account, consumed, &description));
        entry = post_now(conn, date, &description, merge(lines, &description), sub).await?;
    }
    let before = loaded.product.clone();
    let id = Uuid::now_v7();
    loaded.product.add_value(layer_id, in_stock);
    insert_layer(
        conn,
        NewLayer {
            id,
            product_id,
            warehouse_id,
            movement_id: None,
            parent_id: Some(layer_id),
            kind: "price_difference",
            date,
            quantity: BigDecimal::zero(),
            unit_cost: BigDecimal::zero(),
            value: in_stock.clone(),
            remaining_qty: BigDecimal::zero(),
            remaining_value: BigDecimal::zero(),
            description,
            needs_entry: false,
            landed_cost_id: None,
            purchase_invoice_id,
        },
        sub,
    )
    .await?;
    if let Some(entry) = entry {
        sqlx::query("UPDATE stock_valuation_layers SET entry_id = $2 WHERE id = $1")
            .bind(id)
            .bind(entry)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    store_state(conn, product_id, &before, &loaded.product).await?;
    Ok(Some(id))
}

// --------------------------------------------------------------------- layers

pub async fn layers(conn: &mut PgConnection, product_id: Option<Uuid>) -> R<Vec<LayerRow>> {
    sqlx::query_as(
        "SELECT l.id, l.product_id, pr.name AS product_name, w.name AS warehouse_name,
                l.movement_id, l.parent_id, l.kind, l.layer_date, l.quantity, l.unit_cost, l.value,
                l.remaining_qty, l.remaining_value, l.description, l.needs_entry, l.entry_id,
                CASE WHEN e.id IS NOT NULL THEN j.code || '/' || fy.name || '/' || lpad(e.number::text, greatest(5, length(e.number::text)), '0') END AS entry_number,
                l.landed_cost_id
         FROM stock_valuation_layers l
         JOIN products pr ON pr.id = l.product_id
         LEFT JOIN warehouses w ON w.id = l.warehouse_id
         LEFT JOIN accounting_entries e ON e.id = l.entry_id
         LEFT JOIN accounting_journals j ON j.id = e.journal_id
         LEFT JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
         WHERE $1::uuid IS NULL OR l.product_id = $1
         ORDER BY l.layer_date DESC, l.created_at DESC
         LIMIT 2000",
    )
    .bind(product_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

// ------------------------------------------------------------- landed costs

const RECEIPT_SELECT: &str = "SELECT l.movement_id, l.id AS layer_id, l.layer_date, l.product_id,
        pr.name AS product_name, w.name AS warehouse_name, l.quantity, l.remaining_qty,
        l.value + coalesce((SELECT sum(c.value) FROM stock_valuation_layers c WHERE c.parent_id = l.id), 0) AS value,
        coalesce(c.cost_method, 'fifo') AS cost_method
     FROM stock_valuation_layers l
     JOIN products pr ON pr.id = l.product_id
     LEFT JOIN warehouses w ON w.id = l.warehouse_id
     LEFT JOIN stock_valuation_products vp ON vp.product_id = l.product_id
     LEFT JOIN stock_valuation_categories c
            ON c.id = coalesce(vp.category_id, (SELECT id FROM stock_valuation_categories WHERE is_default))
     WHERE l.kind = 'in' AND l.movement_id IS NOT NULL";

/// Incoming layers of the last year a landed cost can go to.
pub async fn receipts(conn: &mut PgConnection) -> R<Vec<Receipt>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{RECEIPT_SELECT} AND l.layer_date >= current_date - 366 ORDER BY l.layer_date DESC, l.created_at DESC LIMIT 500"
    )))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

const LANDED_HEAD: &str = "SELECT lc.id, lc.number, lc.cost_date, lc.status, lc.description,
        lc.purchase_invoice_id, pi.supplier_number AS purchase_invoice_number, lc.entry_id,
        coalesce((SELECT sum(amount) FROM landed_cost_lines WHERE landed_cost_id = lc.id), 0) AS amount_total,
        (SELECT count(*) FROM landed_cost_receipts WHERE landed_cost_id = lc.id) AS receipt_count,
        lc.updated_at
     FROM landed_costs lc LEFT JOIN purchase_invoices pi ON pi.id = lc.purchase_invoice_id";

pub async fn landed_costs(conn: &mut PgConnection) -> R<Vec<LandedCostHead>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{LANDED_HEAD} ORDER BY lc.cost_date DESC, lc.created_at DESC"
    )))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

struct Split {
    receipts: Vec<Receipt>,
    rows: Vec<(LandedCostLine, Receipt, Target, BigDecimal)>,
}

async fn compute_split(conn: &mut PgConnection, id: Uuid) -> R<Split> {
    let lines: Vec<LandedCostLine> = sqlx::query_as(
        "SELECT id, line_no, description, amount, split_method, account_id
         FROM landed_cost_lines WHERE landed_cost_id = $1 ORDER BY line_no",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let receipts: Vec<Receipt> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{RECEIPT_SELECT} AND l.movement_id IN (SELECT movement_id FROM landed_cost_receipts WHERE landed_cost_id = $1)
         ORDER BY l.layer_date, l.created_at"
    )))
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut targets = Vec::new();
    for r in &receipts {
        let (weight, volume): (BigDecimal, BigDecimal) = sqlx::query_as(
            "SELECT coalesce((SELECT weight FROM stock_valuation_products WHERE product_id = $1), 0),
                    coalesce((SELECT volume FROM stock_valuation_products WHERE product_id = $1), 0)",
        )
        .bind(r.product_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        targets.push(Target {
            quantity: r.quantity.clone(),
            weight: weight * &r.quantity,
            volume: volume * &r.quantity,
            former_cost: r.value.clone(),
        });
    }
    let mut rows = Vec::new();
    for l in &lines {
        let method = SplitMethod::parse(&l.split_method).unwrap_or(SplitMethod::Equal);
        let shares = landed::split(&l.amount, method, &targets);
        for ((r, t), share) in receipts.iter().zip(&targets).zip(shares) {
            rows.push((l.clone(), r.clone(), t.clone(), share));
        }
    }
    Ok(Split { receipts, rows })
}

pub async fn landed_cost(conn: &mut PgConnection, id: Uuid) -> R<LandedCost> {
    let head: LandedCostHead = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{LANDED_HEAD} WHERE lc.id = $1"
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let lines: Vec<LandedCostLine> = sqlx::query_as(
        "SELECT id, line_no, description, amount, split_method, account_id
         FROM landed_cost_lines WHERE landed_cost_id = $1 ORDER BY line_no",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let (receipts, adjustments) = if head.status == "done" {
        let split = compute_split(conn, id).await?;
        let adjustments: Vec<Adjustment> = sqlx::query_as(
            "SELECT a.cost_line_id, cl.description AS cost_line, a.movement_id, pr.name AS product_name,
                    a.quantity, a.weight, a.volume, a.former_cost, a.additional_cost
             FROM landed_cost_adjustments a
             JOIN landed_cost_lines cl ON cl.id = a.cost_line_id
             JOIN products pr ON pr.id = a.product_id
             WHERE a.landed_cost_id = $1 ORDER BY cl.line_no, pr.name",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        (split.receipts, adjustments)
    } else {
        let split = compute_split(conn, id).await?;
        let adjustments = split
            .rows
            .iter()
            .map(|(l, r, t, share)| Adjustment {
                cost_line_id: l.id,
                cost_line: l.description.clone(),
                movement_id: r.movement_id,
                product_name: r.product_name.clone(),
                quantity: t.quantity.clone(),
                weight: t.weight.clone(),
                volume: t.volume.clone(),
                former_cost: t.former_cost.clone(),
                additional_cost: share.clone(),
            })
            .collect();
        (split.receipts, adjustments)
    };
    Ok(LandedCost {
        head,
        lines,
        receipts,
        adjustments,
    })
}

pub async fn save_landed_cost(
    conn: &mut PgConnection,
    input: &LandedCostInput,
    sub: Uuid,
) -> R<LandedCost> {
    let mut lines = Vec::new();
    for (i, l) in input.lines.iter().enumerate() {
        // Negative: a correction of a validated landed cost (Odoo allows
        // it too).
        let value = signed_amount(&l.amount, "amount")?;
        let method = SplitMethod::parse(&l.split_method).ok_or(E::Rule(INVALID_METHOD))?;
        if money(&value).is_zero() || l.description.trim().is_empty() {
            return Err(E::Rule(NO_COST_LINES));
        }
        lines.push((
            i as i32 + 1,
            l.description.trim().to_string(),
            money(&value),
            method,
            l.account_id,
        ));
    }
    let id = match input.id {
        Some(id) => {
            let status: String =
                sqlx::query_scalar("SELECT status FROM landed_costs WHERE id = $1 FOR UPDATE")
                    .bind(id)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(db)?;
            if status != "draft" {
                return Err(E::Rule(NOT_DRAFT));
            }
            sqlx::query(
                "UPDATE landed_costs SET cost_date = $2, description = $3, purchase_invoice_id = $4 WHERE id = $1",
            )
            .bind(id)
            .bind(input.cost_date)
            .bind(input.description.trim())
            .bind(input.purchase_invoice_id)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            sqlx::query("DELETE FROM landed_cost_lines WHERE landed_cost_id = $1")
                .bind(id)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            sqlx::query("DELETE FROM landed_cost_receipts WHERE landed_cost_id = $1")
                .bind(id)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            id
        }
        None => sqlx::query_scalar(
            "INSERT INTO landed_costs (cost_date, description, purchase_invoice_id, created_by_id)
             VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(input.cost_date)
        .bind(input.description.trim())
        .bind(input.purchase_invoice_id)
        .bind(sub)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?,
    };
    for (no, description, value, method, account) in lines {
        sqlx::query(
            "INSERT INTO landed_cost_lines (landed_cost_id, line_no, description, amount, split_method, account_id)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(no)
        .bind(description)
        .bind(value)
        .bind(method.key())
        .bind(account)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    for movement in &input.receipts {
        sqlx::query(
            "INSERT INTO landed_cost_receipts (landed_cost_id, movement_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(movement)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    landed_cost(conn, id).await
}

pub async fn delete_landed_cost(conn: &mut PgConnection, id: Uuid) -> R<()> {
    let status: String =
        sqlx::query_scalar("SELECT status FROM landed_costs WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    if status != "draft" {
        return Err(E::Rule(NOT_DRAFT));
    }
    sqlx::query("DELETE FROM landed_costs WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(())
}

pub async fn cancel_landed_cost(conn: &mut PgConnection, id: Uuid) -> R<LandedCost> {
    let n = sqlx::query(
        "UPDATE landed_costs SET status = 'cancelled' WHERE id = $1 AND status = 'draft'",
    )
    .bind(id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    if n.rows_affected() == 0 {
        return Err(E::Rule(NOT_DRAFT));
    }
    landed_cost(conn, id).await
}

/// Validates a landed cost (Odoo `button_validate`): the shares of each
/// cost line per receipt are kept; the part of each receipt still in
/// stock becomes a value-only layer on it; automated products get one
/// entry: the cost accounts against stock (the part still in stock, the
/// same amount as the layer) and stock output (the part delivered). A
/// negative landed cost lowers the layers, never below zero.
pub async fn validate_landed_cost(conn: &mut PgConnection, id: Uuid, sub: Uuid) -> R<LandedCost> {
    let (status, date): (String, NaiveDate) =
        sqlx::query_as("SELECT status, cost_date FROM landed_costs WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    if status != "draft" {
        return Err(E::Rule(NOT_DRAFT));
    }
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('obvia_stock_valuation'))")
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let split = compute_split(conn, id).await?;
    let receipt_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM landed_cost_receipts WHERE landed_cost_id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    if receipt_count == 0 {
        return Err(E::Rule(NO_RECEIPTS));
    }
    if split.receipts.len() as i64 != receipt_count
        || split.receipts.iter().any(|r| r.cost_method == "standard")
    {
        return Err(E::Rule(RECEIPT_NOT_VALUED));
    }
    if split.rows.is_empty() {
        return Err(E::Rule(NO_COST_LINES));
    }
    let year = date.year();
    let number = obvia::tenant::sales::repository::next_document_number(conn, "landed_cost", year)
        .await
        .map_err(E::Repository)?;
    let number = format!("LC/{year}/{number:04}");
    let description = tr_format(DESC_LANDED_COST, &number);
    let mut entry_lines = Vec::new();
    let mut per_receipt: BTreeMap<Uuid, BigDecimal> = BTreeMap::new();
    let zero = BigDecimal::zero();
    for (l, r, t, share) in &split.rows {
        sqlx::query(
            "INSERT INTO landed_cost_adjustments (landed_cost_id, cost_line_id, movement_id, product_id,
                 quantity, weight, volume, former_cost, additional_cost)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(l.id)
        .bind(r.movement_id)
        .bind(r.product_id)
        .bind(&t.quantity)
        .bind(&t.weight)
        .bind(&t.volume)
        .bind(money(&t.former_cost))
        .bind(share)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        *per_receipt
            .entry(r.layer_id)
            .or_insert_with(BigDecimal::zero) += share;
        // The cost account of the line is credited by its share.
        let loaded = load_state(conn, r.product_id).await?;
        if loaded.valuation.perpetual
            && let (Some(_), Some(input), Some(_)) = (
                loaded.valuation.stock,
                loaded.valuation.input,
                loaded.valuation.output,
            )
        {
            entry_lines.push(line(
                l.account_id.unwrap_or(input),
                zero.clone(),
                share.clone(),
                &description,
            ));
        }
    }
    // Per receipt: stock gets exactly what its layer gets, output the rest
    // (one rounding per receipt, so the stock account equals the layers).
    for r in &split.receipts {
        let Some(total) = per_receipt.get(&r.layer_id) else {
            continue;
        };
        let loaded = load_state(conn, r.product_id).await?;
        let (remaining_qty, remaining_value): (BigDecimal, BigDecimal) = sqlx::query_as(
            "SELECT remaining_qty, remaining_value FROM stock_valuation_layers WHERE id = $1",
        )
        .bind(r.layer_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let (in_stock, out) = landed::in_stock_share(total, &r.quantity, &remaining_qty);
        if &remaining_value + &in_stock < zero {
            return Err(E::Rule(LANDED_TOO_LOW));
        }
        if loaded.valuation.perpetual
            && let (Some(stock), Some(_), Some(output)) = (
                loaded.valuation.stock,
                loaded.valuation.input,
                loaded.valuation.output,
            )
        {
            entry_lines.push(line(stock, in_stock, zero.clone(), &description));
            entry_lines.push(line(output, out, zero.clone(), &description));
        }
    }
    let entry = post_now(
        conn,
        date,
        &description,
        merge(entry_lines, &description),
        sub,
    )
    .await?;
    for r in &split.receipts {
        let Some(total) = per_receipt.get(&r.layer_id) else {
            continue;
        };
        let mut loaded = load_state(conn, r.product_id).await?;
        let remaining: BigDecimal =
            sqlx::query_scalar("SELECT remaining_qty FROM stock_valuation_layers WHERE id = $1")
                .bind(r.layer_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        let (in_stock, _) = landed::in_stock_share(total, &r.quantity, &remaining);
        if in_stock.is_zero() {
            continue;
        }
        let before = loaded.product.clone();
        loaded.product.add_value(r.layer_id, &in_stock);
        insert_layer(
            conn,
            NewLayer {
                id: Uuid::now_v7(),
                product_id: r.product_id,
                warehouse_id: None,
                movement_id: None,
                parent_id: Some(r.layer_id),
                kind: "landed_cost",
                date,
                quantity: BigDecimal::zero(),
                unit_cost: BigDecimal::zero(),
                value: in_stock,
                remaining_qty: BigDecimal::zero(),
                remaining_value: BigDecimal::zero(),
                description: description.clone(),
                needs_entry: false,
                landed_cost_id: Some(id),
                purchase_invoice_id: None,
            },
            sub,
        )
        .await?;
        store_state(conn, r.product_id, &before, &loaded.product).await?;
    }
    if let Some(entry) = entry {
        sqlx::query("UPDATE stock_valuation_layers SET entry_id = $2 WHERE landed_cost_id = $1 AND entry_id IS NULL")
            .bind(id)
            .bind(entry)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    sqlx::query(
        "UPDATE landed_costs SET status = 'done', number = $2, entry_id = $3, validated_at = now(),
             validated_by_id = $4
         WHERE id = $1",
    )
    .bind(id)
    .bind(&number)
    .bind(entry)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    landed_cost(conn, id).await
}

// -------------------------------------------------------------------- report

/// The Stock Valuation report on `as_of` (Odoo: Inventory > Reporting >
/// Stock Valuation, at a date): per product the sum of its layers up to
/// that day, per warehouse the stock of that day at the product's unit
/// value, per category, and the stock accounts against the books.
pub async fn report(conn: &mut PgConnection, as_of: NaiveDate) -> R<ValuationReport> {
    let start: Option<NaiveDate> =
        sqlx::query_scalar("SELECT start_date FROM stock_valuation_settings")
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let day = movement_day(conn).await?;
    let products: Vec<(Uuid, String, String, String, String, BigDecimal, BigDecimal, BigDecimal)> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT pr.id, pr.name, coalesce(c.name, ''), coalesce(c.cost_method, 'fifo'),
                    coalesce(c.valuation, 'periodic'),
                    coalesce(sum(l.quantity), 0), coalesce(sum(l.value), 0),
                    coalesce((SELECT sum(m.quantity) FROM inventory_movements m JOIN inventory i ON i.id = m.inventory_id
                              WHERE i.product_id = pr.id AND {day} <= $1), 0)
             FROM products pr
             LEFT JOIN stock_valuation_layers l ON l.product_id = pr.id AND l.layer_date <= $1
             LEFT JOIN stock_valuation_products vp ON vp.product_id = pr.id
             LEFT JOIN stock_valuation_categories c
                    ON c.id = coalesce(vp.category_id, (SELECT id FROM stock_valuation_categories WHERE is_default))
             GROUP BY pr.id, pr.name, c.name, c.cost_method, c.valuation
             HAVING coalesce(sum(l.quantity), 0) <> 0 OR coalesce(sum(l.value), 0) <> 0
                 OR (SELECT coalesce(sum(m.quantity), 0) FROM inventory_movements m JOIN inventory i ON i.id = m.inventory_id
                     WHERE i.product_id = pr.id AND {day} <= $1) <> 0
             ORDER BY lower(pr.name)"
        )))
        .bind(as_of)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let locations: Vec<(Uuid, String, BigDecimal)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT i.product_id, w.name, sum(m.quantity)
         FROM inventory_movements m JOIN inventory i ON i.id = m.inventory_id
         JOIN warehouses w ON w.id = i.warehouse_id
         WHERE {day} <= $1
         GROUP BY i.product_id, w.name HAVING sum(m.quantity) <> 0
         ORDER BY w.name"
    )))
    .bind(as_of)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut rows = Vec::new();
    let mut categories: BTreeMap<String, (String, BigDecimal)> = BTreeMap::new();
    let mut total = BigDecimal::zero();
    let mut quantity_differs = false;
    for (id, name, category, method, valuation, quantity, value, stock_quantity) in products {
        let unit_value = if quantity.is_zero() {
            BigDecimal::zero()
        } else {
            unit(&(&value / &quantity))
        };
        if start.is_some_and(|s| as_of >= s) && quantity != stock_quantity {
            quantity_differs = true;
        }
        let locations = locations
            .iter()
            .filter(|(p, _, _)| *p == id)
            .map(|(_, warehouse, q)| LocationValue {
                warehouse_name: warehouse.clone(),
                quantity: q.clone(),
                value: money(&(q * &unit_value)),
            })
            .collect();
        let entry = categories
            .entry(category.clone())
            .or_insert_with(|| (valuation.clone(), BigDecimal::zero()));
        entry.1 += &value;
        total += &value;
        rows.push(ReportRow {
            product_id: id,
            product_name: name,
            category_name: category,
            cost_method: method,
            valuation,
            quantity,
            value,
            unit_value,
            stock_quantity,
            locations,
        });
    }
    // The stock accounts of the categories against the books.
    let accounts: Vec<(Uuid, String, String, bool, BigDecimal, BigDecimal)> = sqlx::query_as(
        "WITH cat AS (
             SELECT c.id, c.stock_account_id, c.valuation, c.is_default FROM stock_valuation_categories c
             WHERE c.stock_account_id IS NOT NULL),
         val AS (
             SELECT cat.stock_account_id, coalesce(sum(l.value), 0) AS value
             FROM cat
             LEFT JOIN stock_valuation_products vp ON vp.category_id = cat.id OR (cat.is_default AND vp.category_id IS NULL)
             LEFT JOIN stock_valuation_layers l ON l.product_id = vp.product_id AND l.layer_date <= $1
             GROUP BY cat.stock_account_id)
         SELECT a.id, a.code, a.name,
                bool_and(cat.valuation = 'periodic'),
                coalesce((SELECT sum(el.debit - el.credit) FROM accounting_entry_lines el
                          JOIN accounting_entries e ON e.id = el.entry_id
                          WHERE el.account_id = a.id AND e.status = 'posted' AND e.entry_date <= $1), 0),
                coalesce((SELECT value FROM val WHERE val.stock_account_id = a.id), 0)
         FROM cat JOIN accounting_accounts a ON a.id = cat.stock_account_id
         GROUP BY a.id, a.code, a.name ORDER BY a.code",
    )
    .bind(as_of)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let accounts: Vec<Reconciliation> = accounts
        .into_iter()
        .map(
            |(account_id, code, name, periodic, book, valuation)| Reconciliation {
                account_id,
                account_code: code,
                account_name: name,
                difference: money(&(&book - &valuation)),
                book_balance: money(&book),
                valuation: money(&valuation),
                periodic,
            },
        )
        .collect();
    let (pending_movements, waiting_entries, _, _) = counts(conn).await?;
    let failures: Vec<ValuationFailure> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT 'movement' AS kind, pr.name AS product_name, {day} AS date, f.error
         FROM stock_valuation_failures f
         JOIN inventory_movements m ON m.id = f.movement_id
         JOIN products pr ON pr.id = f.product_id
         UNION ALL
         SELECT 'entry', pr.name, l.layer_date, l.entry_error
         FROM stock_valuation_layers l JOIN products pr ON pr.id = l.product_id
         WHERE l.needs_entry AND l.entry_id IS NULL AND l.entry_error IS NOT NULL
         ORDER BY 3, 2"
    )))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut warnings = Vec::new();
    if !failures.is_empty() {
        warnings.push("failures".to_string());
    }
    if start.is_none() {
        warnings.push("not_started".to_string());
    }
    if pending_movements > 0 {
        warnings.push("pending_movements".to_string());
    }
    if waiting_entries > 0 {
        warnings.push("waiting_entries".to_string());
    }
    if accounts
        .iter()
        .any(|a| !a.periodic && !a.difference.is_zero())
    {
        warnings.push("accounts_differ".to_string());
    }
    if quantity_differs {
        warnings.push("quantity_differs".to_string());
    }
    Ok(ValuationReport {
        as_of,
        start_date: start,
        rows,
        categories: categories
            .into_iter()
            .map(|(name, (valuation, value))| CategoryTotal {
                name,
                valuation,
                value,
            })
            .collect(),
        total,
        accounts,
        warnings,
        pending_movements,
        waiting_entries,
        failures,
    })
}

// ------------------------------------------------------------------- closing

pub async fn closings(conn: &mut PgConnection) -> R<Vec<Closing>> {
    let rows: Vec<(NaiveDate, BigDecimal, BigDecimal, Option<Uuid>)> = sqlx::query_as(
        "SELECT closing_date, stock_value, booked_before, entry_id FROM stock_valuation_closings ORDER BY closing_date DESC",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(
            |(closing_date, stock_value, booked_before, entry_id)| Closing {
                closing_date,
                stock_value,
                booked_before,
                entry_id,
            },
        )
        .collect())
}

/// The closing entry of a manual (periodic) valuation on `date`: per stock
/// account of the manual categories, the difference between the report
/// and the books goes against the stock variation account (Belgian
/// practice for small companies: 34 / 6094).
pub async fn closing(conn: &mut PgConnection, date: NaiveDate, sub: Uuid) -> R<Closing> {
    // The valuation's lock: no run, opening or landed cost between the
    // report and the entry.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('obvia_stock_valuation'))")
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM stock_valuation_closings WHERE closing_date = $1)",
    )
    .bind(date)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if exists {
        return Err(E::Rule(CLOSING_EXISTS));
    }
    let missing: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM stock_valuation_categories
                        WHERE valuation = 'periodic' AND (stock_account_id IS NULL OR input_account_id IS NULL))",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if missing {
        return Err(E::Rule(CLOSING_ACCOUNTS));
    }
    let report = report(conn, date).await?;
    let variation: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT DISTINCT ON (stock_account_id) stock_account_id, input_account_id
         FROM stock_valuation_categories WHERE valuation = 'periodic' ORDER BY stock_account_id, is_default DESC",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let description = tr_format(DESC_CLOSING, date);
    let mut lines = Vec::new();
    let mut stock_value = BigDecimal::zero();
    let mut booked = BigDecimal::zero();
    for a in report.accounts.iter().filter(|a| a.periodic) {
        let Some((_, counter)) = variation.iter().find(|(s, _)| *s == a.account_id) else {
            continue;
        };
        stock_value += &a.valuation;
        booked += &a.book_balance;
        lines.extend(stock_lines(
            a.account_id,
            *counter,
            &(&a.valuation - &a.book_balance),
            &description,
        ));
    }
    let lines = merge(lines, &description);
    if lines.is_empty() {
        return Err(E::Rule(NOTHING_TO_BOOK));
    }
    let journal_id = journal(conn).await?.ok_or(E::Rule(JOURNAL_REQUIRED))?;
    let entry = match post_generated_entry(
        conn,
        journal_id,
        date,
        &description,
        lines,
        Some("stock_closing"),
        false,
        sub,
    )
    .await?
    {
        GeneratedEntry::Posted(id, _) => id,
        _ => return Err(E::Rule(NO_FISCAL_YEAR)),
    };
    sqlx::query(
        "INSERT INTO stock_valuation_closings (closing_date, stock_value, booked_before, entry_id, created_by_id)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(date)
    .bind(money(&stock_value))
    .bind(money(&booked))
    .bind(entry)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Closing {
        closing_date: date,
        stock_value: money(&stock_value),
        booked_before: money(&booked),
        entry_id: Some(entry),
    })
}

/// The number of things to do for the start page: movements not valued,
/// entries waiting, and movements or entries that failed.
pub async fn todo(conn: &mut PgConnection) -> R<(i64, i64, i64)> {
    let (pending, waiting, _, failed) = counts(conn).await?;
    Ok((pending, waiting, failed))
}
