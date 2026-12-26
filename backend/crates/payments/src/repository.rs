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

//! The database side of payments and batch payments. Every function runs
//! on a connection the caller holds (a transaction where it writes), so
//! the module needs nothing from the others but their tables.

use crate::model::{
    BatchFull, BatchView, OpenBankLine, Payable, PaymentEvent, PaymentFull, PaymentItemView,
    PaymentSettings, PaymentView, SepaFile, VendorPayment,
};
use crate::pain001::{Address, CreditTransferFile, Debtor, Transfer, build};
use crate::sepa::{
    MAX_ID, MAX_NAME, address_required, bill_communication, grouped_communication, identifier_ok,
    latin_text, remittance,
};
use bigdecimal::{BigDecimal, Zero};
use chrono::{NaiveDate, Utc};
use obvia::countries::CountryPack;
use obvia::countries::eu::iban_valid;
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia::tenant::invoicing_settings::dto::normalize_bic;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, FromRow, PgConnection};
use std::collections::BTreeMap;
use uuid::Uuid;

pub type R<T> = Result<T, E>;

pub const JOURNAL_INVALID: &str = "Válasszon aktív banki naplót IBAN-nal";
pub const NOTHING_TO_PAY: &str = "Válasszon legalább egy fizetendő dokumentumot";
pub const NOT_OPEN: &str = "Egy dokumentum már ki van fizetve vagy fizetés alatt áll";
pub const AMOUNT_INVALID: &str =
    "Az összeg legyen nagyobb nullánál és legfeljebb a fizetendő összeg";
pub const NOTHING_LEFT: &str = "A jóváírások után nem marad fizetendő összeg";
pub const CREDIT_NOTE_ALONE: &str = "Jóváírás csak a szállító számláival csoportosítva fizethető";
pub const NO_IBAN: &str = "A szállítónak nincs érvényes IBAN-ja";
pub const UNTRUSTED: &str = "A szállító bankszámlája nem megbízható; előbb jelölje megbízhatónak";
pub const BIC_INVALID: &str = "A szállító BIC-je érvénytelen";
pub const DATE_PAST: &str = "A dátum nem lehet a múltban";
pub const PAYMENT_LOCKED: &str = "Ez a fizetés már nem módosítható";
pub const BATCH_LOCKED: &str = "Ez a kötegelt fizetés ebben az állapotban nem módosítható";
pub const NOT_BATCHABLE: &str = "Csak SEPA-átutalással fizetett, fizetés alatt álló, kötegbe még nem sorolt fizetés vehető fel, a köteg naplójával";
pub const BATCH_EMPTY: &str = "A kötegelt fizetésben nincs fizetés";
pub const SAME_USER: &str = "A kötegelt fizetést egy másik felhasználónak kell jóváhagynia";
pub const NEEDS_APPROVAL: &str = "A kötegelt fizetést előbb jóvá kell hagyni";
pub const APPROVAL_OFF: &str =
    "A kötegelt fizetések jóváhagyása ki van kapcsolva; érvényesítse közvetlenül";
pub const PAYMENT_CHANGED: &str = "A fizetés időközben módosult, töltse be újra";
pub const BATCH_CHANGED: &str = "A kötegelt fizetés időközben módosult, töltse be újra";
pub const NO_FILE: &str = "A kötegelt fizetésnek még nincs SEPA-fájlja";
pub const COMPANY_NAME: &str = "Adja meg a cég nevét a cégadatoknál";
pub const LINE_MISMATCH: &str = "A banki tétel nem egyezik: kimenő tétel kell egy nem könyvelt kivonaton, még egyeztetés nélkül, a fizetések összegével";
pub const NOT_RECONCILABLE: &str =
    "Csak érvényesített kötegelt fizetés vagy fizetés alatt álló fizetés egyeztethető";
pub const OPEN_DROPPED: &str =
    "Egy dokumentum nyitott összege időközben csökkent; egyeztesse kézzel";
pub const TRUST_NO_IBAN: &str = "Nincs megbízhatónak jelölhető IBAN";
pub const METHOD_INVALID: &str = "Érvénytelen fizetési mód";
pub const IBAN_CHANGED: &str = "A szállító IBAN-ja időközben megváltozott, töltse be újra";
pub const TRUST_SAME_USER: &str =
    "Az IBAN-t egy másik felhasználónak kell megbízhatónak jelölnie, mint aki módosította";
pub const CREDITOR_NAME: &str = "A szállító neve latin betűkkel nem írható le a SEPA-fájlban";
pub const CREDITOR_ADDRESS: &str =
    "A szállító címe (település és ország) kötelező egy EGT-n kívüli SEPA-számlához";
pub const JOURNAL_MISMATCH: &str = "A banki tétel egy másik banki naplóban van, mint a fizetés";

fn rule(message: &'static str) -> E {
    E::Rule(message)
}

fn field(name: &str, message: &'static str) -> E {
    E::Fields(json!({ name: message }))
}

// ------------------------------------------------------------- events

pub async fn event(
    conn: &mut PgConnection,
    actor: Option<Uuid>,
    event: &str,
    batch: Option<Uuid>,
    payment: Option<Uuid>,
    customer: Option<Uuid>,
    detail: Value,
) -> R<()> {
    sqlx::query(
        "INSERT INTO payment_events (actor_user_id, event, batch_id, payment_id, customer_id, detail)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(actor)
    .bind(event)
    .bind(batch)
    .bind(payment)
    .bind(customer)
    .bind(detail)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

// ------------------------------------------------------------- settings

pub async fn settings(conn: &mut PgConnection) -> R<PaymentSettings> {
    Ok(
        sqlx::query_as("SELECT batch_approval FROM payment_settings WHERE id")
            .fetch_one(&mut *conn)
            .await?,
    )
}

pub async fn save_settings(conn: &mut PgConnection, batch_approval: bool, sub: Uuid) -> R<()> {
    let before = settings(conn).await?.batch_approval;
    sqlx::query("UPDATE payment_settings SET batch_approval = $1, updated_at = now() WHERE id")
        .bind(batch_approval)
        .execute(&mut *conn)
        .await?;
    if before != batch_approval {
        event(
            conn,
            Some(sub),
            "settings_changed",
            None,
            None,
            None,
            json!({ "batch_approval": batch_approval }),
        )
        .await?;
    }
    Ok(())
}

// ------------------------------------------------------------- vendors

const VENDOR_SELECT: &str = "
    SELECT c.id as customer_id, c.iban, c.bic, c.payment_method,
        (c.iban_trusted_at IS NOT NULL
         AND c.trusted_iban = upper(replace(coalesce(c.iban, ''), ' ', ''))) as iban_trusted,
        c.trusted_iban,
        CASE WHEN u.id IS NOT NULL THEN coalesce(u.last_name || ' ' || u.first_name, '') END
            as iban_trusted_by,
        c.iban_trusted_at
    FROM customers c LEFT JOIN users u ON u.id = c.iban_trusted_by_id";

pub async fn vendor(conn: &mut PgConnection, id: Uuid) -> R<VendorPayment> {
    Ok(sqlx::query_as::<_, VendorPayment>(AssertSqlSafe(format!(
        "{VENDOR_SELECT} WHERE c.id = $1 AND c.deleted_at IS NULL"
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await?)
}

/// A refusal by segregation of duties, kept in the audit log.
pub async fn audit_sod(conn: &mut PgConnection, sub: Uuid, route: &str, rule: &str) -> R<()> {
    sqlx::query(
        "INSERT INTO access_audit (actor_user_id, actor_kind, event, detail)
         VALUES ($1, 'user', 'sod_refused', $2)",
    )
    .bind(sub)
    .bind(json!({ "route": route, "method": "POST", "rule": rule }))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// What marking an IBAN trusted gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Trust {
    Done,
    /// The user changed the IBAN himself (segregation of duties).
    SameUser,
}

/// Marks the vendor's current IBAN trusted (or no longer trusted). `iban`
/// is the IBAN the user saw: it must still be the vendor's, so a change
/// in between is never trusted unseen. Who changed the IBAN last does not
/// trust it; the refusal is kept in the history and the audit log.
pub async fn trust_iban(
    conn: &mut PgConnection,
    id: Uuid,
    trusted: bool,
    iban: Option<&str>,
    sub: Uuid,
) -> R<Trust> {
    let (current, changed_by, was_trusted): (Option<String>, Option<Uuid>, bool) = sqlx::query_as(
        "SELECT iban, iban_changed_by_id, iban_trusted_at IS NOT NULL FROM customers
         WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    if trusted {
        let Some(current) = current.as_deref().filter(|i| iban_valid_spaced(i)) else {
            return Err(rule(TRUST_NO_IBAN));
        };
        let compact = compact_iban(current);
        if iban.map(compact_iban).as_deref() != Some(compact.as_str()) {
            return Err(E::Conflict(IBAN_CHANGED));
        }
        if changed_by == Some(sub) {
            event(
                conn,
                Some(sub),
                "iban_trust_refused",
                None,
                None,
                Some(id),
                json!({ "iban": compact, "reason": "changed_by_same_user" }),
            )
            .await?;
            audit_sod(
                conn,
                sub,
                "/api/payments/vendor/trust",
                "vendor IBAN trusted by another user than who changed it",
            )
            .await?;
            return Ok(Trust::SameUser);
        }
        sqlx::query(
            "UPDATE customers SET iban_trusted_at = now(), iban_trusted_by_id = $2, trusted_iban = $3
             WHERE id = $1",
        )
        .bind(id)
        .bind(sub)
        .bind(&compact)
        .execute(&mut *conn)
        .await?;
        event(
            conn,
            Some(sub),
            "iban_trusted",
            None,
            None,
            Some(id),
            json!({ "iban": compact }),
        )
        .await?;
    } else if was_trusted {
        sqlx::query(
            "UPDATE customers SET iban_trusted_at = NULL, iban_trusted_by_id = NULL, trusted_iban = NULL
             WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *conn)
        .await?;
        event(
            conn,
            Some(sub),
            "iban_untrusted",
            None,
            None,
            Some(id),
            json!({ "iban": current }),
        )
        .await?;
    }
    Ok(Trust::Done)
}

pub async fn set_vendor_method(conn: &mut PgConnection, id: Uuid, method: &str) -> R<()> {
    if !matches!(method, "manual" | "sepa_ct") {
        return Err(field("payment_method", METHOD_INVALID));
    }
    sqlx::query("UPDATE customers SET payment_method = $2 WHERE id = $1 AND deleted_at IS NULL")
        .bind(id)
        .bind(method)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

fn compact_iban(iban: &str) -> String {
    iban.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase()
}

fn iban_valid_spaced(iban: &str) -> bool {
    iban_valid(&compact_iban(iban))
}

// ------------------------------------------------------------- payables

/// Open documents with what payments in process take of them. Credit
/// notes that credit a bill are in the bill's open amount already; a
/// credit note with an open amount of its own is a refund the supplier
/// owes, deducted in a grouped payment.
const PAYABLES: &str = "
    WITH reserved AS (
        SELECT i.purchase_invoice_id, i.opening_item_id, sum(abs(i.amount)) as amount
        FROM supplier_payment_items i JOIN supplier_payments p ON p.id = i.payment_id
        WHERE p.status = 'in_process'
        GROUP BY i.purchase_invoice_id, i.opening_item_id
    )
    SELECT 'purchase_invoice' as target, d.id, d.kind,
        j.code || '/' || d.year || '/' || lpad(d.number::TEXT, greatest(5, length(d.number::TEXT)), '0')
            as display_number,
        d.supplier_number, d.supplier_id, coalesce(d.supplier ->> 'name', c.name) as supplier_name,
        d.invoice_date, d.due_date, o.open_amount, coalesce(r.amount, 0)::NUMERIC(15, 2) as in_payment,
        d.supplier_number as own_communication,
        coalesce((SELECT array_agg(n.supplier_number ORDER BY n.number) FROM purchase_invoices n
                  WHERE n.credited_invoice_id = d.id AND n.status = 'final'), '{}') as credit_notes,
        c.payment_method, c.iban,
        (c.iban_trusted_at IS NOT NULL AND c.trusted_iban = upper(replace(coalesce(c.iban, ''), ' ', '')))
            as iban_trusted,
        d.payment_reference
    FROM purchase_invoices d
    JOIN purchase_invoice_open_amounts o ON o.id = d.id
    JOIN customers c ON c.id = d.supplier_id
    JOIN accounting_entries e ON e.id = d.journal_entry_id
    JOIN accounting_journals j ON j.id = e.journal_id
    LEFT JOIN reserved r ON r.purchase_invoice_id = d.id
    WHERE d.status = 'final' AND o.open_amount > 0
      -- SEPA pays euros: documents in another currency are paid by hand.
      AND d.currency_code = company_currency_code()
    UNION ALL
    SELECT 'opening_item', o.id, 'opening_item', o.document_number, o.document_number,
        o.customer_id, c.name, o.document_date, o.due_date, v.open_amount,
        coalesce(r.amount, 0)::NUMERIC(15, 2),
        CASE WHEN o.payment_reference ~ '^[0-9]{12}$'
             THEN '+++' || substr(o.payment_reference, 1, 3) || '/' || substr(o.payment_reference, 4, 4)
                  || '/' || substr(o.payment_reference, 8, 5) || '+++'
             ELSE o.document_number END,
        '{}'::TEXT[], c.payment_method, c.iban,
        (c.iban_trusted_at IS NOT NULL AND c.trusted_iban = upper(replace(coalesce(c.iban, ''), ' ', ''))),
        NULL::varchar
    FROM opening_items o
    JOIN opening_item_open_amounts v ON v.id = o.id
    JOIN customers c ON c.id = o.customer_id
    LEFT JOIN reserved r ON r.opening_item_id = o.id
    WHERE NOT o.incoming AND v.open_amount > 0
      AND coalesce(o.currency_code, company_currency_code()) = company_currency_code()";

#[derive(FromRow)]
struct PayableRow {
    target: String,
    id: Uuid,
    kind: String,
    display_number: String,
    supplier_number: String,
    supplier_id: Uuid,
    supplier_name: String,
    invoice_date: NaiveDate,
    due_date: NaiveDate,
    open_amount: BigDecimal,
    in_payment: BigDecimal,
    own_communication: String,
    credit_notes: Vec<String>,
    payment_method: String,
    iban: Option<String>,
    iban_trusted: bool,
    payment_reference: Option<String>,
}

/// The communication of a bill: the structured communication the supplier
/// asks when the country pack knows it as a creditor reference (BBA, RF),
/// else his invoice number as free text; credit notes deducted follow.
fn bill_own_communication(pack: &dyn CountryPack, r: &PayableRow) -> String {
    match r.payment_reference.as_deref().map(str::trim) {
        Some(reference) if pack.creditor_reference(reference).is_some() => reference.to_string(),
        _ => r.own_communication.clone(),
    }
}

impl PayableRow {
    fn into_payable(self, pack: &dyn CountryPack) -> Payable {
        let r = self;
        let own = bill_own_communication(pack, &r);
        Payable {
            available: (&r.open_amount - &r.in_payment).max(BigDecimal::zero()),
            communication: bill_communication(&own, &r.credit_notes),
            target: r.target,
            id: r.id,
            kind: r.kind,
            display_number: r.display_number,
            supplier_number: r.supplier_number,
            supplier_id: r.supplier_id,
            supplier_name: r.supplier_name,
            invoice_date: r.invoice_date,
            due_date: r.due_date,
            open_amount: r.open_amount,
            in_payment: r.in_payment,
            payment_method: r.payment_method,
            iban: r.iban,
            iban_trusted: r.iban_trusted,
        }
    }
}

/// What can be paid, by due date: filter on supplier, due on or before a
/// date, and whether documents fully in payment are shown.
pub async fn payables(
    conn: &mut PgConnection,
    supplier: Option<Uuid>,
    due_until: Option<NaiveDate>,
    with_in_payment: bool,
) -> R<Vec<Payable>> {
    let rows = sqlx::query_as::<_, PayableRow>(AssertSqlSafe(format!(
        "SELECT * FROM ({PAYABLES}) d
         WHERE ($1::uuid IS NULL OR d.supplier_id = $1)
           AND ($2::date IS NULL OR d.due_date <= $2)
         ORDER BY d.due_date, d.supplier_name, d.display_number"
    )))
    .bind(supplier)
    .bind(due_until)
    .fetch_all(&mut *conn)
    .await?;
    let pack = obvia::countries::pack_for(conn).await?;
    Ok(rows
        .into_iter()
        .map(|r| r.into_payable(pack))
        .filter(|p| with_in_payment || p.available > BigDecimal::zero())
        .collect())
}

async fn payable(conn: &mut PgConnection, target: &str, id: Uuid) -> R<Option<Payable>> {
    let row = sqlx::query_as::<_, PayableRow>(AssertSqlSafe(format!(
        "SELECT * FROM ({PAYABLES}) d WHERE d.target = $1 AND d.id = $2"
    )))
    .bind(target)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let pack = obvia::countries::pack_for(conn).await?;
    Ok(row.map(|r| r.into_payable(pack)))
}

/// Locks a document and its group (a bill with the credit notes that
/// credit it), as bank matching does, so two users cannot take the same
/// open amount.
async fn lock_document(conn: &mut PgConnection, target: &str, id: Uuid) -> R<()> {
    if target == "opening_item" {
        sqlx::query("SELECT id FROM opening_items WHERE id = $1 FOR UPDATE")
            .bind(id)
            .execute(&mut *conn)
            .await?;
    } else {
        sqlx::query(
            "SELECT g.id FROM purchase_invoices d
             JOIN purchase_invoices g ON g.id = coalesce(d.credited_invoice_id, d.id)
             WHERE d.id = $1 FOR UPDATE OF g",
        )
        .bind(id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

// ------------------------------------------------------------- payments

/// A document to pay, as the client names it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DocumentRef {
    pub target: String,
    pub id: Uuid,
}

/// "Betalen": one payment per document, or one per vendor (`group`).
#[derive(Clone, Debug, PartialEq)]
pub struct RegisterInput {
    pub documents: Vec<DocumentRef>,
    pub journal_id: Uuid,
    pub payment_date: NaiveDate,
    pub group: bool,
    /// Only for one document: a partial payment.
    pub amount: Option<BigDecimal>,
    /// Only for one payment: instead of the communication of the documents.
    pub communication: Option<String>,
    /// Instead of the vendor's preferred method.
    pub payment_method: Option<String>,
}

async fn check_journal(conn: &mut PgConnection, journal_id: Uuid) -> R<String> {
    let journal: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT iban FROM accounting_journals
         WHERE id = $1 AND journal_type = 'financial' AND is_active",
    )
    .bind(journal_id)
    .fetch_optional(&mut *conn)
    .await?;
    match journal {
        Some((Some(iban),)) if iban_valid_spaced(&iban) => Ok(compact_iban(&iban)),
        _ => Err(field("journal_id", JOURNAL_INVALID)),
    }
}

/// The vendor's bank data a SEPA payment needs: a valid IBAN, trusted,
/// and a valid BIC when there is one.
fn check_bank(vendor: &VendorPayment) -> R<(String, Option<String>)> {
    let Some(iban) = vendor.iban.as_deref().filter(|i| iban_valid_spaced(i)) else {
        return Err(rule(NO_IBAN));
    };
    let compact = compact_iban(iban);
    if !vendor.iban_trusted || vendor.trusted_iban.as_deref() != Some(compact.as_str()) {
        return Err(rule(UNTRUSTED));
    }
    let bic = match vendor
        .bic
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
    {
        None => None,
        Some(bic) => Some(
            normalize_bic(bic)
                .ok()
                .flatten()
                .ok_or_else(|| rule(BIC_INVALID))?,
        ),
    };
    Ok((compact, bic))
}

async fn next_number(conn: &mut PgConnection, table: &str, year: i32) -> R<i32> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(table)
        .execute(&mut *conn)
        .await?;
    let number: i32 = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT coalesce(max(number), 0) + 1 FROM {table} WHERE year = $1"
    )))
    .bind(year)
    .fetch_one(&mut *conn)
    .await?;
    Ok(number)
}

/// Registers payments; returns their ids. Refuses the whole request when
/// one document cannot be paid.
pub async fn register(
    conn: &mut PgConnection,
    input: RegisterInput,
    today: NaiveDate,
    sub: Uuid,
) -> R<Vec<Uuid>> {
    let mut documents = input.documents.clone();
    documents.sort();
    documents.dedup();
    if documents.is_empty() {
        return Err(rule(NOTHING_TO_PAY));
    }
    if input.payment_date < today {
        return Err(field("payment_date", DATE_PAST));
    }
    check_journal(conn, input.journal_id).await?;
    if input.amount.is_some() && documents.len() > 1 {
        return Err(field("amount", AMOUNT_INVALID));
    }
    let mut payables = Vec::new();
    for d in &documents {
        lock_document(conn, &d.target, d.id).await?;
    }
    for d in &documents {
        let Some(p) = payable(conn, &d.target, d.id).await? else {
            return Err(rule(NOT_OPEN));
        };
        if p.available <= BigDecimal::zero() {
            return Err(rule(NOT_OPEN));
        }
        payables.push(p);
    }
    // One payment per document, or per vendor.
    let mut groups: BTreeMap<(Uuid, usize), Vec<Payable>> = BTreeMap::new();
    for (index, p) in payables.into_iter().enumerate() {
        let key = (p.supplier_id, if input.group { 0 } else { index });
        groups.entry(key).or_default().push(p);
    }
    if input.communication.is_some() && groups.len() > 1 {
        return Err(field("communication", AMOUNT_INVALID));
    }
    let year = input
        .payment_date
        .format("%Y")
        .to_string()
        .parse::<i32>()
        .unwrap_or(0);
    let mut created = Vec::new();
    for ((supplier_id, _), docs) in groups {
        if docs.iter().all(|d| d.kind == "credit_note") {
            return Err(rule(CREDIT_NOTE_ALONE));
        }
        let items: Vec<(Payable, BigDecimal)> = docs
            .into_iter()
            .map(|d| {
                let amount = match (&input.amount, d.kind.as_str()) {
                    (_, "credit_note") => -d.available.clone(),
                    (Some(amount), _) => amount.clone(),
                    (None, _) => d.available.clone(),
                };
                (d, amount)
            })
            .collect();
        if let Some(amount) = &input.amount {
            let available = &items[0].0.available;
            if amount <= &BigDecimal::zero() || amount > available {
                return Err(field("amount", AMOUNT_INVALID));
            }
        }
        let total: BigDecimal = items.iter().fold(BigDecimal::zero(), |sum, (_, a)| sum + a);
        if total <= BigDecimal::zero() {
            return Err(rule(NOTHING_LEFT));
        }
        let vendor = vendor(conn, supplier_id).await?;
        let method = input
            .payment_method
            .clone()
            .unwrap_or_else(|| vendor.payment_method.clone());
        if !matches!(method.as_str(), "manual" | "sepa_ct") {
            return Err(field("payment_method", METHOD_INVALID));
        }
        let (iban, bic) = if method == "sepa_ct" {
            let (iban, bic) = check_bank(&vendor)?;
            (Some(iban), bic)
        } else {
            (
                vendor.iban.as_deref().map(compact_iban),
                vendor.bic.clone().filter(|b| !b.trim().is_empty()),
            )
        };
        let communication = match &input.communication {
            Some(text) => text.trim().chars().take(140).collect(),
            None if items.len() == 1 => items[0].0.communication.clone(),
            None => grouped_communication(
                &items
                    .iter()
                    .map(|(d, _)| d.communication.clone())
                    .collect::<Vec<_>>(),
            ),
        };
        let name: String = items[0].0.supplier_name.chars().take(140).collect();
        let number = next_number(conn, "supplier_payments", year).await?;
        let reference = format!("PAY/{year}/{number:05}");
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO supplier_payments
                 (number, year, reference, supplier_id, journal_id, payment_method, payment_date,
                  amount, communication, creditor_name, creditor_iban, creditor_bic, created_by_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) RETURNING id",
        )
        .bind(number)
        .bind(year)
        .bind(&reference)
        .bind(supplier_id)
        .bind(input.journal_id)
        .bind(&method)
        .bind(input.payment_date)
        .bind(&total)
        .bind(&communication)
        .bind(&name)
        .bind(&iban)
        .bind(&bic)
        .bind(sub)
        .fetch_one(&mut *conn)
        .await?;
        for (d, amount) in &items {
            sqlx::query(
                "INSERT INTO supplier_payment_items (payment_id, purchase_invoice_id, opening_item_id, amount)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(id)
            .bind((d.target == "purchase_invoice").then_some(d.id))
            .bind((d.target == "opening_item").then_some(d.id))
            .bind(amount)
            .execute(&mut *conn)
            .await?;
        }
        event(
            conn,
            Some(sub),
            "payment_registered",
            None,
            Some(id),
            Some(supplier_id),
            json!({ "amount": total.to_string(), "method": method }),
        )
        .await?;
        created.push(id);
    }
    Ok(created)
}

const PAYMENT_SELECT: &str = "
    SELECT p.id, p.reference, p.supplier_id, p.creditor_name as supplier_name, p.journal_id,
        j.code as journal_code, p.payment_method, p.payment_date, p.amount, p.communication,
        p.creditor_name, p.creditor_iban, p.creditor_bic,
        (c.iban_trusted_at IS NOT NULL AND p.creditor_iban IS NOT NULL
         AND c.trusted_iban = p.creditor_iban
         AND upper(replace(coalesce(c.iban, ''), ' ', '')) = p.creditor_iban) as iban_trusted,
        p.status, p.batch_id, b.reference as batch_reference, b.status as batch_status,
        p.not_executed,
        coalesce(u.last_name || ' ' || u.first_name, '') as created_by,
        p.created_at, p.updated_at
    FROM supplier_payments p
    JOIN accounting_journals j ON j.id = p.journal_id
    JOIN customers c ON c.id = p.supplier_id
    LEFT JOIN batch_payments b ON b.id = p.batch_id
    LEFT JOIN users u ON u.id = p.created_by_id";

/// Payments, newest first; filter on status, batch (or without batch) and
/// payment method.
pub async fn payments(
    conn: &mut PgConnection,
    status: Option<String>,
    batch: Option<Uuid>,
    unbatched: bool,
    method: Option<String>,
) -> R<Vec<PaymentView>> {
    Ok(sqlx::query_as::<_, PaymentView>(AssertSqlSafe(format!(
        "{PAYMENT_SELECT}
         WHERE ($1::text IS NULL OR p.status = $1)
           AND ($2::uuid IS NULL OR p.batch_id = $2)
           AND (NOT $3 OR p.batch_id IS NULL)
           AND ($4::text IS NULL OR p.payment_method = $4)
         ORDER BY p.year DESC, p.number DESC
         LIMIT 1000"
    )))
    .bind(status)
    .bind(batch)
    .bind(unbatched)
    .bind(method)
    .fetch_all(&mut *conn)
    .await?)
}

async fn payment_view(conn: &mut PgConnection, id: Uuid) -> R<PaymentView> {
    Ok(
        sqlx::query_as::<_, PaymentView>(AssertSqlSafe(format!(
            "{PAYMENT_SELECT} WHERE p.id = $1"
        )))
        .bind(id)
        .fetch_one(&mut *conn)
        .await?,
    )
}

pub async fn payment(conn: &mut PgConnection, id: Uuid) -> R<PaymentFull> {
    let payment = payment_view(conn, id).await?;
    let items = sqlx::query_as::<_, PaymentItemView>(
        "SELECT i.id,
            CASE WHEN i.purchase_invoice_id IS NOT NULL THEN 'purchase_invoice' ELSE 'opening_item' END
                as target,
            coalesce(i.purchase_invoice_id, i.opening_item_id) as document_id,
            coalesce(d.kind, 'opening_item') as kind,
            coalesce(j.code || '/' || d.year || '/' || lpad(d.number::TEXT, greatest(5, length(d.number::TEXT)), '0'),
                     o.document_number) as display_number,
            coalesce(d.supplier_number, o.document_number) as supplier_number,
            coalesce(d.due_date, o.due_date) as due_date,
            i.amount
         FROM supplier_payment_items i
         LEFT JOIN purchase_invoices d ON d.id = i.purchase_invoice_id
         LEFT JOIN accounting_entries e ON e.id = d.journal_entry_id
         LEFT JOIN accounting_journals j ON j.id = e.journal_id
         LEFT JOIN opening_items o ON o.id = i.opening_item_id
         WHERE i.payment_id = $1
         ORDER BY i.amount DESC, display_number",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(PaymentFull { payment, items })
}

/// A change resets the approval of the batch a payment is in.
async fn reset_approval(conn: &mut PgConnection, batch: Uuid, sub: Uuid, why: &str) -> R<()> {
    let reset: Option<(Uuid,)> = sqlx::query_as(
        "UPDATE batch_payments SET status = 'draft', submitted_by_id = NULL, submitted_at = NULL,
             approved_by_id = NULL, approved_at = NULL
         WHERE id = $1 AND status IN ('to_approve', 'approved') RETURNING id",
    )
    .bind(batch)
    .fetch_optional(&mut *conn)
    .await?;
    if reset.is_some() {
        event(
            conn,
            Some(sub),
            "batch_approval_reset",
            Some(batch),
            None,
            None,
            json!({ "reason": why }),
        )
        .await?;
    }
    Ok(())
}

#[derive(FromRow)]
struct PaymentLock {
    status: String,
    batch_id: Option<Uuid>,
    batch_status: Option<String>,
    supplier_id: Uuid,
    payment_method: String,
    journal_id: Uuid,
    not_executed: bool,
    updated_at: chrono::DateTime<Utc>,
}

async fn lock_payment(conn: &mut PgConnection, id: Uuid) -> R<PaymentLock> {
    Ok(sqlx::query_as::<_, PaymentLock>(
        "SELECT p.status, p.batch_id, b.status as batch_status, p.supplier_id, p.payment_method,
             p.journal_id, p.not_executed, p.updated_at
         FROM supplier_payments p LEFT JOIN batch_payments b ON b.id = p.batch_id
         WHERE p.id = $1 FOR UPDATE OF p",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?)
}

fn changeable(lock: &PaymentLock) -> bool {
    lock.status == "in_process"
        && !matches!(
            lock.batch_status.as_deref(),
            Some("validated" | "reconciled")
        )
}

/// Changes the date, amount (one document only) or communication of a
/// payment in process, and takes the vendor's bank data again.
pub struct PaymentChange {
    pub id: Uuid,
    pub updated_at: chrono::DateTime<Utc>,
    pub payment_date: NaiveDate,
    pub amount: Option<BigDecimal>,
    pub communication: String,
}

pub async fn update_payment(
    conn: &mut PgConnection,
    change: PaymentChange,
    today: NaiveDate,
    sub: Uuid,
) -> R<()> {
    let lock = lock_payment(conn, change.id).await?;
    if lock.updated_at != change.updated_at {
        return Err(E::Conflict(PAYMENT_CHANGED));
    }
    if !changeable(&lock) {
        return Err(rule(PAYMENT_LOCKED));
    }
    if change.payment_date < today {
        return Err(field("payment_date", DATE_PAST));
    }
    let items: Vec<(Uuid, Option<Uuid>, Option<Uuid>, BigDecimal)> = sqlx::query_as(
        "SELECT id, purchase_invoice_id, opening_item_id, amount FROM supplier_payment_items
         WHERE payment_id = $1",
    )
    .bind(change.id)
    .fetch_all(&mut *conn)
    .await?;
    let mut amount: Option<BigDecimal> = None;
    if let Some(new) = &change.amount {
        let [(item, invoice, opening, old)] = items.as_slice() else {
            return Err(field("amount", AMOUNT_INVALID));
        };
        if new != old {
            let (target, doc) = match (invoice, opening) {
                (Some(id), _) => ("purchase_invoice", *id),
                (_, Some(id)) => ("opening_item", *id),
                _ => return Err(field("amount", AMOUNT_INVALID)),
            };
            lock_document(conn, target, doc).await?;
            let available = payable(conn, target, doc)
                .await?
                .map(|p| p.available + old)
                .unwrap_or_default();
            if new <= &BigDecimal::zero() || new > &available {
                return Err(field("amount", AMOUNT_INVALID));
            }
            sqlx::query("UPDATE supplier_payment_items SET amount = $2 WHERE id = $1")
                .bind(item)
                .bind(new)
                .execute(&mut *conn)
                .await?;
            amount = Some(new.clone());
        }
    }
    let vendor = vendor(conn, lock.supplier_id).await?;
    let (iban, bic) = if lock.payment_method == "sepa_ct" {
        let (iban, bic) = check_bank(&vendor)?;
        (Some(iban), bic)
    } else {
        (vendor.iban.as_deref().map(compact_iban), vendor.bic.clone())
    };
    sqlx::query(
        "UPDATE supplier_payments SET payment_date = $2, amount = coalesce($3, amount),
             communication = $4, creditor_iban = $5, creditor_bic = $6
         WHERE id = $1",
    )
    .bind(change.id)
    .bind(change.payment_date)
    .bind(&amount)
    .bind(
        change
            .communication
            .trim()
            .chars()
            .take(140)
            .collect::<String>(),
    )
    .bind(&iban)
    .bind(&bic)
    .execute(&mut *conn)
    .await?;
    if let Some(batch) = lock.batch_id {
        reset_approval(conn, batch, sub, "payment_changed").await?;
    }
    event(
        conn,
        Some(sub),
        "payment_changed",
        lock.batch_id,
        Some(change.id),
        Some(lock.supplier_id),
        json!({ "amount": amount.map(|a| a.to_string()) }),
    )
    .await?;
    Ok(())
}

/// Cancels a payment in process: out of its open batch; a payment the bank
/// did not execute stays in its validated batch, cancelled, so paying the
/// bill again needs a new payment (a new end-to-end identification).
pub async fn cancel_payment(conn: &mut PgConnection, id: Uuid, sub: Uuid) -> R<()> {
    let lock = lock_payment(conn, id).await?;
    let not_executed = lock.status == "in_process" && lock.not_executed;
    if !changeable(&lock) && !not_executed {
        return Err(rule(PAYMENT_LOCKED));
    }
    sqlx::query(
        "UPDATE supplier_payments SET status = 'cancelled',
             batch_id = CASE WHEN not_executed THEN batch_id END
         WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *conn)
    .await?;
    if let (Some(batch), false) = (lock.batch_id, not_executed) {
        reset_approval(conn, batch, sub, "payment_cancelled").await?;
    }
    event(
        conn,
        Some(sub),
        "payment_cancelled",
        lock.batch_id,
        Some(id),
        Some(lock.supplier_id),
        json!({}),
    )
    .await?;
    Ok(())
}

// ------------------------------------------------------------- batches

const BATCH_SELECT: &str = "
    SELECT b.id, b.reference, b.journal_id, j.code as journal_code, j.iban as journal_iban,
        b.payment_method, b.execution_date, b.status,
        count(p.id) as payment_count,
        count(p.id) FILTER (WHERE p.status = 'paid') as paid_count,
        coalesce(sum(p.amount), 0)::NUMERIC(15, 2) as total,
        b.message_id, b.created_by_id,
        coalesce(cu.last_name || ' ' || cu.first_name, '') as created_by,
        b.submitted_by_id,
        CASE WHEN su.id IS NOT NULL THEN coalesce(su.last_name || ' ' || su.first_name, '') END
            as submitted_by,
        CASE WHEN au.id IS NOT NULL THEN coalesce(au.last_name || ' ' || au.first_name, '') END
            as approved_by,
        b.approved_at,
        CASE WHEN vu.id IS NOT NULL THEN coalesce(vu.last_name || ' ' || vu.first_name, '') END
            as validated_by,
        b.validated_at, b.created_at, b.updated_at
    FROM batch_payments b
    JOIN accounting_journals j ON j.id = b.journal_id
    LEFT JOIN supplier_payments p ON p.batch_id = b.id
    LEFT JOIN users cu ON cu.id = b.created_by_id
    LEFT JOIN users su ON su.id = b.submitted_by_id
    LEFT JOIN users au ON au.id = b.approved_by_id
    LEFT JOIN users vu ON vu.id = b.validated_by_id";

const BATCH_GROUP: &str = "GROUP BY b.id, j.code, j.iban, cu.id, su.id, au.id, vu.id";

pub async fn batches(conn: &mut PgConnection, status: Option<String>) -> R<Vec<BatchView>> {
    Ok(sqlx::query_as::<_, BatchView>(AssertSqlSafe(format!(
        "{BATCH_SELECT} WHERE ($1::text IS NULL OR b.status = $1) {BATCH_GROUP}
         ORDER BY b.year DESC, b.number DESC LIMIT 1000"
    )))
    .bind(status)
    .fetch_all(&mut *conn)
    .await?)
}

async fn batch_view(conn: &mut PgConnection, id: Uuid) -> R<BatchView> {
    Ok(sqlx::query_as::<_, BatchView>(AssertSqlSafe(format!(
        "{BATCH_SELECT} WHERE b.id = $1 {BATCH_GROUP}"
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await?)
}

pub async fn batch(conn: &mut PgConnection, id: Uuid) -> R<BatchFull> {
    let batch = batch_view(conn, id).await?;
    let mut payments = payments(conn, None, Some(id), false, None).await?;
    payments.sort_by(|a, b| a.reference.cmp(&b.reference));
    let events = sqlx::query_as::<_, PaymentEvent>(
        "SELECT e.at, e.event,
            CASE WHEN u.id IS NOT NULL THEN coalesce(u.last_name || ' ' || u.first_name, '') END as actor,
            p.reference as payment_reference, e.detail
         FROM payment_events e
         LEFT JOIN users u ON u.id = e.actor_user_id
         LEFT JOIN supplier_payments p ON p.id = e.payment_id
         WHERE e.batch_id = $1 ORDER BY e.at, e.id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let approval_required = settings(conn).await?.batch_approval;
    Ok(BatchFull {
        batch,
        payments,
        events,
        approval_required,
    })
}

/// The number of batches waiting for approval (the start page).
pub async fn to_approve_count(conn: &mut PgConnection) -> R<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM batch_payments WHERE status = 'to_approve'")
            .fetch_one(&mut *conn)
            .await?,
    )
}

/// Adds payments to a batch: SEPA, in process, without batch, of the
/// batch's journal.
async fn add_payments(
    conn: &mut PgConnection,
    batch: Uuid,
    journal: Uuid,
    ids: &[Uuid],
    sub: Uuid,
) -> R<()> {
    let mut ids = ids.to_vec();
    ids.sort();
    ids.dedup();
    for id in ids {
        let ok: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE supplier_payments SET batch_id = $2
             WHERE id = $1 AND status = 'in_process' AND payment_method = 'sepa_ct'
               AND batch_id IS NULL AND journal_id = $3
             RETURNING id",
        )
        .bind(id)
        .bind(batch)
        .bind(journal)
        .fetch_optional(&mut *conn)
        .await?;
        if ok.is_none() {
            return Err(rule(NOT_BATCHABLE));
        }
        event(
            conn,
            Some(sub),
            "batch_changed",
            Some(batch),
            Some(id),
            None,
            json!({ "added": true }),
        )
        .await?;
    }
    Ok(())
}

pub struct BatchInput {
    pub journal_id: Uuid,
    pub execution_date: NaiveDate,
    pub payment_ids: Vec<Uuid>,
}

pub async fn create_batch(
    conn: &mut PgConnection,
    input: BatchInput,
    today: NaiveDate,
    sub: Uuid,
) -> R<Uuid> {
    check_journal(conn, input.journal_id).await?;
    if input.execution_date < today {
        return Err(field("execution_date", DATE_PAST));
    }
    if input.payment_ids.is_empty() {
        return Err(rule(BATCH_EMPTY));
    }
    let year = input
        .execution_date
        .format("%Y")
        .to_string()
        .parse::<i32>()
        .unwrap_or(0);
    let number = next_number(conn, "batch_payments", year).await?;
    let reference = format!("BATCH/OUT/{year}/{number:04}");
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO batch_payments (number, year, reference, journal_id, execution_date, created_by_id)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(number)
    .bind(year)
    .bind(&reference)
    .bind(input.journal_id)
    .bind(input.execution_date)
    .bind(sub)
    .fetch_one(&mut *conn)
    .await?;
    event(
        conn,
        Some(sub),
        "batch_created",
        Some(id),
        None,
        None,
        json!({}),
    )
    .await?;
    add_payments(conn, id, input.journal_id, &input.payment_ids, sub).await?;
    Ok(id)
}

#[derive(FromRow)]
struct BatchLock {
    status: String,
    journal_id: Uuid,
    execution_date: NaiveDate,
    updated_at: chrono::DateTime<Utc>,
    reference: String,
}

async fn lock_batch(conn: &mut PgConnection, id: Uuid) -> R<BatchLock> {
    Ok(sqlx::query_as::<_, BatchLock>(
        "SELECT status, journal_id, execution_date, updated_at, reference
         FROM batch_payments WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?)
}

fn open_batch(lock: &BatchLock) -> bool {
    matches!(lock.status.as_str(), "draft" | "to_approve" | "approved")
}

pub struct BatchChange {
    pub id: Uuid,
    pub updated_at: chrono::DateTime<Utc>,
    pub execution_date: NaiveDate,
    pub add: Vec<Uuid>,
    pub remove: Vec<Uuid>,
}

/// Changes the date or the payments of a batch that is not validated; a
/// change resets its approval.
pub async fn update_batch(
    conn: &mut PgConnection,
    change: BatchChange,
    today: NaiveDate,
    sub: Uuid,
) -> R<()> {
    let lock = lock_batch(conn, change.id).await?;
    if lock.updated_at != change.updated_at {
        return Err(E::Conflict(BATCH_CHANGED));
    }
    if !open_batch(&lock) {
        return Err(rule(BATCH_LOCKED));
    }
    let date_changed = change.execution_date != lock.execution_date;
    if date_changed && change.execution_date < today {
        return Err(field("execution_date", DATE_PAST));
    }
    if !date_changed && change.add.is_empty() && change.remove.is_empty() {
        return Ok(());
    }
    reset_approval(conn, change.id, sub, "batch_changed").await?;
    if date_changed {
        sqlx::query("UPDATE batch_payments SET execution_date = $2 WHERE id = $1")
            .bind(change.id)
            .bind(change.execution_date)
            .execute(&mut *conn)
            .await?;
        event(
            conn,
            Some(sub),
            "batch_changed",
            Some(change.id),
            None,
            None,
            json!({ "execution_date": change.execution_date }),
        )
        .await?;
    }
    for id in &change.remove {
        let removed: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE supplier_payments SET batch_id = NULL WHERE id = $1 AND batch_id = $2 RETURNING id",
        )
        .bind(id)
        .bind(change.id)
        .fetch_optional(&mut *conn)
        .await?;
        if removed.is_some() {
            event(
                conn,
                Some(sub),
                "batch_changed",
                Some(change.id),
                Some(*id),
                None,
                json!({ "removed": true }),
            )
            .await?;
        }
    }
    add_payments(conn, change.id, lock.journal_id, &change.add, sub).await?;
    sqlx::query("UPDATE batch_payments SET updated_at = clock_timestamp() WHERE id = $1")
        .bind(change.id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn cancel_batch(conn: &mut PgConnection, id: Uuid, sub: Uuid) -> R<()> {
    let lock = lock_batch(conn, id).await?;
    if !open_batch(&lock) {
        return Err(rule(BATCH_LOCKED));
    }
    sqlx::query("UPDATE supplier_payments SET batch_id = NULL WHERE batch_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE batch_payments SET status = 'cancelled', approved_by_id = NULL, approved_at = NULL
         WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *conn)
    .await?;
    event(
        conn,
        Some(sub),
        "batch_cancelled",
        Some(id),
        None,
        None,
        json!({}),
    )
    .await?;
    Ok(())
}

#[derive(FromRow)]
struct TransferRow {
    id: Uuid,
    reference: String,
    supplier_id: Uuid,
    status: String,
    payment_method: String,
    journal_id: Uuid,
    amount: BigDecimal,
    communication: String,
    creditor_name: String,
    creditor_iban: Option<String>,
    creditor_bic: Option<String>,
    street: Option<String>,
    building: Option<String>,
    postal_code: Option<String>,
    town: Option<String>,
    country: Option<String>,
}

const ADDRESS_COLUMNS: &str = "
    nullif(trim(concat_ws(' ', a.name_of_public_space, a.type_of_public_space)), '') as street,
    a.house_number as building, a.postal_code, a.settlement as town, a.country_code as country";

fn address(
    street: &Option<String>,
    building: &Option<String>,
    postal_code: &Option<String>,
    town: &Option<String>,
    country: &Option<String>,
) -> Option<Address> {
    match (town, country) {
        (Some(town), Some(country)) if !town.trim().is_empty() => Some(Address {
            street: street.clone(),
            building: building.clone(),
            postal_code: postal_code.clone(),
            town: town.clone(),
            country: country.clone(),
        }),
        _ => None,
    }
}

/// Every rule a batch must pass before it is submitted or validated; the
/// SEPA file it would get.
async fn check_batch(
    conn: &mut PgConnection,
    pack: &dyn CountryPack,
    id: Uuid,
    lock: &BatchLock,
    execution_date: NaiveDate,
    now: chrono::NaiveDateTime,
) -> R<(CreditTransferFile, Vec<(Uuid, Uuid)>)> {
    let debtor_iban = check_journal(conn, lock.journal_id).await?;
    let rows = sqlx::query_as::<_, TransferRow>(AssertSqlSafe(format!(
        "SELECT p.id, p.reference, p.supplier_id, p.status, p.payment_method, p.journal_id, p.amount,
             p.communication, p.creditor_name, p.creditor_iban, p.creditor_bic, {ADDRESS_COLUMNS}
         FROM supplier_payments p
         JOIN customers c ON c.id = p.supplier_id
         LEFT JOIN address a ON a.id = c.billing_address AND a.deleted_at IS NULL
         WHERE p.batch_id = $1 ORDER BY p.year, p.number FOR UPDATE OF p"
    )))
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    if rows.is_empty() {
        return Err(rule(BATCH_EMPTY));
    }
    let mut transfers = Vec::new();
    let mut vendors = Vec::new();
    for r in &rows {
        if r.status != "in_process"
            || r.payment_method != "sepa_ct"
            || r.journal_id != lock.journal_id
        {
            return Err(rule(NOT_BATCHABLE));
        }
        // The IBAN of the payment is still the vendor's, and trusted.
        let vendor = vendor(conn, r.supplier_id).await?;
        let (iban, bic) = check_bank(&vendor)?;
        if r.creditor_iban.as_deref() != Some(iban.as_str()) {
            return Err(rule(UNTRUSTED));
        }
        if r.amount <= BigDecimal::zero() {
            return Err(rule(AMOUNT_INVALID));
        }
        if !identifier_ok(&r.reference) {
            return Err(rule(NOT_BATCHABLE));
        }
        // No document is paid twice: the items fit in what is still open.
        let items: Vec<(Option<Uuid>, Option<Uuid>, BigDecimal)> = sqlx::query_as(
            "SELECT purchase_invoice_id, opening_item_id, amount FROM supplier_payment_items
             WHERE payment_id = $1",
        )
        .bind(r.id)
        .fetch_all(&mut *conn)
        .await?;
        for (invoice, opening, amount) in items {
            let (target, doc) = match (invoice, opening) {
                (Some(id), _) => ("purchase_invoice", id),
                (_, Some(id)) => ("opening_item", id),
                _ => continue,
            };
            lock_document(conn, target, doc).await?;
            let Some(p) = payable(conn, target, doc).await? else {
                return Err(rule(NOT_OPEN));
            };
            // in_payment counts this payment too.
            if p.in_payment > p.open_amount || amount.abs() > p.open_amount {
                return Err(rule(NOT_OPEN));
            }
        }
        // What the file says of the creditor must survive the Latin set.
        if latin_text(&r.creditor_name, MAX_NAME).is_empty() {
            return Err(rule(CREDITOR_NAME));
        }
        let creditor_address = address(&r.street, &r.building, &r.postal_code, &r.town, &r.country);
        let town_ok = creditor_address
            .as_ref()
            .is_some_and(|a| a.country.len() == 2 && !latin_text(&a.town, MAX_ID).is_empty());
        if (creditor_address.is_some() || address_required(&iban)) && !town_ok {
            return Err(rule(CREDITOR_ADDRESS));
        }
        transfers.push(Transfer {
            end_to_end_id: r.reference.clone(),
            amount: r.amount.clone(),
            creditor_name: r.creditor_name.clone(),
            creditor_iban: iban,
            creditor_bic: bic.or_else(|| r.creditor_bic.clone()),
            creditor_address,
            remittance: remittance(pack, &r.communication),
        });
        vendors.push((r.id, r.supplier_id));
    }
    #[derive(FromRow)]
    struct Company {
        name: String,
        bic: Option<String>,
        street: Option<String>,
        building: Option<String>,
        postal_code: Option<String>,
        town: Option<String>,
        country: Option<String>,
    }
    let company = sqlx::query_as::<_, Company>(AssertSqlSafe(format!(
        "SELECT o.name,
             (SELECT s.bic FROM invoicing_settings s
              WHERE upper(replace(coalesce(s.iban, ''), ' ', '')) = $1 LIMIT 1) as bic,
             {ADDRESS_COLUMNS}
         FROM owner_profile o LEFT JOIN address a ON a.id = o.billing_address
         ORDER BY o.id LIMIT 1"
    )))
    .bind(&debtor_iban)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(company) = company.filter(|c| !latin_text(&c.name, MAX_NAME).is_empty()) else {
        return Err(rule(COMPANY_NAME));
    };
    let bic = company
        .bic
        .as_deref()
        .and_then(|b| normalize_bic(b).ok().flatten());
    let message_id = format!("{}-{}", lock.reference, now.format("%Y%m%d%H%M%S"));
    Ok((
        CreditTransferFile {
            message_id,
            created_at: now,
            payment_information_id: lock.reference.clone(),
            execution_date,
            debtor: Debtor {
                name: company.name.clone(),
                iban: debtor_iban,
                bic,
                address: address(
                    &company.street,
                    &company.building,
                    &company.postal_code,
                    &company.town,
                    &company.country,
                ),
            },
            transfers,
        },
        vendors,
    ))
}

/// draft -> to_approve, when the company asks approval.
pub async fn submit_batch(
    conn: &mut PgConnection,
    pack: &dyn CountryPack,
    id: Uuid,
    today: NaiveDate,
    sub: Uuid,
) -> R<()> {
    let lock = lock_batch(conn, id).await?;
    if lock.status != "draft" {
        return Err(rule(BATCH_LOCKED));
    }
    if !settings(conn).await?.batch_approval {
        return Err(rule(APPROVAL_OFF));
    }
    if lock.execution_date < today {
        return Err(field("execution_date", DATE_PAST));
    }
    check_batch(
        conn,
        pack,
        id,
        &lock,
        lock.execution_date,
        Utc::now().naive_utc(),
    )
    .await?;
    sqlx::query(
        "UPDATE batch_payments SET status = 'to_approve', submitted_by_id = $2, submitted_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(sub)
    .execute(&mut *conn)
    .await?;
    event(
        conn,
        Some(sub),
        "batch_submitted",
        Some(id),
        None,
        None,
        json!({}),
    )
    .await?;
    Ok(())
}

/// What an approval attempt gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Approval {
    Approved,
    /// The approver had a part in the batch (segregation of duties): the
    /// reason of `batch_payments_conflict`.
    SameUser(String),
}

/// to_approve -> approved, by a user without a part in the batch: not who
/// made or submitted it, registered or changed one of its payments,
/// changed the batch, or trusted or changed the IBAN of one of its
/// vendors (`batch_payments_conflict`, also checked by the trigger). A
/// refusal is kept in the history and the audit log.
pub async fn approve_batch(conn: &mut PgConnection, id: Uuid, sub: Uuid) -> R<Approval> {
    let lock = lock_batch(conn, id).await?;
    if lock.status != "to_approve" {
        return Err(rule(BATCH_LOCKED));
    }
    if !settings(conn).await?.batch_approval {
        return Err(rule(APPROVAL_OFF));
    }
    let conflict: Option<String> = sqlx::query_scalar("SELECT batch_payments_conflict($1, $2)")
        .bind(id)
        .bind(sub)
        .fetch_one(&mut *conn)
        .await?;
    if let Some(reason) = conflict {
        event(
            conn,
            Some(sub),
            "batch_approval_refused",
            Some(id),
            None,
            None,
            json!({ "reason": reason }),
        )
        .await?;
        audit_sod(
            conn,
            sub,
            "/api/batch_payments/approve",
            "batch payment approved by a user without a part in it",
        )
        .await?;
        return Ok(Approval::SameUser(reason));
    }
    sqlx::query(
        "UPDATE batch_payments SET status = 'approved', approved_by_id = $2, approved_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(sub)
    .execute(&mut *conn)
    .await?;
    event(
        conn,
        Some(sub),
        "batch_approved",
        Some(id),
        None,
        None,
        json!({}),
    )
    .await?;
    Ok(Approval::Approved)
}

/// Validates the batch: no payment can be added any more and the SEPA file
/// is made. Needs approval when the company asks it. An execution date in
/// the past becomes today (as OCA does when it generates the file).
pub async fn validate_batch(
    conn: &mut PgConnection,
    pack: &dyn CountryPack,
    id: Uuid,
    today: NaiveDate,
    sub: Uuid,
) -> R<()> {
    let lock = lock_batch(conn, id).await?;
    let approval = settings(conn).await?.batch_approval;
    match (lock.status.as_str(), approval) {
        ("approved", _) | ("draft", false) => {}
        ("draft" | "to_approve", true) => return Err(rule(NEEDS_APPROVAL)),
        _ => return Err(rule(BATCH_LOCKED)),
    }
    let execution_date = lock.execution_date.max(today);
    let (file, vendors) = check_batch(
        conn,
        pack,
        id,
        &lock,
        execution_date,
        Utc::now().naive_utc(),
    )
    .await?;
    let xml = build(&file);
    sqlx::query(
        "UPDATE batch_payments SET status = 'validated', xml = $2, message_id = $3,
             execution_date = $4, validated_by_id = $5, validated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(&xml)
    .bind(&file.message_id)
    .bind(execution_date)
    .bind(sub)
    .execute(&mut *conn)
    .await?;
    event(
        conn,
        Some(sub),
        "batch_validated",
        Some(id),
        None,
        None,
        json!({ "message_id": file.message_id, "transactions": vendors.len(),
                "control_sum": file.control_sum().to_string() }),
    )
    .await?;
    Ok(())
}

/// The SEPA file of a validated batch.
pub async fn batch_file(conn: &mut PgConnection, id: Uuid, sub: Uuid) -> R<SepaFile> {
    let row: (String, Option<String>) =
        sqlx::query_as("SELECT reference, xml FROM batch_payments WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;
    let Some(xml) = row.1 else {
        return Err(rule(NO_FILE));
    };
    event(
        conn,
        Some(sub),
        "batch_downloaded",
        Some(id),
        None,
        None,
        json!({}),
    )
    .await?;
    Ok(SepaFile {
        file_name: format!("{}.xml", row.0.replace('/', "-")),
        xml,
    })
}

// ------------------------------------------------------------- matching

/// Outgoing lines of draft statements of the batch's bank journal, still
/// unmatched.
pub async fn open_bank_lines(conn: &mut PgConnection, journal: Uuid) -> R<Vec<OpenBankLine>> {
    Ok(sqlx::query_as::<_, OpenBankLine>(
        "SELECT l.id, l.statement_id, l.entry_date, l.amount, l.counterparty_name,
             l.communication, l.end_to_end_id
         FROM bank_statement_lines l JOIN bank_statements s ON s.id = l.statement_id
         WHERE s.status = 'draft' AND l.amount < 0
           AND NOT EXISTS (SELECT 1 FROM bank_allocations a WHERE a.line_id = l.id)
           AND s.journal_id = $1
         ORDER BY l.entry_date DESC, l.line_no LIMIT 200",
    )
    .bind(journal)
    .fetch_all(&mut *conn)
    .await?)
}

/// Reconciles a bank line with payments: one allocation per item, credit
/// notes first, all marked with their payment. The line must be outgoing,
/// on a draft statement, still unmatched, and carry exactly the payments'
/// total, in the payments' bank journal. Payments of a validated batch left
/// out (the bank did not execute them) stay in the batch, in process,
/// marked not executed with this line: they can be reconciled later on
/// their own or cancelled, and undoing this match brings them back.
/// Returns the statement.
pub async fn reconcile(
    conn: &mut PgConnection,
    line_id: Uuid,
    payment_ids: &[Uuid],
    batch: Option<(Uuid, Vec<Uuid>)>,
    auto: bool,
    sub: Uuid,
) -> R<Uuid> {
    let line: Option<(Uuid, Uuid, String, BigDecimal)> = sqlx::query_as(
        "SELECT s.id, s.journal_id, s.status, l.amount FROM bank_statement_lines l
         JOIN bank_statements s ON s.id = l.statement_id WHERE l.id = $1",
    )
    .bind(line_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((statement_id, journal_id, status, line_amount)) = line else {
        return Err(rule(LINE_MISMATCH));
    };
    // The order of bank matching: the VAT lock date (as every posting),
    // journal, statement, line, documents.
    obvia::tenant::vat_return::lock::locked_until(&mut *conn)
        .await
        .map_err(E::Repository)?;
    sqlx::query("SELECT id FROM accounting_journals WHERE id = $1 FOR UPDATE")
        .bind(journal_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("SELECT id FROM bank_statements WHERE id = $1 FOR UPDATE")
        .bind(statement_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("SELECT id FROM bank_statement_lines WHERE id = $1 FOR UPDATE")
        .bind(line_id)
        .execute(&mut *conn)
        .await?;
    let allocated: BigDecimal = sqlx::query_scalar(
        "SELECT coalesce(sum(amount), 0)::NUMERIC(15, 2) FROM bank_allocations WHERE line_id = $1",
    )
    .bind(line_id)
    .fetch_one(&mut *conn)
    .await?;
    if status != "draft" || line_amount >= BigDecimal::zero() || !allocated.is_zero() {
        return Err(rule(LINE_MISMATCH));
    }
    let mut ids = payment_ids.to_vec();
    if let Some((batch_id, exclude)) = &batch {
        let lock = lock_batch(conn, *batch_id).await?;
        if lock.status != "validated" {
            return Err(rule(NOT_RECONCILABLE));
        }
        if lock.journal_id != journal_id {
            return Err(rule(JOURNAL_MISMATCH));
        }
        let members: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM supplier_payments
             WHERE batch_id = $1 AND status = 'in_process' AND NOT not_executed
             ORDER BY id",
        )
        .bind(batch_id)
        .fetch_all(&mut *conn)
        .await?;
        ids = members
            .into_iter()
            .filter(|m| !exclude.contains(m))
            .collect();
    }
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Err(rule(LINE_MISMATCH));
    }
    let mut total = BigDecimal::zero();
    for id in &ids {
        let lock = lock_payment(conn, *id).await?;
        let reconcilable = lock.status == "in_process"
            && (lock.payment_method == "manual"
                || matches!(
                    lock.batch_status.as_deref(),
                    Some("validated" | "reconciled")
                ));
        if !reconcilable {
            return Err(rule(NOT_RECONCILABLE));
        }
        if lock.journal_id != journal_id {
            return Err(rule(JOURNAL_MISMATCH));
        }
        let amount: BigDecimal =
            sqlx::query_scalar("SELECT amount FROM supplier_payments WHERE id = $1")
                .bind(id)
                .fetch_one(&mut *conn)
                .await?;
        total += amount;
    }
    if -total != line_amount {
        return Err(rule(LINE_MISMATCH));
    }
    let items: Vec<(Uuid, Option<Uuid>, Option<Uuid>, BigDecimal)> = sqlx::query_as(
        "SELECT payment_id, purchase_invoice_id, opening_item_id, amount
         FROM supplier_payment_items WHERE payment_id = ANY($1)
         ORDER BY amount, id",
    )
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut docs: Vec<(&str, Uuid)> = items
        .iter()
        .filter_map(|(_, i, o, _)| match (i, o) {
            (Some(id), _) => Some(("purchase_invoice", *id)),
            (_, Some(id)) => Some(("opening_item", *id)),
            _ => None,
        })
        .collect();
    docs.sort();
    for (target, id) in &docs {
        lock_document(conn, target, *id).await?;
    }
    // Credit notes (negative items) first: the line never carries more
    // than its amount on the way.
    for (payment, invoice, opening, amount) in &items {
        let (target, doc) = match (invoice, opening) {
            (Some(id), _) => ("purchase_invoice", *id),
            (_, Some(id)) => ("opening_item", *id),
            _ => continue,
        };
        let open: Option<BigDecimal> = match target {
            "opening_item" => {
                sqlx::query_scalar(
                    "SELECT open_amount FROM opening_item_open_amounts WHERE id = $1",
                )
                .bind(doc)
                .fetch_optional(&mut *conn)
                .await?
            }
            _ => {
                sqlx::query_scalar(
                    "SELECT open_amount FROM purchase_invoice_open_amounts WHERE id = $1",
                )
                .bind(doc)
                .fetch_optional(&mut *conn)
                .await?
            }
        };
        if open.is_none_or(|o| o < amount.abs()) {
            return Err(rule(OPEN_DROPPED));
        }
        sqlx::query(
            "INSERT INTO bank_allocations
                 (line_id, target, purchase_invoice_id, opening_item_id, amount, auto,
                  supplier_payment_id, created_by_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(line_id)
        .bind(target)
        .bind((target == "purchase_invoice").then_some(doc))
        .bind((target == "opening_item").then_some(doc))
        .bind(-amount.clone())
        .bind(auto)
        .bind(payment)
        .bind(sub)
        .execute(&mut *conn)
        .await?;
    }
    if let Some((batch_id, exclude)) = &batch {
        for id in exclude {
            let marked: Option<(Uuid,)> = sqlx::query_as(
                "UPDATE supplier_payments SET not_executed = true, not_executed_line_id = $3
                 WHERE id = $1 AND batch_id = $2 AND status = 'in_process' AND NOT not_executed
                 RETURNING id",
            )
            .bind(id)
            .bind(batch_id)
            .bind(line_id)
            .fetch_optional(&mut *conn)
            .await?;
            if marked.is_some() {
                event(
                    conn,
                    Some(sub),
                    "payment_not_executed",
                    Some(*batch_id),
                    Some(*id),
                    None,
                    json!({ "line_id": line_id }),
                )
                .await?;
            }
        }
    }
    sqlx::query("UPDATE bank_statements SET updated_at = clock_timestamp() WHERE id = $1")
        .bind(statement_id)
        .execute(&mut *conn)
        .await?;
    sync_status(conn, Some(sub)).await?;
    Ok(statement_id)
}

/// Payment and batch status from the bank allocations: a payment is paid
/// when allocations marked with it carry its whole amount; a validated
/// batch is reconciled when all its payments are paid. Run after every
/// change of bank allocations (also when a draft statement is deleted or a
/// match undone, which puts them back).
pub async fn sync_status(conn: &mut PgConnection, actor: Option<Uuid>) -> R<()> {
    // A match undone (or its statement deleted): the payments it left out
    // are ordinary members of their batch again.
    sqlx::query(
        "UPDATE supplier_payments p SET not_executed = false, not_executed_line_id = NULL
         WHERE p.not_executed AND p.status = 'in_process'
           AND (p.not_executed_line_id IS NULL OR NOT EXISTS (
               SELECT 1 FROM bank_allocations a JOIN supplier_payments q ON q.id = a.supplier_payment_id
               WHERE a.line_id = p.not_executed_line_id AND q.batch_id = p.batch_id))",
    )
    .execute(&mut *conn)
    .await?;
    let changed: Vec<(Uuid, Option<Uuid>, String)> = sqlx::query_as(
        "WITH paid AS (
             SELECT p.id, coalesce(-sum(a.amount), 0) = p.amount as paid
             FROM supplier_payments p
             LEFT JOIN bank_allocations a ON a.supplier_payment_id = p.id
             WHERE p.status <> 'cancelled'
             GROUP BY p.id
         )
         UPDATE supplier_payments p
         SET status = CASE WHEN x.paid THEN 'paid' ELSE 'in_process' END
         FROM paid x
         WHERE x.id = p.id AND p.status <> CASE WHEN x.paid THEN 'paid' ELSE 'in_process' END
         RETURNING p.id, p.batch_id, p.status",
    )
    .fetch_all(&mut *conn)
    .await?;
    for (id, batch, status) in &changed {
        if status == "paid" {
            event(
                conn,
                actor,
                "payment_paid",
                *batch,
                Some(*id),
                None,
                json!({}),
            )
            .await?;
        }
    }
    let batches: Vec<(Uuid, String)> = sqlx::query_as(
        "UPDATE batch_payments b
         SET status = CASE WHEN b.status = 'validated' THEN 'reconciled' ELSE 'validated' END
         WHERE b.status IN ('validated', 'reconciled')
           AND (b.status = 'validated') = (
               EXISTS (SELECT 1 FROM supplier_payments p
                       WHERE p.batch_id = b.id AND p.status = 'paid')
               AND NOT EXISTS (SELECT 1 FROM supplier_payments p
                               WHERE p.batch_id = b.id AND p.status = 'in_process'
                                 AND NOT p.not_executed))
         RETURNING b.id, b.status",
    )
    .fetch_all(&mut *conn)
    .await?;
    for (id, status) in batches {
        if status == "reconciled" {
            event(
                conn,
                actor,
                "batch_reconciled",
                Some(id),
                None,
                None,
                json!({}),
            )
            .await?;
        }
    }
    Ok(())
}
