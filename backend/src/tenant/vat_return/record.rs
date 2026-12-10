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

use crate::common::error::{RepositoryError, RepositoryResult};
use crate::tenant::purchase_invoices::repository::{lines_on, totals_of};
use crate::tenant::sales::model::document_totals;
use crate::tenant::sales::repository::{LineTable, get_lines};
use crate::tenant::vat_return::pack::{
    BE_PACK, Grids, Pack, PurchaseFacts, PurchaseLineFacts, SaleLineFacts, Supply, party_country,
    region,
};
use bigdecimal::BigDecimal;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use std::collections::HashMap;
use uuid::Uuid;

/// A line uses a tax rate the VAT return has no grid for.
pub const UNMAPPED_TAX: &str =
    "A tétel adókulcsa nem szerepel az áfabevallásban; válasszon másik adókulcsot";

/// The country of the company: of its VAT number, else of its address.
pub async fn home_country(conn: &mut PgConnection) -> RepositoryResult<Option<String>> {
    let row: Option<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT o.vat_number, a.country_code FROM owner_profile o
         LEFT JOIN address a ON a.id = o.billing_address
         ORDER BY o.id LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.and_then(|(vat, country)| party_country(vat.as_deref(), country.as_deref())))
}

/// The country pack of the company, if there is one for its country.
pub async fn pack_on(conn: &mut PgConnection) -> RepositoryResult<Option<&'static Pack>> {
    Ok(match home_country(conn).await?.as_deref() {
        Some(country) if country == BE_PACK.country => Some(&*BE_PACK),
        _ => None,
    })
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

/// The grids of the sales document posted as `entry_id`, if it is one.
async fn sale_grids(
    conn: &mut PgConnection,
    pack: &Pack,
    entry_id: Uuid,
) -> RepositoryResult<Option<Grids>> {
    let doc: Option<(Uuid, String, Uuid, Option<Value>)> = sqlx::query_as(
        "SELECT id, kind, customer_id, customer FROM invoices WHERE journal_entry_id = $1",
    )
    .bind(entry_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, kind, customer_id, copy)) = doc else {
        return Ok(None);
    };
    let copy = copy.unwrap_or(Value::Null);
    let vat_number = copy.get("vat_number").and_then(Value::as_str);
    let mut country = copy
        .pointer("/address_parts/country_code")
        .and_then(Value::as_str)
        .map(str::to_string);
    if country.is_none() {
        country = address_country(conn, customer_id).await?;
    }
    let party = party_country(vat_number, country.as_deref());
    let region = region(&pack.country, party.as_deref());

    let rows = get_lines(conn, LineTable::Invoice, id).await?;
    let totals = document_totals(&rows);
    let facts: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT l.id, t.tax_category,
             CASE WHEN t.supply_kind = 'triangular' THEN 'triangular'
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
    let lines: Vec<SaleLineFacts> = rows
        .iter()
        .map(|row| {
            let (category, supply) = facts.get(&row.id).cloned().unwrap_or_default();
            SaleLineFacts {
                tax_id: row.tax_id,
                category,
                rate: row.vat_rate.clone(),
                supply: supply.as_deref().and_then(Supply::parse),
                net: row.net.clone(),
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
    let doc: Option<(Uuid, String, bool, Uuid, Option<Value>)> = sqlx::query_as(
        "SELECT id, kind, reverse_charge, supplier_id, supplier FROM purchase_invoices
         WHERE journal_entry_id = $1",
    )
    .bind(entry_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, kind, reverse_charge, supplier_id, copy)) = doc else {
        return Ok(None);
    };
    let vat_number = copy
        .as_ref()
        .and_then(|c| c.get("vat_number"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let country = address_country(conn, supplier_id).await?;
    let party = party_country(vat_number.as_deref(), country.as_deref());
    let region = region(&pack.country, party.as_deref());

    let lines = lines_on(conn, id).await?;
    let totals = totals_of(&lines, reverse_charge);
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
        costs: totals
            .costs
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
/// entry, on its contact line (the receivable or payable line). Bank and
/// miscellaneous entries get none. Nothing happens when the company's
/// country has no pack.
pub async fn record_entry_grids(conn: &mut PgConnection, entry_id: Uuid) -> RepositoryResult<()> {
    let Some(pack) = pack_on(conn).await? else {
        return Ok(());
    };
    let grids = match sale_grids(conn, pack, entry_id).await? {
        Some(grids) => grids,
        None => match purchase_grids(conn, pack, entry_id).await? {
            Some(grids) => grids,
            None => return Ok(()),
        },
    };
    let line: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM accounting_entry_lines WHERE entry_id = $1 AND customer_id IS NOT NULL
         ORDER BY line_no LIMIT 1",
    )
    .bind(entry_id)
    .fetch_optional(&mut *conn)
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

/// Fills in the grids of the sales and purchase entries posted before the
/// VAT return existed (or whose grids are missing), in open VAT periods.
/// Safe to run at every start: entries that have grids are skipped. A
/// document the pack cannot map is logged and left without grids.
pub async fn backfill(pool: &PgPool) -> RepositoryResult<u64> {
    let mut conn = pool.acquire().await?;
    if pack_on(&mut conn).await?.is_none() {
        return Ok(0);
    }
    let entries: Vec<Uuid> = sqlx::query_scalar(
        "SELECT e.id FROM accounting_entries e
         WHERE e.status = 'posted'
           AND (EXISTS (SELECT 1 FROM invoices i WHERE i.journal_entry_id = e.id)
             OR EXISTS (SELECT 1 FROM purchase_invoices p WHERE p.journal_entry_id = e.id))
           AND NOT EXISTS (SELECT 1 FROM accounting_entry_lines l
                           JOIN accounting_line_vat_grids g ON g.line_id = l.id
                           WHERE l.entry_id = e.id)
           AND e.entry_date > coalesce((SELECT vat_locked_until FROM invoicing_settings
                                        ORDER BY id LIMIT 1), '-infinity'::date)
         ORDER BY e.entry_date, e.id",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut done = 0;
    for entry in entries {
        let mut tx = pool.begin().await?;
        match record_entry_grids(&mut tx, entry).await {
            Ok(()) => {
                tx.commit().await?;
                done += 1;
            }
            Err(e) => {
                tracing::warn!("VAT grids of entry {entry} not filled in: {e}");
            }
        }
    }
    Ok(done)
}
