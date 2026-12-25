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

//! External ids (Odoo: `ir.model.data`) and the lookups of related
//! records: a contact, a product or an account named in a row by its
//! external id, VAT number, reference or name.

use super::{Problem, fill};
use crate::messages::{ACCOUNT_UNKNOWN, CONTACT_NOT_FOUND, MATCHES_SEVERAL, PRODUCT_NOT_FOUND};
use crate::values::vat_key;
use sqlx::PgConnection;
use uuid::Uuid;

/// The tables an external id may point to, with the condition that the
/// record still exists (names from this list only, never from input).
fn alive(table: &str) -> Option<&'static str> {
    Some(match table {
        "customers" => {
            "SELECT EXISTS (SELECT 1 FROM customers WHERE id = $1 AND deleted_at IS NULL)"
        }
        "products" => "SELECT EXISTS (SELECT 1 FROM products WHERE id = $1 AND deleted_at IS NULL)",
        "accounting_accounts" => "SELECT EXISTS (SELECT 1 FROM accounting_accounts WHERE id = $1)",
        "opening_balances" => "SELECT EXISTS (SELECT 1 FROM opening_balances WHERE id = $1)",
        "inventory" => {
            "SELECT EXISTS (SELECT 1 FROM inventory WHERE id = $1 AND deleted_at IS NULL)"
        }
        "purchase_invoices" => "SELECT EXISTS (SELECT 1 FROM purchase_invoices WHERE id = $1)",
        _ => return None,
    })
}

/// The record an external id points to, when it still exists.
pub async fn find(
    conn: &mut PgConnection,
    system: &str,
    model: &str,
    source_id: &str,
    table: &str,
) -> sqlx::Result<Option<Uuid>> {
    let found: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT record_id, record_table FROM external_ids
         WHERE source_system = $1 AND source_model = $2 AND source_id = $3",
    )
    .bind(system)
    .bind(model)
    .bind(source_id.trim())
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, stored_table)) = found else {
        return Ok(None);
    };
    let Some(check) = alive(table).filter(|_| stored_table == table) else {
        return Ok(None);
    };
    let exists: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(check))
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
    Ok(exists.then_some(id))
}

/// Records (or moves) an external id to a record.
pub async fn remember(
    conn: &mut PgConnection,
    system: &str,
    model: &str,
    source_id: &str,
    table: &str,
    record: Uuid,
    job: Uuid,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO external_ids (source_system, source_model, source_id, record_table, record_id, job_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (source_system, source_model, source_id) DO UPDATE
             SET record_table = EXCLUDED.record_table, record_id = EXCLUDED.record_id,
                 job_id = EXCLUDED.job_id, updated_at = now()",
    )
    .bind(system)
    .bind(model)
    .bind(source_id.trim())
    .bind(table)
    .bind(record)
    .bind(job)
    .execute(&mut *conn)
    .await
    .map(|_| ())
}

fn one(ids: Vec<Uuid>, what: &str, field: &str) -> Result<Option<Uuid>, Problem> {
    match ids.len() {
        0 => Ok(None),
        1 => Ok(Some(ids[0])),
        _ => Err(Problem::error(Some(field), fill(MATCHES_SEVERAL, &[what])).with_value(what)),
    }
}

/// A contact by VAT number (spaces, dots and case ignored).
pub async fn contact_by_vat(
    conn: &mut PgConnection,
    vat: &str,
    field: &str,
) -> Result<Option<Uuid>, Problem> {
    let key = vat_key(vat);
    if key.is_empty() {
        return Ok(None);
    }
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM customers WHERE deleted_at IS NULL
           AND upper(regexp_replace(coalesce(vat_number, ''), '[^A-Za-z0-9]', '', 'g')) = $1",
    )
    .bind(&key)
    .fetch_all(&mut *conn)
    .await
    .map_err(super::db_problem)?;
    one(ids, vat, field)
}

/// A contact by its exact name (case ignored).
pub async fn contact_by_name(
    conn: &mut PgConnection,
    name: &str,
    field: &str,
) -> Result<Option<Uuid>, Problem> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM customers WHERE deleted_at IS NULL AND lower(btrim(name)) = lower(btrim($1))",
    )
    .bind(name)
    .fetch_all(&mut *conn)
    .await
    .map_err(super::db_problem)?;
    one(ids, name, field)
}

/// The contact a row names (open items, opening balance): its external id
/// of res.partner in the job's system, else its VAT number, else its name.
pub async fn contact(
    conn: &mut PgConnection,
    system: &str,
    value: &str,
    field: &str,
) -> Result<Uuid, Problem> {
    if let Some(id) = find(conn, system, "res.partner", value, "customers")
        .await
        .map_err(super::db_problem)?
    {
        return Ok(id);
    }
    if let Some(id) = contact_by_vat(conn, value, field).await? {
        return Ok(id);
    }
    if let Some(id) = contact_by_name(conn, value, field).await? {
        return Ok(id);
    }
    Err(Problem::error(Some(field), fill(CONTACT_NOT_FOUND, &[value])).with_value(value))
}

/// The key of a product's reference (Odoo `default_code`) among the
/// external ids: products have no reference column of their own.
pub const PRODUCT_CODE_MODEL: &str = "product.default_code";

/// A product by its exact name (case ignored).
pub async fn product_by_name(
    conn: &mut PgConnection,
    name: &str,
    field: &str,
) -> Result<Option<Uuid>, Problem> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM products WHERE deleted_at IS NULL AND lower(btrim(name)) = lower(btrim($1))",
    )
    .bind(name)
    .fetch_all(&mut *conn)
    .await
    .map_err(super::db_problem)?;
    one(ids, name, field)
}

/// The product a row names (stock): its external id of product.product in
/// the job's system, else its reference, else its name.
pub async fn product(
    conn: &mut PgConnection,
    system: &str,
    value: &str,
    field: &str,
) -> Result<Uuid, Problem> {
    for (sys, model) in [
        (system, "product.product"),
        (system, PRODUCT_CODE_MODEL),
        ("import", PRODUCT_CODE_MODEL),
    ] {
        if let Some(id) = find(conn, sys, model, value, "products")
            .await
            .map_err(super::db_problem)?
        {
            return Ok(id);
        }
    }
    if let Some(id) = product_by_name(conn, value, field).await? {
        return Ok(id);
    }
    Err(Problem::error(Some(field), fill(PRODUCT_NOT_FOUND, &[value])).with_value(value))
}

/// An account of the Obvia chart: the code of the old chart mapped by the
/// accounts import of the job's system, else the Obvia code itself.
/// Returns its id, its Obvia code and whether it can be booked on.
pub async fn account(
    conn: &mut PgConnection,
    system: &str,
    code: &str,
    field: &str,
) -> Result<(Uuid, String, bool), Problem> {
    let code = code.trim();
    let mapped = find(conn, system, "account.account", code, "accounting_accounts")
        .await
        .map_err(super::db_problem)?;
    let row: Option<(Uuid, String, bool)> = match mapped {
        Some(id) => sqlx::query_as(
            "SELECT id, code, allows_posting AND is_active FROM accounting_accounts WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *conn)
        .await,
        None => sqlx::query_as(
            "SELECT id, code, allows_posting AND is_active FROM accounting_accounts WHERE code = $1",
        )
        .bind(code)
        .fetch_optional(&mut *conn)
        .await,
    }
    .map_err(super::db_problem)?;
    row.ok_or_else(|| Problem::error(Some(field), fill(ACCOUNT_UNKNOWN, &[code])).with_value(code))
}
