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

//! Storing the lines of quotes and invoices. The tax rate, name and legal
//! text are copied into each line when it is saved, so a later change of a
//! tax does not change a document that was already issued.

use crate::common::error::RepositoryResult;
use crate::tenant::invoicing_settings::repository::settings_on;
use crate::tenant::sales::document::{CustomerFacts, customer_copy, customer_facts, seller_copy};
use crate::tenant::sales::lines::SalesLineInput;
use crate::tenant::sales::model::SalesLineRow;
use async_trait::async_trait;
use bigdecimal::BigDecimal;
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use serde_json::Value;
use sqlx::PgPool;
use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

/// Which line table: the quote, sales order or invoice lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineTable {
    Quote,
    Order,
    Invoice,
}

impl LineTable {
    fn table(self) -> &'static str {
        match self {
            LineTable::Quote => "quote_lines",
            LineTable::Order => "sales_order_lines",
            LineTable::Invoice => "invoice_lines",
        }
    }

    fn parent(self) -> &'static str {
        match self {
            LineTable::Quote => "quote_id",
            LineTable::Order => "sales_order_id",
            LineTable::Invoice => "invoice_id",
        }
    }

    /// The order line an invoice line invoices; only invoice lines have
    /// one (an expression for the other tables).
    fn order_line(self) -> &'static str {
        match self {
            LineTable::Invoice => "sales_order_line_id",
            LineTable::Quote | LineTable::Order => "NULL::UUID",
        }
    }
}

const ROW_COLUMNS: &str = "id, line_no, product_id, service_id, description, quantity, unit_price,
    discount_type, discount_value, tax_id, net, vat_rate, tax_label, legal_text, purchase_price";

pub async fn get_lines(
    conn: &mut PgConnection,
    table: LineTable,
    parent_id: Uuid,
) -> RepositoryResult<Vec<SalesLineRow>> {
    let sql = format!(
        "SELECT {ROW_COLUMNS}, {} as sales_order_line_id FROM {} WHERE {} = $1 ORDER BY line_no",
        table.order_line(),
        table.table(),
        table.parent()
    );
    Ok(
        sqlx::query_as::<_, SalesLineRow>(AssertSqlSafe(sql)) // SECURITY: fixed names
            .bind(parent_id)
            .fetch_all(&mut *conn)
            .await?,
    )
}

/// Replaces the lines of a draft (deletes the old ones first). See
/// [`insert_lines`] for `copies_from`.
pub async fn replace_lines(
    conn: &mut PgConnection,
    table: LineTable,
    parent_id: Uuid,
    lines: &[SalesLineInput],
    copies_from: Option<Uuid>,
) -> RepositoryResult<()> {
    let delete = format!(
        "DELETE FROM {} WHERE {} = $1",
        table.table(),
        table.parent()
    );
    sqlx::query(AssertSqlSafe(delete)) // SECURITY: fixed names
        .bind(parent_id)
        .execute(&mut *conn)
        .await?;
    insert_lines(conn, table, parent_id, lines, copies_from).await
}

/// Inserts lines with a copy of their tax rate, name and legal mention:
/// from the tax itself, or, for a credit note (`copies_from` = the credited
/// invoice), from the line of that invoice with the same tax, so the credit
/// note keeps the VAT of the invoice even when the tax changed since.
pub async fn insert_lines(
    conn: &mut PgConnection,
    table: LineTable,
    parent_id: Uuid,
    lines: &[SalesLineInput],
    copies_from: Option<Uuid>,
) -> RepositoryResult<()> {
    if lines.is_empty() {
        return Ok(());
    }
    let line_nos: Vec<i32> = (1..=i32::try_from(lines.len())?).collect();
    let products: Vec<Option<Uuid>> = lines.iter().map(|l| l.product_id).collect();
    let services: Vec<Option<Uuid>> = lines.iter().map(|l| l.service_id).collect();
    let descriptions: Vec<String> = lines.iter().map(|l| l.description.clone()).collect();
    let quantities: Vec<BigDecimal> = lines.iter().map(|l| l.quantity.clone()).collect();
    let prices: Vec<BigDecimal> = lines.iter().map(|l| l.unit_price.clone()).collect();
    let discount_types: Vec<String> = lines
        .iter()
        .map(|l| l.discount.as_str().to_string())
        .collect();
    let discount_values: Vec<BigDecimal> = lines.iter().map(|l| l.discount_value.clone()).collect();
    let taxes: Vec<Uuid> = lines.iter().map(|l| l.tax_id).collect();
    let nets: Vec<BigDecimal> = lines.iter().map(|l| l.net.clone()).collect();
    let purchase_prices: Vec<Option<BigDecimal>> =
        lines.iter().map(|l| l.purchase_price.clone()).collect();
    // Only invoice lines keep the order line they invoice.
    let order_lines: Vec<Option<Uuid>> = lines
        .iter()
        .map(|l| {
            l.sales_order_line_id
                .filter(|_| table == LineTable::Invoice)
        })
        .collect();
    let (link_column, link_value) = if table == LineTable::Invoice {
        (", sales_order_line_id", ", t.sales_order_line_id")
    } else {
        ("", "")
    };
    let sql = format!(
        "INSERT INTO {} ({}, line_no, product_id, service_id, description, quantity, unit_price,
             discount_type, discount_value, tax_id, net, vat_rate, tax_label, legal_text,
             purchase_price{link_column})
         SELECT $1, t.line_no, t.product_id, t.service_id, t.description, t.quantity, t.unit_price,
             t.discount_type, t.discount_value, t.tax_id, t.net,
             tx.vat_rate, tx.tax_label, tx.legal_text, t.purchase_price{link_value}
         FROM UNNEST($2::INT[], $3::UUID[], $4::UUID[], $5::TEXT[], $6::NUMERIC[], $7::NUMERIC[],
                     $8::TEXT[], $9::NUMERIC[], $10::UUID[], $11::NUMERIC[], $13::UUID[],
                     $14::NUMERIC[])
             AS t(line_no, product_id, service_id, description, quantity, unit_price,
                  discount_type, discount_value, tax_id, net, sales_order_line_id, purchase_price)
         JOIN (
             SELECT id as tax_id, CASE WHEN is_rate_applicable THEN rate END as vat_rate,
                 description as tax_label, coalesce(legal_text, '') as legal_text
             FROM taxes WHERE $12::UUID IS NULL
             UNION ALL
             (SELECT DISTINCT ON (tax_id) tax_id, vat_rate, tax_label, legal_text
              FROM invoice_lines WHERE invoice_id = $12 ORDER BY tax_id, line_no)
         ) tx ON tx.tax_id = t.tax_id",
        table.table(),
        table.parent()
    );
    sqlx::query(AssertSqlSafe(sql)) // SECURITY: fixed names, values bound
        .bind(parent_id)
        .bind(line_nos)
        .bind(products)
        .bind(services)
        .bind(descriptions)
        .bind(quantities)
        .bind(prices)
        .bind(discount_types)
        .bind(discount_values)
        .bind(taxes)
        .bind(nets)
        .bind(copies_from)
        .bind(order_lines)
        .bind(purchase_prices)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Copies lines from one document to another (quote to invoice or order,
/// invoice to credit note), keeping their tax copies and, from invoice to
/// credit note, the order line.
pub async fn copy_lines(
    conn: &mut PgConnection,
    from: LineTable,
    from_id: Uuid,
    to: LineTable,
    to_id: Uuid,
) -> RepositoryResult<()> {
    let link = if to == LineTable::Invoice && from == LineTable::Invoice {
        ", sales_order_line_id"
    } else {
        ""
    };
    let sql = format!(
        "INSERT INTO {} ({}, line_no, product_id, service_id, description, quantity, unit_price,
             discount_type, discount_value, tax_id, net, vat_rate, tax_label, legal_text,
             purchase_price{link})
         SELECT $1, line_no, product_id, service_id, description, quantity, unit_price,
             discount_type, discount_value, tax_id, net, vat_rate, tax_label, legal_text,
             purchase_price{link}
         FROM {} WHERE {} = $2",
        to.table(),
        to.parent(),
        from.table(),
        from.parent()
    );
    sqlx::query(AssertSqlSafe(sql)) // SECURITY: fixed names
        .bind(to_id)
        .bind(from_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// The taxes among `ids` that exist, are not deleted and are active.
pub async fn usable_taxes(conn: &mut PgConnection, ids: &[Uuid]) -> RepositoryResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM taxes WHERE id = ANY($1) AND deleted_at IS NULL AND status = 'active'",
    )
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?)
}

/// A page of a document list. `select` returns the resolved columns; the
/// filter and order are applied around it, on those columns.
pub async fn paged<R, O, F>(
    pool: &sqlx::PgPool,
    select: &str,
    default_order: &str,
    query: &crate::common::query_parser::ResourceQuery<O, F>,
) -> RepositoryResult<(crate::common::dto::PaginatorMeta, Vec<R>)>
where
    R: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
    O: crate::common::value_object::ValueObjectData<DataType = String>,
    F: crate::common::value_object::ValueObjectData<DataType = String>,
{
    // Security: filter_by and order_by are value objects with a fixed set
    // of column names; the filter value and paging are bound.
    let filter = match query.filtering().filter_by() {
        Some(column) => {
            format!("WHERE ($1::TEXT IS NULL OR d.{column}::TEXT ILIKE '%' || $1 || '%')")
        }
        None => "WHERE $1::TEXT IS NULL OR TRUE".to_string(),
    };
    let order = match (query.ordering().order_by(), query.ordering().order()) {
        (Some(column), Some(order)) => format!("ORDER BY d.{column} {order}, d.created_at DESC"),
        _ => format!("ORDER BY {default_order}"),
    };
    let value = query.filtering().value_unchecked();
    let (total,): (i64,) = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM ({select}) d {filter}"
    )))
    .bind(value)
    .fetch_one(pool)
    .await?;
    let limit = i32::try_from(query.paging().limit().unwrap_or(25))?;
    let rows = sqlx::query_as::<_, R>(AssertSqlSafe(format!(
        "SELECT * FROM ({select}) d {filter} {order} LIMIT $2 OFFSET $3"
    )))
    .bind(value)
    .bind(limit)
    .bind(i32::try_from(query.paging().offset().unwrap_or(0))?)
    .fetch_all(pool)
    .await?;
    Ok((
        crate::common::dto::PaginatorMeta {
            page: query.paging().page().unwrap_or(1).try_into()?,
            limit,
            total,
        },
        rows,
    ))
}

/// The totals of a draft from its lines (VAT per tax on the sum of its
/// nets, half away from zero), as SQL for a lateral join on `{alias}.id`.
pub fn draft_totals_sql(table: LineTable, alias: &str) -> String {
    format!(
        "LEFT JOIN LATERAL (
            SELECT coalesce(sum(g.base), 0)::NUMERIC(15, 2) as total_net,
                   coalesce(sum(g.vat), 0)::NUMERIC(15, 2) as total_vat
            FROM (SELECT sum(l.net) as base, round(sum(l.net) * coalesce(l.vat_rate, 0) / 100, 2) as vat
                  FROM {} l WHERE l.{} = {alias}.id GROUP BY l.tax_id, l.vat_rate) g
        ) t ON TRUE",
        table.table(),
        table.parent()
    )
}

/// Takes the next number of a yearly series (gap-free: the counter row stays
/// locked until the transaction ends).
pub async fn next_document_number(
    conn: &mut PgConnection,
    document_type: &str,
    year: i32,
) -> RepositoryResult<i32> {
    let (number,): (i32,) = sqlx::query_as(
        "INSERT INTO document_counters (document_type, year, last_value) VALUES ($1, $2, 1)
         ON CONFLICT (document_type, year)
         DO UPDATE SET last_value = document_counters.last_value + 1
         RETURNING last_value",
    )
    .bind(document_type)
    .bind(year)
    .fetch_one(&mut *conn)
    .await?;
    Ok(number)
}

/// What quotes, orders and invoices all look up.
#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait SalesRepository: Send + Sync {
    /// The customer when it exists and is not deleted.
    async fn customer(&self, id: Uuid) -> RepositoryResult<Option<CustomerFacts>>;
    /// The taxes among `ids` that can be used on a new line.
    async fn usable_taxes(&self, ids: Vec<Uuid>) -> RepositoryResult<Vec<Uuid>>;
    /// The seller and the customer as they are now (printed on drafts and
    /// quotes; a final invoice keeps its own copies).
    async fn parties(
        &self,
        customer_id: Uuid,
        language: String,
    ) -> RepositoryResult<(Value, Value)>;
}

#[async_trait]
impl SalesRepository for PgPool {
    async fn customer(&self, id: Uuid) -> RepositoryResult<Option<CustomerFacts>> {
        let mut conn = self.acquire().await?;
        customer_facts(&mut conn, id).await
    }

    async fn usable_taxes(&self, ids: Vec<Uuid>) -> RepositoryResult<Vec<Uuid>> {
        let mut conn = self.acquire().await?;
        usable_taxes(&mut conn, &ids).await
    }

    async fn parties(
        &self,
        customer_id: Uuid,
        language: String,
    ) -> RepositoryResult<(Value, Value)> {
        let mut conn = self.acquire().await?;
        let settings = settings_on(&mut conn).await?;
        let seller = seller_copy(&mut conn, &settings).await?;
        let facts = sqlx::query_as::<_, CustomerFacts>(
            "SELECT id, name, customer_type, language, payment_days, vat_number, email, contact_name,
                 billing_address
             FROM customers WHERE id = $1",
        )
        .bind(customer_id)
        .fetch_one(&mut *conn)
        .await?;
        let customer = customer_copy(&mut conn, &facts, &language).await?;
        Ok((seller, customer))
    }
}
