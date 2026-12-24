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

//! The queries of the partner reports. Each takes a connection of the
//! company database and reads posted entries only.

use crate::common::error::RepositoryError;
use crate::tenant::accounting_error::AccountingServiceError as E;
use crate::tenant::partner_reports::aging::{self, PartnerBalance, RawItem};
use crate::tenant::partner_reports::model::*;
use bigdecimal::{BigDecimal, Zero};
use chrono::NaiveDate;
use sqlx::{AssertSqlSafe, FromRow, PgConnection};
use std::collections::BTreeMap;
use uuid::Uuid;

pub type R<T> = Result<T, E>;

pub const PERIOD_INVALID: &str = "A kezdő dátum nem lehet későbbi a záró dátumnál";
pub const UNKNOWN_PARTNER: &str = "Partner nélkül";

fn db(e: sqlx::Error) -> E {
    E::Repository(RepositoryError::from(e))
}

impl Side {
    /// +1 when a debit raises the report's amounts (receivable), -1 when a
    /// credit does (payable).
    fn sign(self) -> i32 {
        match self {
            Side::Receivable => 1,
            Side::Payable => -1,
        }
    }
}

/// The receivable (payable) accounts: those of the country pack's prefixes
/// and the account of the invoicing settings.
pub async fn accounts(conn: &mut PgConnection, side: Side) -> R<Vec<Uuid>> {
    let pack = crate::countries::pack_for(conn).await?;
    let prefixes: Vec<String> = match side {
        Side::Receivable => pack.receivable_prefixes(),
        Side::Payable => pack.payable_prefixes(),
    }
    .iter()
    .map(|p| format!("{p}%"))
    .collect();
    let setting = match side {
        Side::Receivable => "receivable_account_id",
        Side::Payable => "payable_account_id",
    };
    sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT id FROM accounting_accounts
         WHERE code LIKE ANY($1) OR id IN (SELECT {setting} FROM invoicing_settings)
         ORDER BY code"
    )))
    .bind(prefixes)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// The bank allocations effective on $1: on the date of their own entry
/// (matched after the statement was posted), else of the statement's.
const EFFECTIVE: &str = "
    eff AS (
        SELECT a.*, bl.entry_date AS line_date
        FROM bank_allocations a
        JOIN bank_statement_lines bl ON bl.id = a.line_id
        JOIN bank_statements s ON s.id = bl.statement_id
        LEFT JOIN accounting_entries ae ON ae.id = a.journal_entry_id AND ae.status = 'posted'
        LEFT JOIN accounting_entries se ON se.id = s.journal_entry_id AND se.status = 'posted'
        WHERE CASE WHEN a.journal_entry_id IS NOT NULL THEN ae.entry_date ELSE se.entry_date END <= $1
    )";

/// Sales invoices with their credit notes, less the payments (receivable).
const SALES: &str = "
    docs AS (
        SELECT coalesce(i.credited_invoice_id, i.id) AS group_id,
            CASE WHEN i.kind = 'invoice' THEN i.total ELSE -i.total END AS amount
        FROM invoices i JOIN accounting_entries e ON e.id = i.journal_entry_id
        WHERE i.status = 'final' AND e.status = 'posted' AND e.entry_date <= $1
        UNION ALL
        SELECT coalesce(i.credited_invoice_id, i.id), -a.amount
        FROM eff a JOIN invoices i ON i.id = a.invoice_id
    ),
    documents AS (
        SELECT h.customer_id, 'invoice'::TEXT AS kind, h.id,
            h.year || '/' || lpad(h.number::TEXT, greatest(5, length(h.number::TEXT)), '0') AS number,
            h.invoice_date AS date, h.due_date, sum(d.amount) AS amount
        FROM docs d JOIN invoices h ON h.id = d.group_id
        GROUP BY h.id
    )";

/// Purchase invoices with their credit notes, less the payments (payable,
/// what the company owes: the net amount with reverse charge).
const PURCHASES: &str = "
    docs AS (
        SELECT coalesce(p.credited_invoice_id, p.id) AS group_id,
            (CASE WHEN p.kind = 'invoice' THEN 1 ELSE -1 END)
                * (CASE WHEN p.reverse_charge THEN p.total_net ELSE p.total END) AS amount
        FROM purchase_invoices p JOIN accounting_entries e ON e.id = p.journal_entry_id
        WHERE p.status = 'final' AND e.status = 'posted' AND e.entry_date <= $1
        UNION ALL
        SELECT coalesce(p.credited_invoice_id, p.id), a.amount
        FROM eff a JOIN purchase_invoices p ON p.id = a.purchase_invoice_id
    ),
    documents AS (
        SELECT h.supplier_id AS customer_id, 'purchase_invoice'::TEXT AS kind, h.id,
            h.supplier_number::TEXT AS number, h.invoice_date AS date, h.due_date,
            sum(d.amount) AS amount
        FROM docs d JOIN purchase_invoices h ON h.id = d.group_id
        GROUP BY h.id
    )";

/// The opening items and the bank lines booked straight to the accounts.
const OTHERS: &str = "
    openings AS (
        SELECT o.customer_id, 'opening_item'::TEXT AS kind, o.id, o.document_number::TEXT AS number,
            o.document_date AS date, o.due_date,
            $3 * (CASE WHEN o.incoming THEN 1 ELSE -1 END)
                * (o.amount - coalesce((SELECT sum(CASE WHEN o.incoming THEN a.amount ELSE -a.amount END)
                                        FROM eff a WHERE a.opening_item_id = o.id), 0)) AS amount
        FROM opening_items o JOIN accounting_entries e ON e.id = o.entry_id
        WHERE e.status = 'posted' AND e.entry_date <= $1 AND o.account_id = ANY($2)
    ),
    payments AS (
        SELECT a.customer_id, 'payment'::TEXT AS kind, a.id, ''::TEXT AS number,
            a.line_date AS date, a.line_date AS due_date, -$3 * a.amount AS amount
        FROM eff a WHERE a.target = 'account' AND a.account_id = ANY($2)
    )";

#[derive(FromRow)]
struct ItemRow {
    customer_id: Option<Uuid>,
    name: Option<String>,
    kind: String,
    id: Uuid,
    number: String,
    date: NaiveDate,
    due_date: NaiveDate,
    amount: BigDecimal,
}

#[derive(FromRow)]
struct BalanceRow {
    customer_id: Option<Uuid>,
    name: Option<String>,
    balance: BigDecimal,
    other_date: Option<NaiveDate>,
}

/// Lines of the receivable (payable) accounts counted in balances: posted,
/// not the opening entry of a later year (it repeats the balances).
const LEDGER_FROM: &str = "
    FROM accounting_entry_lines l
    JOIN accounting_entries e ON e.id = l.entry_id
    LEFT JOIN customers c ON c.id = l.customer_id";
const LEDGER_WHERE: &str =
    "e.status = 'posted' AND e.kind IS DISTINCT FROM 'opening' AND l.account_id = ANY($2)";

/// The aged receivable (payable) on `as_of`, optionally of one partner.
pub async fn aged(
    conn: &mut PgConnection,
    side: Side,
    as_of: NaiveDate,
    partner: Option<Uuid>,
) -> R<AgedReport> {
    let accounts = accounts(conn, side).await?;
    let documents = match side {
        Side::Receivable => SALES,
        Side::Payable => PURCHASES,
    };
    let rows: Vec<ItemRow> = sqlx::query_as(AssertSqlSafe(format!(
        "WITH {EFFECTIVE}, {documents}, {OTHERS},
         everything AS (
             SELECT * FROM documents UNION ALL SELECT * FROM openings UNION ALL SELECT * FROM payments
         )
         SELECT x.customer_id, c.name, x.kind, x.id, x.number, x.date, x.due_date,
             x.amount::NUMERIC(15, 2) AS amount
         FROM everything x LEFT JOIN customers c ON c.id = x.customer_id
         WHERE x.amount <> 0 AND ($4::uuid IS NULL OR x.customer_id = $4)"
    )))
    .bind(as_of)
    .bind(&accounts)
    .bind(side.sign())
    .bind(partner)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let balances: Vec<BalanceRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT l.customer_id, c.name,
             sum($3 * (l.debit - l.credit))::NUMERIC(15, 2) AS balance,
             max(e.entry_date) FILTER (WHERE e.kind IS NULL
                 AND NOT EXISTS (SELECT 1 FROM invoices i WHERE i.journal_entry_id = e.id)
                 AND NOT EXISTS (SELECT 1 FROM purchase_invoices p WHERE p.journal_entry_id = e.id)
                 AND NOT EXISTS (SELECT 1 FROM bank_statements s WHERE s.journal_entry_id = e.id)
                 AND NOT EXISTS (SELECT 1 FROM bank_allocations a WHERE a.journal_entry_id = e.id)
             ) AS other_date
         {LEDGER_FROM} WHERE {LEDGER_WHERE} AND e.entry_date <= $1 AND ($4::uuid IS NULL OR l.customer_id = $4)
         GROUP BY l.customer_id, c.name"
    )))
    .bind(as_of)
    .bind(&accounts)
    .bind(side.sign())
    .bind(partner)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let unknown = crate::common::i18n::tr(UNKNOWN_PARTNER);
    let mut names = BTreeMap::new();
    let items = rows
        .into_iter()
        .map(|r| {
            names.insert(r.customer_id, r.name.unwrap_or_else(|| unknown.clone()));
            RawItem {
                customer_id: r.customer_id,
                kind: r.kind,
                id: Some(r.id),
                number: r.number,
                date: r.date,
                due_date: r.due_date,
                amount: r.amount,
                unexplained: false,
            }
        })
        .collect();
    let balances = balances
        .into_iter()
        .map(|b| PartnerBalance {
            customer_id: b.customer_id,
            name: b.name.unwrap_or_else(|| unknown.clone()),
            balance: b.balance,
            other_date: b.other_date,
        })
        .collect();
    Ok(aging::build(side, as_of, items, balances, &names))
}

#[derive(FromRow)]
struct LineRow {
    customer_id: Option<Uuid>,
    name: Option<String>,
    entry_id: Uuid,
    display_number: String,
    entry_date: NaiveDate,
    account_code: String,
    description: String,
    debit: BigDecimal,
    credit: BigDecimal,
}

#[derive(FromRow)]
struct OpeningRow {
    customer_id: Option<Uuid>,
    name: Option<String>,
    balance: BigDecimal,
}

/// The partner ledger of a period: per partner the balance before the
/// period, the lines with a running balance (debit minus credit) and the
/// closing balance. Partners without balance nor lines are left out.
pub async fn partner_ledger(
    conn: &mut PgConnection,
    side: Side,
    date_from: NaiveDate,
    date_to: NaiveDate,
    partner: Option<Uuid>,
) -> R<PartnerLedger> {
    if date_from > date_to {
        return Err(E::Fields(
            serde_json::json!({ "date_from": PERIOD_INVALID }),
        ));
    }
    let accounts = accounts(conn, side).await?;
    let openings: Vec<OpeningRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT l.customer_id, c.name, sum(l.debit - l.credit)::NUMERIC(15, 2) AS balance
         {LEDGER_FROM} WHERE {LEDGER_WHERE} AND e.entry_date < $1 AND ($3::uuid IS NULL OR l.customer_id = $3)
         GROUP BY l.customer_id, c.name"
    )))
    .bind(date_from)
    .bind(&accounts)
    .bind(partner)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let lines: Vec<LineRow> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT l.customer_id, c.name, e.id AS entry_id,
             j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, greatest(5, length(e.number::TEXT)), '0')
                 AS display_number,
             e.entry_date, a.code AS account_code,
             coalesce(nullif(l.description, ''), e.description, '') AS description,
             l.debit, l.credit
         {LEDGER_FROM}
         JOIN accounting_accounts a ON a.id = l.account_id
         JOIN accounting_journals j ON j.id = e.journal_id
         JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
         WHERE {LEDGER_WHERE}
             AND e.entry_date BETWEEN $1 AND $4 AND ($3::uuid IS NULL OR l.customer_id = $3)
         ORDER BY e.entry_date, j.code, e.number, l.line_no"
    )))
    .bind(date_from)
    .bind(&accounts)
    .bind(partner)
    .bind(date_to)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let unknown = crate::common::i18n::tr(UNKNOWN_PARTNER);
    let mut per: BTreeMap<Option<Uuid>, LedgerPartner> = BTreeMap::new();
    let new = |id: Option<Uuid>, name: Option<String>| LedgerPartner {
        customer_id: id,
        name: name.unwrap_or_else(|| unknown.clone()),
        opening: BigDecimal::zero(),
        debit: BigDecimal::zero(),
        credit: BigDecimal::zero(),
        closing: BigDecimal::zero(),
        lines: Vec::new(),
    };
    for o in openings {
        let p = per
            .entry(o.customer_id)
            .or_insert_with(|| new(o.customer_id, o.name));
        p.opening = o.balance.clone();
        p.closing = o.balance;
    }
    for l in lines {
        let p = per
            .entry(l.customer_id)
            .or_insert_with(|| new(l.customer_id, l.name));
        p.debit += &l.debit;
        p.credit += &l.credit;
        p.closing = &p.closing + &l.debit - &l.credit;
        p.lines.push(LedgerLine {
            entry_id: l.entry_id,
            display_number: l.display_number,
            date: l.entry_date,
            account_code: l.account_code,
            description: l.description,
            debit: l.debit,
            credit: l.credit,
            balance: p.closing.clone(),
        });
    }
    let mut partners: Vec<LedgerPartner> = per
        .into_values()
        .filter(|p| !p.lines.is_empty() || !p.opening.is_zero())
        .collect();
    partners.sort_by(|a, b| {
        (a.customer_id.is_none(), a.name.to_lowercase())
            .cmp(&(b.customer_id.is_none(), b.name.to_lowercase()))
    });
    let sum = |f: fn(&LedgerPartner) -> &BigDecimal| -> BigDecimal { partners.iter().map(f).sum() };
    Ok(PartnerLedger {
        side,
        date_from,
        date_to,
        opening: sum(|p| &p.opening),
        debit: sum(|p| &p.debit),
        credit: sum(|p| &p.credit),
        closing: sum(|p| &p.closing),
        partners,
    })
}
