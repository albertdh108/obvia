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

//! Grid amounts in the database: computed from the document of an entry
//! when it is posted, and filled in once for entries posted before the VAT
//! return existed.

use crate::tenant::document_currency::DocumentTable;
use crate::common::error::{RepositoryError, RepositoryResult};
use crate::tenant::purchase_invoices::repository::{lines_on, posted_costs, totals_of};
use crate::tenant::sales::model::{SalesLineRow, document_totals};
use crate::tenant::sales::repository::{LineTable, get_lines};
use crate::tenant::vat_return::pack::{
    Grids, MarginPosted, Pack, PurchaseFacts, PurchaseLineFacts, Region, SaleLineFacts, Supply,
    party_country, region,
};
use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use std::collections::HashMap;
use uuid::Uuid;

/// A line uses a tax rate the VAT return has no grid for.
pub const UNMAPPED_TAX: &str =
    "A tétel adókulcsa nem szerepel az áfabevallásban; válasszon másik adókulcsot";

/// The company's pack has VAT return grids, but none for this date.
pub const NO_GRIDS: &str = "Erre a dátumra az Obviában nincsenek áfabevallási rovatok";

/// Whether the company's country pack has a VAT return at all (grids valid
/// today).
pub async fn has_vat_return(conn: &mut PgConnection) -> RepositoryResult<bool> {
    Ok(crate::countries::pack_for(conn)
        .await?
        .vat_return(crate::countries::eu::today())
        .is_some())
}

/// The VAT return grids of the company's country pack valid on `on` (the
/// start of the period), `None` when the pack has no VAT return. A pack
/// with a VAT return but no grids for `on` is refused with [`NO_GRIDS`], so
/// no return is made for a period it could never close.
pub async fn pack_on(
    conn: &mut PgConnection,
    on: NaiveDate,
) -> RepositoryResult<Option<&'static Pack>> {
    let pack = crate::countries::pack_for(conn).await?;
    match pack.vat_return(on) {
        Some(grids) => Ok(Some(grids)),
        None if pack.vat_return(crate::countries::eu::today()).is_some() => {
            Err(RepositoryError::VatRule(NO_GRIDS))
        }
        None => Ok(None),
    }
}

async fn address_country(
    conn: &mut PgConnection,
    customer_id: Uuid,
) -> RepositoryResult<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT a.country_code FROM customers c JOIN address a ON a.id = c.billing_address
         WHERE c.id = $1",
    )
    .bind(customer_id)
    .fetch_optional(&mut *conn)
    .await?)
}

/// The purchase price of the goods of a margin-scheme line: quantity ×
/// purchase price per unit, in cents; `None` for other lines.
pub fn margin_cost(supply: Option<Supply>, row: &SalesLineRow) -> Option<BigDecimal> {
    if supply != Some(Supply::Margin) {
        return None;
    }
    let price = row.purchase_price.clone().unwrap_or_default();
    Some(crate::tenant::sales::calc::cents(&(&row.quantity * price)))
}

/// The region of the customer of a sales document, from the copy of the
/// customer on the document (VAT number, address), else the address.
pub async fn sale_region(
    conn: &mut PgConnection,
    pack: &Pack,
    customer_id: Uuid,
    copy: &Value,
    on: NaiveDate,
) -> RepositoryResult<Region> {
    let vat_number = copy.get("vat_number").and_then(Value::as_str);
    let mut country = copy
        .pointer("/address_parts/country_code")
        .and_then(Value::as_str)
        .map(str::to_string);
    if country.is_none() {
        country = address_country(conn, customer_id).await?;
    }
    let party = party_country(vat_number, country.as_deref());
    Ok(region(&pack.country, party.as_deref(), on))
}

/// The grids of the sales document posted as `entry_id`, if it is one.
/// The rate of a document in another currency than the company's.
async fn foreign_rate(
    conn: &mut PgConnection,
    table: DocumentTable,
    id: Uuid,
) -> RepositoryResult<Option<BigDecimal>> {
    let currency = crate::tenant::document_currency::of_document(conn, table, id).await?;
    let company = crate::tenant::document_currency::company_currency(conn).await?;
    Ok((currency.code != company).then_some(currency.rate))
}

async fn sale_grids(
    conn: &mut PgConnection,
    pack: &Pack,
    entry_id: Uuid,
) -> RepositoryResult<Option<Grids>> {
    let doc: Option<(Uuid, String, Uuid, Option<Value>, NaiveDate)> = sqlx::query_as(
        "SELECT id, kind, customer_id, customer, invoice_date FROM invoices
         WHERE journal_entry_id = $1",
    )
    .bind(entry_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, kind, customer_id, copy, invoice_date)) = doc else {
        return Ok(None);
    };
    let copy = copy.unwrap_or(Value::Null);
    let region = sale_region(conn, pack, customer_id, &copy, invoice_date).await?;

    let rows = get_lines(conn, LineTable::Invoice, id).await?;
    // A foreign invoice: the grids in company currency, on the bases as
    // they were converted for the entry (docs/currency.md).
    let rows = match foreign_rate(conn, DocumentTable::Invoices, id).await? {
        Some(rate) => crate::tenant::invoices::repository::company_rows(&rows, &rate),
        None => rows,
    };
    let totals = document_totals(&rows);
    let facts: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT l.id, t.tax_category,
             CASE WHEN t.supply_kind IN ('triangular', 'exempt_other', 'immovable_works', 'margin')
                  THEN t.supply_kind
                  WHEN l.product_id IS NOT NULL THEN 'goods'
                  WHEN l.service_id IS NOT NULL THEN 'services'
                  ELSE t.supply_kind END
         FROM invoice_lines l JOIN taxes t ON t.id = l.tax_id
         WHERE l.invoice_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let facts: HashMap<Uuid, (String, Option<String>)> =
        facts.into_iter().map(|(id, c, s)| (id, (c, s))).collect();
    // What finalization fixed for the margin-scheme lines.
    let posted: HashMap<Uuid, MarginPosted> =
        sqlx::query_as::<_, (Uuid, BigDecimal, BigDecimal, BigDecimal)>(
            "SELECT id, margin_base, margin_vat, margin_purchase FROM invoice_lines
         WHERE invoice_id = $1 AND margin_vat IS NOT NULL",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .map(|(line, base, vat, purchase)| {
            (
                line,
                MarginPosted {
                    base,
                    vat,
                    purchase,
                },
            )
        })
        .collect();
    let lines: Vec<SaleLineFacts> = rows
        .iter()
        .map(|row| {
            let (category, supply) = facts.get(&row.id).cloned().unwrap_or_default();
            let supply = supply.as_deref().and_then(Supply::parse);
            SaleLineFacts {
                tax_id: row.tax_id,
                category,
                rate: row.vat_rate.clone(),
                supply,
                net: row.net.clone(),
                margin_cost: margin_cost(supply, row),
                margin: posted.get(&row.id).cloned(),
            }
        })
        .collect();
    let vat: Vec<(Uuid, BigDecimal)> = totals
        .breakdown
        .iter()
        .map(|v| (v.tax_id, v.vat.clone()))
        .collect();
    pack.sale_grids(kind == "credit_note", region, &lines, &vat)
        .map(Some)
        .map_err(|_| RepositoryError::VatRule(UNMAPPED_TAX))
}

/// The grids of the purchase document posted as `entry_id`, if it is one.
async fn purchase_grids(
    conn: &mut PgConnection,
    pack: &Pack,
    entry_id: Uuid,
) -> RepositoryResult<Option<Grids>> {
    let doc: Option<(Uuid, String, bool, Uuid, Option<Value>, NaiveDate)> = sqlx::query_as(
        "SELECT id, kind, reverse_charge, supplier_id, supplier, invoice_date
         FROM purchase_invoices WHERE journal_entry_id = $1",
    )
    .bind(entry_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, kind, reverse_charge, supplier_id, copy, invoice_date)) = doc else {
        return Ok(None);
    };
    // The supplier as copied onto the document when it became final;
    // copies made before the country was copied fall back on the address.
    let text = |key: &str| {
        copy.as_ref()
            .and_then(|c| c.get(key))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let vat_number = text("vat_number");
    let country = match text("country_code") {
        Some(country) => Some(country),
        None => address_country(conn, supplier_id).await?,
    };
    let party = party_country(vat_number.as_deref(), country.as_deref());
    let region = region(&pack.country, party.as_deref(), invoice_date);

    let lines = lines_on(conn, id).await?;
    let lines = match foreign_rate(conn, DocumentTable::PurchaseInvoices, id).await? {
        Some(rate) => crate::tenant::purchase_invoices::repository::company_lines(&lines, &rate),
        None => lines,
    };
    let totals = totals_of(&lines, reverse_charge);
    // The costs per account as posted (a document posted before the split
    // of the non-deductible VAT changed keeps its amounts, issue #9).
    let costs = posted_costs(conn, entry_id, kind == "credit_note", &totals.costs).await?;
    let accounts: Vec<Uuid> = lines.iter().map(|l| l.expense_account_id).collect();
    let codes: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, code FROM accounting_accounts WHERE id = ANY($1)",
    )
    .bind(&accounts)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    let taxes: HashMap<Uuid, (String, Option<String>)> =
        sqlx::query_as::<_, (Uuid, String, Option<String>)>(
            "SELECT id, tax_category, supply_kind FROM taxes WHERE id = ANY($1)",
        )
        .bind(lines.iter().map(|l| l.tax_id).collect::<Vec<_>>())
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .map(|(id, c, s)| (id, (c, s)))
        .collect();
    let code = |id: &Uuid| codes.get(id).cloned().unwrap_or_default();
    let facts = PurchaseFacts {
        credit_note: kind == "credit_note",
        reverse_charge,
        region,
        costs: costs
            .iter()
            .map(|(account, amount)| (code(account), amount.clone()))
            .collect(),
        lines: lines
            .iter()
            .map(|l| {
                let (category, supply) = taxes.get(&l.tax_id).cloned().unwrap_or_default();
                PurchaseLineFacts {
                    category,
                    supply: supply.as_deref().and_then(Supply::parse),
                    account_code: code(&l.expense_account_id),
                    net: l.net.clone(),
                }
            })
            .collect(),
        total_vat: totals.vat.total_vat.clone(),
        total_deductible_vat: totals.total_deductible_vat.clone(),
    };
    Ok(Some(pack.purchase_grids(&facts)))
}

/// Computes and stores the grid amounts of a posted sales or purchase
/// entry, on its contact line (the receivable or payable line), replacing
/// any it had, and marks the entry as done (`accounting_entry_vat_done`),
/// also when it has no grids (e.g. outside the scope of VAT). Bank and
/// miscellaneous entries get none. Nothing happens when the company's
/// country has no pack.
pub async fn record_entry_grids(conn: &mut PgConnection, entry_id: Uuid) -> RepositoryResult<()> {
    let entry_date: NaiveDate =
        sqlx::query_scalar("SELECT entry_date FROM accounting_entries WHERE id = $1")
            .bind(entry_id)
            .fetch_one(&mut *conn)
            .await?;
    // An entry dated before the first grids gets none, as without a pack.
    let Some(pack) = crate::countries::pack_for(conn)
        .await?
        .vat_return(entry_date)
    else {
        return Ok(());
    };
    let grids = match sale_grids(conn, pack, entry_id).await? {
        Some(grids) => grids,
        None => match purchase_grids(conn, pack, entry_id).await? {
            Some(grids) => grids,
            None => {
                match crate::tenant::vat_return::imports::entry_grids(conn, pack, entry_id).await? {
                    Some(grids) => grids,
                    None => return Ok(()),
                }
            }
        },
    };
    let line: Option<Uuid> = sqlx::query_scalar(
        // The contact line; a customs declaration with deferred VAT has
        // none: its first line.
        "SELECT id FROM accounting_entry_lines WHERE entry_id = $1
         ORDER BY customer_id IS NULL, line_no LIMIT 1",
    )
    .bind(entry_id)
    .fetch_optional(&mut *conn)
    .await?;
    // Grids stored before (by an earlier version of the rules); the
    // trigger only lets them go while recomputing (see `regrade`).
    sqlx::query(
        "DELETE FROM accounting_line_vat_grids
         WHERE line_id IN (SELECT id FROM accounting_entry_lines WHERE entry_id = $1)",
    )
    .bind(entry_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO accounting_entry_vat_done (entry_id) VALUES ($1)
         ON CONFLICT (entry_id) DO UPDATE SET done_at = now()",
    )
    .bind(entry_id)
    .execute(&mut *conn)
    .await?;
    let Some(line) = line else {
        return Ok(());
    };
    let (codes, amounts): (Vec<String>, Vec<BigDecimal>) = grids
        .into_iter()
        .filter(|(_, amount)| !bigdecimal::Zero::is_zero(amount))
        .map(|(code, amount)| (code, amount.with_scale(2)))
        .unzip();
    sqlx::query(
        "INSERT INTO accounting_line_vat_grids (line_id, grid, amount)
         SELECT $1, grid, amount FROM UNNEST($2::TEXT[], $3::NUMERIC[]) AS t(grid, amount)",
    )
    .bind(line)
    .bind(&codes)
    .bind(&amounts)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The posted sales and purchase entries whose grids have not been
/// computed (with the current rules); within the period when one is given.
pub const ENTRIES_WITHOUT_GRIDS: &str = "SELECT e.id FROM accounting_entries e
     WHERE e.status = 'posted'
       AND (EXISTS (SELECT 1 FROM invoices i WHERE i.journal_entry_id = e.id)
         OR EXISTS (SELECT 1 FROM purchase_invoices p WHERE p.journal_entry_id = e.id)
         OR EXISTS (SELECT 1 FROM import_declarations d WHERE d.journal_entry_id = e.id))
       AND NOT EXISTS (SELECT 1 FROM accounting_entry_vat_done d WHERE d.entry_id = e.id)
       AND e.entry_date BETWEEN coalesce($1, '-infinity'::date) AND coalesce($2, 'infinity'::date)";

/// Recomputes the grids of one posted entry inside a savepoint of the
/// caller's transaction. A document the pack cannot map (or one in a closed
/// period) is logged, rolled back and left without grids: Ok(false).
pub async fn regrade(conn: &mut PgConnection, entry_id: Uuid) -> RepositoryResult<bool> {
    let mut savepoint = sqlx::Connection::begin(&mut *conn).await?;
    sqlx::query("SELECT set_config('obvia.vat_grids_recompute', 'on', true)")
        .execute(&mut *savepoint)
        .await?;
    match record_entry_grids(&mut savepoint, entry_id).await {
        Ok(()) => {
            savepoint.commit().await?;
            Ok(true)
        }
        Err(e) if e.is_period_locked() || matches!(e, RepositoryError::VatRule(_)) => {
            tracing::warn!("VAT grids of entry {entry_id} not computed: {e}");
            savepoint.rollback().await?;
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

/// Recomputes the grids of the entries of the period not yet done; returns
/// how many are still without grids.
pub async fn regrade_period(
    conn: &mut PgConnection,
    start: NaiveDate,
    end: NaiveDate,
) -> RepositoryResult<u64> {
    if !has_vat_return(conn).await? {
        return Ok(0);
    }
    let entries: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "{ENTRIES_WITHOUT_GRIDS} ORDER BY e.entry_date, e.id"
    )))
    .bind(Some(start))
    .bind(Some(end))
    .fetch_all(&mut *conn)
    .await?;
    let mut left = 0;
    for entry in entries {
        if !regrade(conn, entry).await? {
            left += 1;
        }
    }
    Ok(left)
}

/// Computes the grids of the sales and purchase entries not yet done: those
/// posted before the VAT return existed and those stored under earlier
/// rules (the review migration cleared the marks of the open periods).
/// Runs at every start; entries already done are skipped, so it is cheap
/// once done. Entries in closed periods keep their frozen grids.
///
/// With more than one server process starting at once, one does it
/// (backlog 20): the others skip it while its job lock is held.
pub async fn backfill(pool: &PgPool) -> RepositoryResult<u64> {
    let Some(lock) = crate::common::job_lock::JobLock::try_acquire(pool, BACKFILL_JOB).await?
    else {
        return Ok(0);
    };
    let done = backfill_locked(pool).await;
    lock.release().await;
    done
}

/// The job lock of the backfill (`common::job_lock`).
pub const BACKFILL_JOB: &str = "vat_grid_backfill";

async fn backfill_locked(pool: &PgPool) -> RepositoryResult<u64> {
    let mut conn = pool.acquire().await?;
    // Whether the company has grids at all; each entry uses its own date.
    if !has_vat_return(&mut conn).await? {
        return Ok(0);
    }
    let entries: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "{ENTRIES_WITHOUT_GRIDS}
           AND e.entry_date > coalesce((SELECT vat_locked_until FROM invoicing_settings
                                        ORDER BY id LIMIT 1), '-infinity'::date)
         ORDER BY e.entry_date, e.id"
    )))
    .bind(None::<NaiveDate>)
    .bind(None::<NaiveDate>)
    .fetch_all(&mut *conn)
    .await?;
    drop(conn);
    let mut done = 0;
    for entry in entries {
        let mut tx = pool.begin().await?;
        if regrade(&mut tx, entry).await? {
            done += 1;
        }
        tx.commit().await?;
    }
    Ok(done)
}
