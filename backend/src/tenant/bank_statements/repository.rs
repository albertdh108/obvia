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

use crate::common::dto::PaginatorMeta;
use crate::common::error::{RepositoryError, RepositoryResult};
use crate::common::query_parser::ResourceQuery;
use crate::modules::hooks;
use crate::tenant::bank_statements::coda::CodaStatement;
use crate::tenant::bank_statements::model::{
    AllocationView, BankLineFull, BankLineView, BankStatementFull, BankStatementResolved,
    ImportResult, OpenDocument, Suggestion,
};
use crate::tenant::document_currency::{self, Settlement};
use crate::tenant::invoicing_settings::dto::normalize_iban;
use crate::tenant::journal_entries::dto::user_input::{
    JournalEntryLineInput, JournalEntryUserInput, LineCurrency,
};
use crate::tenant::journal_entries::model::JournalEntry;
use crate::tenant::journal_entries::repository::{
    insert_lines as insert_entry_lines, number_and_post,
};
use crate::tenant::sales::query::{BankStatementFilterBy, BankStatementOrderBy};
use crate::tenant::sales::repository::paged;
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Signed, Zero};
use chrono::{DateTime, NaiveDate, Utc};
#[cfg(any(test, feature = "test-support"))]
use mockall::automock;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

/// Exchange differences need the gain and loss accounts of the settings.
pub const EXCHANGE_ACCOUNTS_MISSING: &str =
    "Az árfolyam-különbözet főkönyvi számlái nincsenek beállítva a pénznemek beállításainál";

/// What an allocation points to.
#[derive(Clone, Debug, PartialEq)]
pub enum AllocationTarget {
    Invoice(Uuid),
    PurchaseInvoice(Uuid),
    /// An open item of the opening balance.
    OpeningItem(Uuid),
    Account {
        account_id: Uuid,
        customer_id: Option<Uuid>,
    },
}

/// A request to match (part of) a line.
#[derive(Clone, Debug, PartialEq)]
pub struct AllocationRequest {
    pub line_id: Uuid,
    pub target: AllocationTarget,
    /// Without sign: the sign comes from the line.
    pub amount: BigDecimal,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImportOutcome {
    Imported(ImportResult),
    /// No bank journal with this IBAN (the account as in the file).
    UnknownAccount(String),
    /// The statement is in another currency than its journal.
    Currency,
    /// A foreign-currency account without the currency module or a rate.
    CurrencyRule(&'static str),
    /// This statement was imported before (its display number).
    Duplicate(String),
    /// A later statement of the journal is already posted (the display
    /// number of this one).
    OlderThanPosted(String),
    /// Every statement in the file is without movements.
    NoMovements,
}

/// The unique key (journal, year, statement number).
const SEQUENCE_KEY: &str = "bank_statements_journal_id_year_sequence_key";

#[derive(Clone, Debug, PartialEq)]
pub enum PostOutcome {
    Posted,
    NotDraft,
    Changed,
    EarlierDraft,
    JournalInactive,
    NoFiscalYear,
    ClosedFiscalYear,
    SuspenseMissing,
    UnusableAccount,
    NoLines,
    /// A refusal of the currency rules; the message says which.
    Currency(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum DeleteOutcome {
    Deleted,
    NotDraft,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AllocateOutcome {
    /// The statement the line belongs to.
    Allocated(Uuid),
    ExceedsLine,
    ExceedsOpen,
    WrongDirection,
    DocumentNotFinal,
    UnusableAccount,
    JournalInactive,
    NoFiscalYear,
    ClosedFiscalYear,
    SuspenseMissing,
    AccountNotFound,
    /// A refusal of the currency rules (module off, no rate, no exchange
    /// accounts); the message says which.
    Currency(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum UnallocateOutcome {
    /// The statement the line belongs to.
    Removed(Uuid),
    /// Made at posting: part of the posted statement.
    PartOfPosting,
    JournalInactive,
    ClosedFiscalYear,
    /// One allocation of a payment matched as a whole on a posted
    /// statement: its allocations go back together or not at all.
    PaymentAsWhole,
}

#[cfg_attr(any(test, feature = "test-support"), automock)]
#[async_trait]
pub trait BankStatementsRepository: Send + Sync {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<BankStatementFull>;
    async fn get_paged(
        &self,
        query: &ResourceQuery<BankStatementOrderBy, BankStatementFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<BankStatementResolved>)>;
    /// Stores the statements of a file with their automatic matches, all
    /// or nothing.
    async fn import(
        &self,
        file_name: String,
        statements: Vec<CodaStatement>,
        sub: Uuid,
    ) -> RepositoryResult<ImportOutcome>;
    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<DeleteOutcome>;
    /// Posts the statement in its bank journal, in one transaction.
    async fn post(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<PostOutcome>;
    async fn allocate(
        &self,
        request: AllocationRequest,
        sub: Uuid,
    ) -> RepositoryResult<AllocateOutcome>;
    async fn unallocate(&self, id: Uuid, sub: Uuid) -> RepositoryResult<UnallocateOutcome>;
    /// The statement of a line.
    async fn statement_of_line(&self, line_id: Uuid) -> RepositoryResult<Uuid>;
    /// Open documents for money in (`incoming`) or out, optionally of one
    /// contact and matching a search text.
    async fn open_documents(
        &self,
        incoming: bool,
        customer_id: Option<Uuid>,
        search: Option<String>,
    ) -> RepositoryResult<Vec<OpenDocument>>;
}

pub const STATEMENT_SELECT: &str = "
    SELECT s.id, s.journal_id, j.code as journal_code, j.name as journal_name, s.sequence, s.year,
        j.code || '/' || s.year || '/' || lpad(s.sequence::TEXT, greatest(3, length(s.sequence::TEXT)), '0') as display_number,
        s.old_balance, s.old_balance_date, s.new_balance, s.new_balance_date, s.previous_gap,
        s.status, s.journal_entry_id,
        CASE WHEN e.number IS NULL THEN NULL
             ELSE ej.code || '/' || fy.name || '/' || lpad(e.number::TEXT, greatest(5, length(e.number::TEXT)), '0') END
            as journal_entry_display_number,
        s.file_name,
        (SELECT count(*) FROM bank_statement_lines l WHERE l.statement_id = s.id) as line_count,
        (SELECT count(*) FROM bank_statement_lines l
         WHERE l.statement_id = s.id
           AND l.amount <> coalesce((SELECT sum(a.amount) FROM bank_allocations a
                                     WHERE a.line_id = l.id), 0)) as open_line_count,
        coalesce(u.last_name || ' ' || u.first_name, '') as created_by,
        s.created_at, s.updated_at, s.posted_at,
        coalesce(s.currency_code, j.currency_code, company_currency_code())::TEXT as currency_code,
        s.currency_rate
    FROM bank_statements s
    JOIN accounting_journals j ON j.id = s.journal_id
    LEFT JOIN users u ON u.id = s.created_by_id
    LEFT JOIN accounting_entries e ON e.id = s.journal_entry_id
    LEFT JOIN accounting_journals ej ON ej.id = e.journal_id
    LEFT JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id";

const LINE_SELECT: &str = "
    SELECT l.id, l.line_no, l.entry_date, l.value_date, l.amount, l.counterparty_name,
        l.counterparty_iban, l.counterparty_bic, l.communication, l.structured_reference,
        l.bank_reference, l.transaction_code, l.details, l.end_to_end_id,
        a.allocated, (l.amount - a.allocated)::NUMERIC(15, 2) as rest,
        (l.amount - a.allocated)::NUMERIC(15, 2) as open_amount,
        CASE WHEN a.allocated = l.amount THEN 'matched'
             WHEN a.allocated = 0 THEN 'open'
             ELSE 'partial' END as match_status
    FROM bank_statement_lines l
    LEFT JOIN LATERAL (
        SELECT coalesce(sum(x.amount), 0)::NUMERIC(15, 2) as allocated
        FROM bank_allocations x WHERE x.line_id = l.id
    ) a ON TRUE";

const ALLOCATION_SELECT: &str = "
    SELECT a.id, a.line_id, a.target, a.invoice_id, a.purchase_invoice_id, a.opening_item_id,
        a.account_id,
        coalesce(a.customer_id, i.customer_id, p.supplier_id, oi.customer_id) as customer_id,
        CASE WHEN i.id IS NOT NULL THEN i.year || '/' || lpad(i.number::TEXT, greatest(5, length(i.number::TEXT)), '0')
             WHEN p.id IS NOT NULL THEN pj.code || '/' || p.year || '/' || lpad(p.number::TEXT, greatest(5, length(p.number::TEXT)), '0')
             WHEN oi.id IS NOT NULL THEN oi.document_number
        END as document_display_number,
        coalesce(i.kind, p.kind, CASE WHEN oi.id IS NOT NULL THEN 'opening_item' END)
            as document_kind,
        acc.code as account_code, acc.name as account_name,
        acc.code || ' ' || acc.name as account_label,
        coalesce(i.customer ->> 'name', p.supplier ->> 'name', c.name) as customer_name,
        a.amount, a.auto, a.journal_entry_id, a.amount_currency, a.amount_company,
        a.exchange_difference
    FROM bank_allocations a
    LEFT JOIN invoices i ON i.id = a.invoice_id
    LEFT JOIN purchase_invoices p ON p.id = a.purchase_invoice_id
    LEFT JOIN accounting_entries pe ON pe.id = p.journal_entry_id
    LEFT JOIN accounting_journals pj ON pj.id = pe.journal_id
    LEFT JOIN opening_items oi ON oi.id = a.opening_item_id
    LEFT JOIN accounting_accounts acc ON acc.id = a.account_id
    LEFT JOIN customers c
        ON c.id = coalesce(a.customer_id, i.customer_id, p.supplier_id, oi.customer_id)";

/// Final documents with what is still open. Sales invoices are paid by
/// money in, sales credit notes by money out; purchases the other way.
/// Open items of the opening balance: receivables in, payables out.
const OPEN_DOCUMENTS: &str = "
    SELECT 'invoice' as target, i.id, i.kind,
        i.year || '/' || lpad(i.number::TEXT, greatest(5, length(i.number::TEXT)), '0') as display_number,
        i.customer_id, coalesce(i.customer ->> 'name', c.name) as customer_name,
        NULL::TEXT as supplier_name, i.invoice_date, i.due_date, i.total as amount, o.open_amount,
        i.structured_reference, NULL::TEXT as supplier_number,
        (i.kind = 'invoice') as incoming,
        i.currency_code::TEXT as currency_code, o.open_amount_company
    FROM invoices i
    JOIN invoice_open_amounts o ON o.id = i.id
    JOIN customers c ON c.id = i.customer_id
    UNION ALL
    SELECT 'purchase_invoice', p.id, p.kind,
        j.code || '/' || p.year || '/' || lpad(p.number::TEXT, greatest(5, length(p.number::TEXT)), '0'),
        p.supplier_id, coalesce(p.supplier ->> 'name', c.name),
        coalesce(p.supplier ->> 'name', c.name), p.invoice_date, p.due_date,
        CASE WHEN p.reverse_charge THEN p.total_net ELSE p.total END, o.open_amount,
        NULL::TEXT, p.supplier_number,
        (p.kind = 'credit_note'), p.currency_code::TEXT, o.open_amount_company
    FROM purchase_invoices p
    JOIN purchase_invoice_open_amounts o ON o.id = p.id
    JOIN customers c ON c.id = p.supplier_id
    JOIN accounting_entries e ON e.id = p.journal_entry_id
    JOIN accounting_journals j ON j.id = e.journal_id
    UNION ALL
    SELECT 'opening_item', o.id, 'opening_item', o.document_number,
        o.customer_id, c.name, CASE WHEN NOT o.incoming THEN c.name END,
        o.document_date, o.due_date, coalesce(o.amount_currency, o.amount),
        CASE WHEN o.amount_currency IS NULL THEN v.open_amount ELSE v.open_amount_currency END,
        o.payment_reference, NULL::TEXT, o.incoming, v.currency_code::TEXT, v.open_amount
    FROM opening_items o
    JOIN opening_item_open_amounts v ON v.id = o.id
    JOIN customers c ON c.id = o.customer_id";

/// Digits only, as stored on bank lines.
fn reference_digits_sql(column: &str) -> String {
    format!("regexp_replace(coalesce({column}, ''), '[^0-9]', '', 'g')")
}

async fn statement_on(
    conn: &mut PgConnection,
    id: Uuid,
) -> RepositoryResult<BankStatementResolved> {
    Ok(
        sqlx::query_as::<_, BankStatementResolved>(AssertSqlSafe(format!(
            "{STATEMENT_SELECT} WHERE s.id = $1"
        )))
        .bind(id)
        .fetch_one(&mut *conn)
        .await?,
    )
}

async fn lines_on(
    conn: &mut PgConnection,
    statement_id: Uuid,
) -> RepositoryResult<Vec<BankLineView>> {
    Ok(sqlx::query_as::<_, BankLineView>(AssertSqlSafe(format!(
        "{LINE_SELECT} WHERE l.statement_id = $1 ORDER BY l.line_no"
    )))
    .bind(statement_id)
    .fetch_all(&mut *conn)
    .await?)
}

pub async fn line_on(conn: &mut PgConnection, line_id: Uuid) -> RepositoryResult<BankLineView> {
    Ok(
        sqlx::query_as::<_, BankLineView>(AssertSqlSafe(format!("{LINE_SELECT} WHERE l.id = $1")))
            .bind(line_id)
            .fetch_one(&mut *conn)
            .await?,
    )
}

/// An open document by id.
async fn open_document(
    conn: &mut PgConnection,
    target: &str,
    id: Uuid,
) -> RepositoryResult<Option<OpenDocument>> {
    Ok(sqlx::query_as::<_, OpenDocument>(AssertSqlSafe(format!(
        "SELECT target, id, kind, display_number, customer_id, customer_name, supplier_name, invoice_date,
             due_date, amount, open_amount, structured_reference, supplier_number, currency_code,
                 open_amount_company
         FROM ({OPEN_DOCUMENTS}) d WHERE d.target = $1 AND d.id = $2"
    )))
    .bind(target)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?)
}

/// Proposals for one line with an amount still to match.
async fn suggestions_for(
    conn: &mut PgConnection,
    line: &BankLineView,
    taken: &[AllocationView],
) -> RepositoryResult<Vec<Suggestion>> {
    let mut found = Vec::new();
    if line.rest.is_zero() {
        return Ok(found);
    }
    let rest = line.rest.abs();
    let incoming = line.amount.is_positive();
    let already = |target: &str, id: Uuid| {
        taken.iter().any(|a| {
            a.target == target
                && (a.invoice_id == Some(id)
                    || a.purchase_invoice_id == Some(id)
                    || a.opening_item_id == Some(id)
                    || a.account_id == Some(id))
        })
    };
    let push = |found: &mut Vec<Suggestion>, mut suggestion: Suggestion| {
        suggestion.index = i32::try_from(found.len()).unwrap_or(i32::MAX);
        found.push(suggestion);
    };
    // Payments and batch payments of the company (docs/payments.md): an
    // outgoing line not yet matched with their reference or amount.
    if taken.is_empty()
        && let Some(payments) = crate::modules::hooks::bank_matching()
    {
        for suggestion in payments.suggestions(conn, line).await? {
            push(&mut found, suggestion);
        }
    }
    if let Some(reference) = &line.structured_reference {
        let documents = sqlx::query_as::<_, OpenDocument>(AssertSqlSafe(format!(
            "SELECT target, id, kind, display_number, customer_id, customer_name, supplier_name, invoice_date,
                 due_date, amount, open_amount, structured_reference, supplier_number, currency_code,
                 open_amount_company
             FROM ({OPEN_DOCUMENTS}) d
             WHERE d.target IN ('invoice', 'opening_item') AND d.incoming = $1
               AND d.open_amount > 0 AND {} = $2",
            reference_digits_sql("d.structured_reference")
        )))
        .bind(incoming)
        .bind(reference)
        .fetch_all(&mut *conn)
        .await?;
        for d in documents {
            if already(&d.target, d.id) {
                continue;
            }
            let reason = if d.open_amount == rest {
                "structured_reference"
            } else {
                "structured_reference_amount"
            };
            push(
                &mut found,
                Suggestion {
                    index: 0,
                    target: d.target,
                    target_id: d.id,
                    label: d.display_number,
                    customer_id: Some(d.customer_id),
                    customer_name: Some(d.customer_name),
                    amount: d.open_amount.clone().min(rest.clone()),
                    reason: reason.into(),
                    covers: Vec::new(),
                },
            );
        }
    }
    if let Some(iban) = &line.counterparty_iban {
        let documents = sqlx::query_as::<_, OpenDocument>(AssertSqlSafe(format!(
            "SELECT d.target, d.id, d.kind, d.display_number, d.customer_id, d.customer_name,
                 d.supplier_name, d.invoice_date, d.due_date, d.amount, d.open_amount,
                 d.structured_reference, d.supplier_number, d.currency_code, d.open_amount_company
             FROM ({OPEN_DOCUMENTS}) d
             JOIN customers c ON c.id = d.customer_id
             WHERE d.target = 'purchase_invoice' AND d.incoming = $1 AND d.open_amount = $2
               AND upper(replace(c.iban, ' ', '')) = $3 AND c.is_supplier
             ORDER BY d.due_date"
        )))
        .bind(incoming)
        .bind(&rest)
        .bind(iban)
        .fetch_all(&mut *conn)
        .await?;
        for d in documents {
            if already("purchase_invoice", d.id) {
                continue;
            }
            push(
                &mut found,
                Suggestion {
                    index: 0,
                    target: "purchase_invoice".into(),
                    target_id: d.id,
                    label: d.display_number,
                    customer_id: Some(d.customer_id),
                    customer_name: Some(d.customer_name),
                    amount: d.open_amount,
                    reason: "supplier_iban".into(),
                    covers: Vec::new(),
                },
            );
        }
        // A customer who pays without (or with a wrong) structured reference:
        // its open invoices with exactly this amount, as a proposal only.
        let documents = sqlx::query_as::<_, OpenDocument>(AssertSqlSafe(format!(
            "SELECT d.target, d.id, d.kind, d.display_number, d.customer_id, d.customer_name,
                 d.supplier_name, d.invoice_date, d.due_date, d.amount, d.open_amount,
                 d.structured_reference, d.supplier_number, d.currency_code, d.open_amount_company
             FROM ({OPEN_DOCUMENTS}) d
             JOIN customers c ON c.id = d.customer_id
             WHERE d.target = 'invoice' AND d.incoming = $1 AND d.open_amount = $2
               AND upper(replace(c.iban, ' ', '')) = $3 AND c.is_customer
             ORDER BY d.due_date"
        )))
        .bind(incoming)
        .bind(&rest)
        .bind(iban)
        .fetch_all(&mut *conn)
        .await?;
        for d in documents {
            if already("invoice", d.id)
                || found
                    .iter()
                    .any(|s: &Suggestion| s.target == "invoice" && s.target_id == d.id)
            {
                continue;
            }
            push(
                &mut found,
                Suggestion {
                    index: 0,
                    target: "invoice".into(),
                    target_id: d.id,
                    label: d.display_number,
                    customer_id: Some(d.customer_id),
                    customer_name: Some(d.customer_name),
                    amount: d.open_amount,
                    reason: "customer_iban".into(),
                    covers: Vec::new(),
                },
            );
        }
        // Open items of the opening balance of a contact with this IBAN and
        // exactly this amount, as a proposal only.
        let documents = sqlx::query_as::<_, OpenDocument>(AssertSqlSafe(format!(
            "SELECT d.target, d.id, d.kind, d.display_number, d.customer_id, d.customer_name,
                 d.supplier_name, d.invoice_date, d.due_date, d.amount, d.open_amount,
                 d.structured_reference, d.supplier_number, d.currency_code, d.open_amount_company
             FROM ({OPEN_DOCUMENTS}) d
             JOIN customers c ON c.id = d.customer_id
             WHERE d.target = 'opening_item' AND d.incoming = $1 AND d.open_amount = $2
               AND upper(replace(c.iban, ' ', '')) = $3
             ORDER BY d.due_date"
        )))
        .bind(incoming)
        .bind(&rest)
        .bind(iban)
        .fetch_all(&mut *conn)
        .await?;
        for d in documents {
            if already("opening_item", d.id)
                || found
                    .iter()
                    .any(|s: &Suggestion| s.target == "opening_item" && s.target_id == d.id)
            {
                continue;
            }
            push(
                &mut found,
                Suggestion {
                    index: 0,
                    target: "opening_item".into(),
                    target_id: d.id,
                    label: d.display_number,
                    customer_id: Some(d.customer_id),
                    customer_name: Some(d.customer_name),
                    amount: d.open_amount,
                    reason: "contact_iban".into(),
                    covers: Vec::new(),
                },
            );
        }
    }
    if let Some(key) = counterparty_key(line) {
        let remembered: Option<(Uuid, String, Option<Uuid>, Option<String>)> = sqlx::query_as(
            "SELECT a.id, a.code || ' ' || a.name, r.customer_id, c.name
             FROM bank_counterparty_accounts r
             JOIN accounting_accounts a ON a.id = r.account_id
             LEFT JOIN customers c ON c.id = r.customer_id
             WHERE r.counterparty_key = $1 AND a.is_active AND a.allows_posting",
        )
        .bind(&key)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some((account_id, label, customer_id, customer_name)) = remembered
            && !already("account", account_id)
        {
            push(
                &mut found,
                Suggestion {
                    index: 0,
                    target: "account".into(),
                    target_id: account_id,
                    label,
                    customer_id,
                    customer_name,
                    amount: rest,
                    reason: "counterparty_account".into(),
                    covers: Vec::new(),
                },
            );
        }
    }
    Ok(found)
}

/// The key a remembered account is stored under: the IBAN, else the name in
/// lower case.
fn counterparty_key(line: &BankLineView) -> Option<String> {
    match (&line.counterparty_iban, line.counterparty_name.trim()) {
        (Some(iban), _) => Some(iban.clone()),
        (None, "") => None,
        (None, name) => Some(name.to_lowercase().chars().take(255).collect()),
    }
}

async fn full_on(conn: &mut PgConnection, id: Uuid) -> RepositoryResult<BankStatementFull> {
    let statement = statement_on(conn, id).await?;
    let lines = lines_on(conn, id).await?;
    let allocations = sqlx::query_as::<_, AllocationView>(AssertSqlSafe(format!(
        "{ALLOCATION_SELECT}
         WHERE a.line_id IN (SELECT id FROM bank_statement_lines WHERE statement_id = $1)
         ORDER BY a.created_at, a.id"
    )))
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let mut full = Vec::with_capacity(lines.len());
    for line in lines {
        let mine: Vec<AllocationView> = allocations
            .iter()
            .filter(|a| a.line_id == line.id)
            .cloned()
            .collect();
        let suggestions = suggestions_for(conn, &line, &mine).await?;
        full.push(BankLineFull {
            line,
            allocations: mine,
            suggestions,
        });
    }
    Ok(BankStatementFull {
        statement,
        lines: full,
    })
}

/// The suspense account: the setting, else account 499.
async fn suspense_account(conn: &mut PgConnection) -> RepositoryResult<Option<Uuid>> {
    let (id,): (Option<Uuid>,) = sqlx::query_as(
        "SELECT coalesce((SELECT suspense_account_id FROM invoicing_settings LIMIT 1),
                         (SELECT id FROM accounting_accounts WHERE code = '499'))",
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(id)
}

/// The receivable or payable account and contact of the posting of a
/// final document.
async fn document_account(
    conn: &mut PgConnection,
    target: &AllocationTarget,
) -> RepositoryResult<Option<(Uuid, Option<Uuid>)>> {
    let (table, id) = match target {
        AllocationTarget::Invoice(id) => ("invoices", *id),
        AllocationTarget::PurchaseInvoice(id) => ("purchase_invoices", *id),
        AllocationTarget::OpeningItem(id) => {
            return Ok(sqlx::query_as(
                "SELECT account_id, customer_id FROM opening_items WHERE id = $1",
            )
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?);
        }
        AllocationTarget::Account {
            account_id,
            customer_id,
        } => return Ok(Some((*account_id, *customer_id))),
    };
    Ok(sqlx::query_as(AssertSqlSafe(format!(
        "SELECT l.account_id, l.customer_id
         FROM {table} d JOIN accounting_entry_lines l ON l.entry_id = d.journal_entry_id
         WHERE d.id = $1 AND l.customer_id IS NOT NULL
         ORDER BY l.line_no LIMIT 1"
    )))
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?)
}

/// Debit and credit of `amount` (positive: debit) on an account.
fn entry_line(
    account_id: Uuid,
    amount: &BigDecimal,
    customer_id: Option<Uuid>,
    description: &str,
) -> JournalEntryLineInput {
    let zero = BigDecimal::zero();
    let (debit, credit) = if amount.is_positive() {
        (amount.clone(), zero)
    } else {
        (zero, -amount.clone())
    };
    JournalEntryLineInput {
        account_id,
        description: description.chars().take(255).collect(),
        debit,
        credit,
        customer_id,
        amount_currency: None,
    }
}

fn line_description(line: &BankLineView) -> String {
    let text = match &line.structured_reference {
        Some(reference) if line.communication.is_empty() => format!(
            "+++{}/{}/{}+++",
            &reference[0..3],
            &reference[3..7],
            &reference[7..12]
        ),
        _ => line.communication.clone(),
    };
    format!("{} {}", line.counterparty_name, text)
        .trim()
        .chars()
        .take(255)
        .collect()
}

/// Checks that the accounts can be posted on (locked for share).
async fn accounts_usable(
    conn: &mut PgConnection,
    lines: &[JournalEntryLineInput],
) -> RepositoryResult<bool> {
    let mut used: Vec<Uuid> = lines.iter().map(|l| l.account_id).collect();
    used.sort();
    used.dedup();
    let usable: Vec<(bool,)> = sqlx::query_as(
        "SELECT is_active AND allows_posting FROM accounting_accounts WHERE id = ANY($1) FOR SHARE",
    )
    .bind(&used)
    .fetch_all(&mut *conn)
    .await?;
    Ok(usable.len() == used.len() && usable.iter().all(|(ok,)| *ok))
}

enum YearCheck {
    Open(Uuid),
    None,
    Closed,
}

async fn fiscal_year(conn: &mut PgConnection, date: NaiveDate) -> RepositoryResult<YearCheck> {
    let year: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT id, status = 'open' FROM accounting_fiscal_years
         WHERE $1 BETWEEN start_date AND end_date FOR SHARE",
    )
    .bind(date)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(match year {
        None => YearCheck::None,
        Some((_, false)) => YearCheck::Closed,
        Some((id, true)) => YearCheck::Open(id),
    })
}

/// Inserts and posts an entry in `journal_id` (already locked).
async fn post_entry(
    conn: &mut PgConnection,
    journal_id: Uuid,
    fiscal_year_id: Uuid,
    date: NaiveDate,
    description: String,
    lines: Vec<JournalEntryLineInput>,
    sub: Uuid,
) -> RepositoryResult<JournalEntry> {
    let entry = sqlx::query_as::<_, JournalEntry>(
        "INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, description, created_by_id)
         VALUES ($1, $2, $3, $4, $5) RETURNING *",
    )
    .bind(journal_id)
    .bind(fiscal_year_id)
    .bind(date)
    .bind(&description)
    .bind(sub)
    .fetch_one(&mut *conn)
    .await?;
    let input = JournalEntryUserInput {
        id: Some(entry.id),
        journal_id,
        entry_date: date,
        description,
        lines,
    };
    insert_entry_lines(conn, entry.id, &input).await?;
    number_and_post(conn, &entry, sub).await
}

/// Locks the first document of the group of a document (the invoice a
/// credit note credits, or the invoice itself), so allocations on one group
/// are checked one after the other.
async fn lock_group(conn: &mut PgConnection, target: &AllocationTarget) -> RepositoryResult<()> {
    let table = match target {
        AllocationTarget::Invoice(_) => "invoices",
        AllocationTarget::PurchaseInvoice(_) => "purchase_invoices",
        AllocationTarget::OpeningItem(id) => {
            sqlx::query("SELECT id FROM opening_items WHERE id = $1 FOR UPDATE")
                .bind(id)
                .execute(&mut *conn)
                .await?;
            return Ok(());
        }
        AllocationTarget::Account { .. } => return Ok(()),
    };
    let id = match target {
        AllocationTarget::Invoice(id) | AllocationTarget::PurchaseInvoice(id) => *id,
        AllocationTarget::OpeningItem(_) | AllocationTarget::Account { .. } => return Ok(()),
    };
    sqlx::query(AssertSqlSafe(format!(
        "SELECT g.id FROM {table} d JOIN {table} g ON g.id = coalesce(d.credited_invoice_id, d.id)
         WHERE d.id = $1 FOR UPDATE OF g"
    )))
    .bind(id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The currency and rate of the statement of a line: the account's
/// currency, and units of it per unit of company currency.
async fn statement_currency(
    conn: &mut PgConnection,
    line_id: Uuid,
) -> RepositoryResult<(String, BigDecimal)> {
    Ok(sqlx::query_as(
        "SELECT s.currency_code::TEXT, s.currency_rate FROM bank_statement_lines l
         JOIN bank_statements s ON s.id = l.statement_id WHERE l.id = $1",
    )
    .bind(line_id)
    .fetch_one(&mut *conn)
    .await?)
}

/// What an allocation books besides its amount in the bank currency.
#[derive(Clone, Debug, PartialEq)]
struct Booking {
    /// The allocated amount in company currency, without sign.
    bank_company: BigDecimal,
    /// What it settles of a document when bank or document is in another
    /// currency than the company's; None otherwise (booked as before).
    settlement: Option<Settlement>,
    /// Bank and document in the same currency (automatic matching only
    /// books those).
    same_currency: bool,
}

/// Payments that convert to a little more than the open amount settle it
/// (rates of banks and of the rate table differ): up to this part of it.
const OVERPAY_TOLERANCE_PERCENT: i64 = 5;

/// The allocation part shared by manual and automatic matching. Expects the
/// line and the document group to be locked. Returns the refusal, or what
/// the allocation books when it may be inserted.
async fn check_allocation(
    conn: &mut PgConnection,
    line: &BankLineView,
    request: &AllocationRequest,
) -> RepositoryResult<Result<Booking, AllocateOutcome>> {
    if !request.amount.is_positive() || request.amount > line.rest.abs() {
        return Ok(Err(AllocateOutcome::ExceedsLine));
    }
    let incoming = line.amount.is_positive();
    let company = document_currency::company_currency(conn).await?;
    let (bank_code, bank_rate) = statement_currency(conn, line.id).await?;
    let bank_company = if bank_code == company {
        request.amount.clone()
    } else {
        document_currency::convert(&request.amount, &bank_rate, 2)
    };
    let (target, id) = match &request.target {
        AllocationTarget::Invoice(id) => ("invoice", *id),
        AllocationTarget::PurchaseInvoice(id) => ("purchase_invoice", *id),
        AllocationTarget::OpeningItem(id) => ("opening_item", *id),
        AllocationTarget::Account {
            account_id,
            customer_id,
        } => {
            let account: Option<(bool,)> = sqlx::query_as(
                "SELECT is_active AND allows_posting FROM accounting_accounts WHERE id = $1",
            )
            .bind(account_id)
            .fetch_optional(&mut *conn)
            .await?;
            let refused = match account {
                None => Some(AllocateOutcome::AccountNotFound),
                Some((false,)) => Some(AllocateOutcome::UnusableAccount),
                Some((true,)) => match customer_id {
                    Some(customer) => {
                        let exists: Option<(Uuid,)> = sqlx::query_as(
                            "SELECT id FROM customers WHERE id = $1 AND deleted_at IS NULL",
                        )
                        .bind(customer)
                        .fetch_optional(&mut *conn)
                        .await?;
                        exists.is_none().then_some(AllocateOutcome::AccountNotFound)
                    }
                    None => None,
                },
            };
            return Ok(match refused {
                Some(refused) => Err(refused),
                None => Ok(Booking {
                    bank_company,
                    settlement: None,
                    same_currency: bank_code == company,
                }),
            });
        }
    };
    let Some(document) = open_document(conn, target, id).await? else {
        return Ok(Err(AllocateOutcome::DocumentNotFinal));
    };
    let document_incoming = if target == "opening_item" {
        sqlx::query_scalar("SELECT incoming FROM opening_items WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await?
    } else {
        matches!(
            (target, document.kind.as_str()),
            ("invoice", "invoice") | ("purchase_invoice", "credit_note")
        )
    };
    if document_incoming != incoming {
        return Ok(Err(AllocateOutcome::WrongDirection));
    }
    if bank_code == company && document.currency_code == company {
        if request.amount > document.open_amount {
            return Ok(Err(AllocateOutcome::ExceedsOpen));
        }
        return Ok(Ok(Booking {
            bank_company,
            settlement: None,
            same_currency: true,
        }));
    }
    // Another currency on one side: the currency module books it.
    let Some(rates) = hooks::currency_rates() else {
        return Ok(Err(AllocateOutcome::Currency(
            document_currency::CURRENCY_INACTIVE,
        )));
    };
    if !rates.active(conn).await? {
        return Ok(Err(AllocateOutcome::Currency(
            document_currency::CURRENCY_INACTIVE,
        )));
    }
    if rates.exchange_accounts(conn).await?.is_none() {
        return Ok(Err(AllocateOutcome::Currency(EXCHANGE_ACCOUNTS_MISSING)));
    }
    let settled = if document.currency_code == bank_code {
        if request.amount > document.open_amount {
            return Ok(Err(AllocateOutcome::ExceedsOpen));
        }
        request.amount.clone()
    } else if document.currency_code == company {
        if bank_company > document.open_amount {
            return Ok(Err(AllocateOutcome::ExceedsOpen));
        }
        bank_company.clone()
    } else {
        let Some((rate, _)) = rates
            .rate_on(conn, &document.currency_code, line.entry_date)
            .await?
        else {
            return Ok(Err(AllocateOutcome::Currency(document_currency::NO_RATE)));
        };
        let converted = document_currency::to_document(&bank_company, &rate, 2);
        let tolerance = &document.open_amount * BigDecimal::from(OVERPAY_TOLERANCE_PERCENT)
            / BigDecimal::from(100);
        if converted > &document.open_amount + tolerance {
            return Ok(Err(AllocateOutcome::ExceedsOpen));
        }
        document_currency::settled_by(&bank_company, &rate, &document.open_amount)
    };
    Ok(Ok(Booking {
        settlement: Some(document_currency::settle(
            &bank_company,
            &settled,
            &document.open_amount,
            &document.open_amount_company,
            incoming,
        )),
        bank_company,
        same_currency: document.currency_code == bank_code,
    }))
}

/// The currency of the document an allocation settles.
async fn target_currency(
    conn: &mut PgConnection,
    target: &AllocationTarget,
) -> RepositoryResult<Option<String>> {
    let (sql, id) = match target {
        AllocationTarget::Invoice(id) => (
            "SELECT currency_code::TEXT FROM invoices WHERE id = $1",
            *id,
        ),
        AllocationTarget::PurchaseInvoice(id) => (
            "SELECT currency_code::TEXT FROM purchase_invoices WHERE id = $1",
            *id,
        ),
        AllocationTarget::OpeningItem(id) => (
            "SELECT coalesce(currency_code, company_currency_code())::TEXT
             FROM opening_items WHERE id = $1",
            *id,
        ),
        AllocationTarget::Account { .. } => return Ok(None),
    };
    Ok(sqlx::query_scalar(sql)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?)
}

/// The lines that move an allocation off the bank (or suspense) account:
/// the counter line on the document's account at its carrying value, and
/// the exchange difference on the gain or loss account. `company` is the
/// allocation in company currency with the sign of the line, `currency`
/// what it settles in the document currency (same sign). None when an
/// exchange difference has no account to go to.
async fn counter_lines(
    conn: &mut PgConnection,
    (account, customer): (Uuid, Option<Uuid>),
    description: &str,
    company: &BigDecimal,
    difference: &BigDecimal,
    currency: Option<LineCurrency>,
) -> RepositoryResult<Option<Vec<JournalEntryLineInput>>> {
    // In both directions: bank = carrying + difference (signed).
    let carrying = company - difference;
    let mut counter = entry_line(account, &-carrying, customer, description);
    counter.amount_currency = currency.map(|c| LineCurrency {
        code: c.code,
        amount: -c.amount,
    });
    let mut lines = vec![counter];
    if !difference.is_zero() {
        let accounts = match hooks::currency_rates() {
            Some(rates) => rates.exchange_accounts(conn).await?,
            None => None,
        };
        let Some(accounts) = accounts else {
            return Ok(None);
        };
        // A gain is a credit, a loss a debit.
        let account = if difference.is_positive() {
            accounts.gain
        } else {
            accounts.loss
        };
        lines.push(entry_line(account, &-difference.clone(), None, description));
    }
    Ok(Some(lines))
}

async fn insert_allocation(
    conn: &mut PgConnection,
    line: &BankLineView,
    request: &AllocationRequest,
    booking: &Booking,
    auto: bool,
    journal_entry_id: Option<Uuid>,
    sub: Uuid,
) -> RepositoryResult<()> {
    let positive = line.amount.is_positive();
    let sign = |amount: &BigDecimal| {
        if positive {
            amount.clone()
        } else {
            -amount.clone()
        }
    };
    let signed = sign(&request.amount);
    let foreign = booking.bank_company != request.amount || booking.settlement.is_some();
    let amount_company = foreign.then(|| sign(&booking.bank_company));
    let amount_currency = booking
        .settlement
        .as_ref()
        .map(|settlement| sign(&settlement.amount_currency));
    let exchange_difference = booking
        .settlement
        .as_ref()
        .map_or_else(BigDecimal::zero, |settlement| {
            settlement.exchange_difference.clone()
        });
    let (mut invoice_id, mut purchase_invoice_id, mut opening_item_id) = (None, None, None);
    let (mut account_id, mut customer_id) = (None, None);
    let target = match &request.target {
        AllocationTarget::Invoice(id) => {
            invoice_id = Some(*id);
            "invoice"
        }
        AllocationTarget::PurchaseInvoice(id) => {
            purchase_invoice_id = Some(*id);
            "purchase_invoice"
        }
        AllocationTarget::OpeningItem(id) => {
            opening_item_id = Some(*id);
            "opening_item"
        }
        AllocationTarget::Account {
            account_id: account,
            customer_id: customer,
        } => {
            account_id = Some(*account);
            customer_id = *customer;
            "account"
        }
    };
    sqlx::query(
        "INSERT INTO bank_allocations
             (line_id, target, invoice_id, purchase_invoice_id, opening_item_id, account_id,
              customer_id, amount, auto, journal_entry_id, created_by_id, amount_currency,
              amount_company, exchange_difference)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(line.id)
    .bind(target)
    .bind(invoice_id)
    .bind(purchase_invoice_id)
    .bind(opening_item_id)
    .bind(account_id)
    .bind(customer_id)
    .bind(signed)
    .bind(auto)
    .bind(journal_entry_id)
    .bind(sub)
    .bind(amount_currency)
    .bind(amount_company)
    .bind(exchange_difference)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The proposal a new statement may book without asking: the only
/// structured reference with exactly the open amount, or the only purchase
/// invoice of a supplier with this IBAN and exactly this amount. When both
/// kinds of evidence are there they point to different documents (and may
/// be different contacts: a reference of A, the IBAN and amount of B), so
/// the line is left for the user to choose (issue #8).
///
/// A payment or batch payment found by its own reference (the end-to-end
/// identification, or the batch reference) with exactly the line's amount
/// is booked when it is the only one and every other piece of evidence
/// points to a document it pays; otherwise the line is left as well.
pub fn automatic_choice(suggestions: &[Suggestion]) -> Option<&Suggestion> {
    let by_reference: Vec<&Suggestion> = suggestions
        .iter()
        .filter(|s| s.reason == "structured_reference")
        .collect();
    let by_iban: Vec<&Suggestion> = suggestions
        .iter()
        .filter(|s| s.reason == "supplier_iban")
        .collect();
    let by_payment: Vec<&Suggestion> = suggestions
        .iter()
        .filter(|s| s.reason == "batch_reference" || s.reason == "payment_reference")
        .collect();
    match by_payment.as_slice() {
        [] => {}
        [one] => {
            let agrees = by_reference
                .iter()
                .chain(by_iban.iter())
                .all(|s| one.covers.contains(&s.target_id));
            return agrees.then_some(*one);
        }
        _ => return None,
    }
    match (by_reference.as_slice(), by_iban.as_slice()) {
        ([one], []) | ([], [one]) => Some(one),
        _ => None,
    }
}

/// Matches the lines of a new statement that need no choice (see
/// [`automatic_choice`]).
pub async fn auto_match(
    conn: &mut PgConnection,
    statement_id: Uuid,
    sub: Uuid,
) -> RepositoryResult<i64> {
    let mut matched = 0;
    for line in lines_on(conn, statement_id).await? {
        let suggestions = suggestions_for(conn, &line, &[]).await?;
        let Some(one) = automatic_choice(&suggestions) else {
            continue;
        };
        if matches!(one.target.as_str(), "batch_payment" | "supplier_payment") {
            if let Some(payments) = crate::modules::hooks::bank_matching()
                && payments.auto_reconcile(conn, line.id, one, sub).await?
            {
                matched += 1;
            }
            continue;
        }
        let request = AllocationRequest {
            line_id: line.id,
            target: match one.target.as_str() {
                "opening_item" => AllocationTarget::OpeningItem(one.target_id),
                "purchase_invoice" => AllocationTarget::PurchaseInvoice(one.target_id),
                _ => AllocationTarget::Invoice(one.target_id),
            },
            amount: one.amount.clone(),
        };
        lock_group(conn, &request.target).await?;
        let line = line_on(conn, line.id).await?;
        if let Ok(booking) = check_allocation(conn, &line, &request).await?
            && booking.same_currency
        {
            insert_allocation(conn, &line, &request, &booking, true, None, sub).await?;
            matched += 1;
        }
    }
    Ok(matched)
}

#[async_trait]
impl BankStatementsRepository for PgPool {
    async fn get_full(&self, id: Uuid) -> RepositoryResult<BankStatementFull> {
        let mut conn = self.acquire().await?;
        full_on(&mut conn, id).await
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<BankStatementOrderBy, BankStatementFilterBy>,
    ) -> RepositoryResult<(PaginatorMeta, Vec<BankStatementResolved>)> {
        paged(
            self,
            STATEMENT_SELECT,
            "d.new_balance_date DESC, d.display_number DESC",
            query,
        )
        .await
    }

    async fn import(
        &self,
        file_name: String,
        statements: Vec<CodaStatement>,
        sub: Uuid,
    ) -> RepositoryResult<ImportOutcome> {
        // Statements without movements (banks send a file every day) are
        // not stored: nothing to match or post, and their balances carry
        // over to the next statement anyway.
        if statements.iter().all(|s| s.lines.is_empty()) {
            return Ok(ImportOutcome::NoMovements);
        }
        let mut tx = self.begin().await?;
        // Find the journal of every statement, then lock those journals in
        // id order before reading or writing statements: two imports (or an
        // import and a posting) of the same account wait for each other.
        let mut journals = Vec::with_capacity(statements.len());
        for statement in &statements {
            let Ok(Some(iban)) = normalize_iban(&statement.account) else {
                return Ok(ImportOutcome::UnknownAccount(statement.account.clone()));
            };
            let journal: Option<(Uuid, String, String)> = sqlx::query_as(
                "SELECT id, code, coalesce(currency_code, company_currency_code())::TEXT
                 FROM accounting_journals
                 WHERE iban = $1 AND journal_type = 'financial'",
            )
            .bind(&iban)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((journal_id, code, currency)) = journal else {
                return Ok(ImportOutcome::UnknownAccount(iban));
            };
            if !statement.currency.eq_ignore_ascii_case(&currency) {
                return Ok(ImportOutcome::Currency);
            }
            journals.push((journal_id, code, currency));
        }
        let mut ids: Vec<Uuid> = journals.iter().map(|(id, _, _)| *id).collect();
        ids.sort();
        ids.dedup();
        // The VAT lock date first, then the journals: the lock order of
        // every posting (docs/integrity.md, "Concurrency").
        let locked = crate::tenant::vat_return::lock::locked_until(&mut tx).await?;
        sqlx::query("SELECT id FROM accounting_journals WHERE id = ANY($1) ORDER BY id FOR UPDATE")
            .bind(&ids)
            .execute(&mut *tx)
            .await?;

        let mut created = Vec::new();
        let company = document_currency::company_currency(&mut tx).await?;
        for (statement, (journal_id, journal_code, currency)) in
            statements.into_iter().zip(journals)
        {
            if statement.lines.is_empty() {
                continue;
            }
            // An account in another currency: the rate of the statement
            // day converts its lines (the last known rate, with its date).
            let (rate, rate_date) = if currency == company {
                (BigDecimal::from(1), None)
            } else {
                let rates = match hooks::currency_rates() {
                    Some(rates) if rates.active(&mut tx).await? => rates,
                    _ => {
                        return Ok(ImportOutcome::CurrencyRule(
                            document_currency::CURRENCY_INACTIVE,
                        ));
                    }
                };
                match rates
                    .rate_on(&mut tx, &currency, statement.new_balance_date)
                    .await?
                {
                    Some((rate, date)) => (rate, Some(date)),
                    None => return Ok(ImportOutcome::CurrencyRule(document_currency::NO_RATE)),
                }
            };
            let year = statement.year;
            let number = format!("{journal_code}/{year}/{:03}", statement.sequence);
            let exists: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM bank_statements WHERE journal_id = $1 AND year = $2 AND sequence = $3",
            )
            .bind(journal_id)
            .bind(year)
            .bind(statement.sequence)
            .fetch_optional(&mut *tx)
            .await?;
            if exists.is_some() {
                return Ok(ImportOutcome::Duplicate(number));
            }
            let later_posted: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM bank_statements
                 WHERE journal_id = $1 AND status = 'posted'
                   AND (year > $2 OR (year = $2 AND sequence > $3)) LIMIT 1",
            )
            .bind(journal_id)
            .bind(year)
            .bind(statement.sequence)
            .fetch_optional(&mut *tx)
            .await?;
            if later_posted.is_some() {
                return Ok(ImportOutcome::OlderThanPosted(number));
            }
            // Nothing is stored with a movement in a closed VAT period
            // (checked after the duplicate check: a statement imported
            // before stays a duplicate).
            if statement
                .lines
                .iter()
                .any(|l| crate::tenant::vat_return::lock::is_locked(locked, l.entry_date))
            {
                return Err(crate::common::error::RepositoryError::VatRule(
                    crate::tenant::vat_return::lock::PERIOD_LOCKED,
                ));
            }
            let previous: Option<(BigDecimal,)> = sqlx::query_as(
                "SELECT new_balance FROM bank_statements WHERE journal_id = $1
                   AND (year < $2 OR (year = $2 AND sequence < $3))
                 ORDER BY year DESC, sequence DESC LIMIT 1",
            )
            .bind(journal_id)
            .bind(year)
            .bind(statement.sequence)
            .fetch_optional(&mut *tx)
            .await?;
            let gap = previous.is_some_and(|(balance,)| balance != statement.old_balance);
            let inserted: Result<(Uuid,), sqlx::Error> = sqlx::query_as(
                "INSERT INTO bank_statements
                     (journal_id, sequence, year, old_balance, old_balance_date, new_balance,
                      new_balance_date, previous_gap, file_name, created_by_id, currency_code,
                      currency_rate, currency_rate_date)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) RETURNING id",
            )
            .bind(journal_id)
            .bind(statement.sequence)
            .bind(year)
            .bind(&statement.old_balance)
            .bind(statement.old_balance_date)
            .bind(&statement.new_balance)
            .bind(statement.new_balance_date)
            .bind(gap)
            .bind(&file_name)
            .bind(sub)
            .bind(&currency)
            .bind(&rate)
            .bind(rate_date)
            .fetch_one(&mut *tx)
            .await;
            let id = match inserted {
                Ok((id,)) => id,
                Err(e) => {
                    let e = RepositoryError::from(e);
                    if e.constraint() == Some(SEQUENCE_KEY) {
                        return Ok(ImportOutcome::Duplicate(number));
                    }
                    return Err(e);
                }
            };
            // The next statement (read earlier) may now follow on this one.
            sqlx::query(
                "UPDATE bank_statements n SET previous_gap = n.old_balance <> $4
                 WHERE n.id = (SELECT id FROM bank_statements WHERE journal_id = $1
                                 AND (year > $2 OR (year = $2 AND sequence > $3))
                               ORDER BY year, sequence LIMIT 1)
                   AND n.status = 'draft'",
            )
            .bind(journal_id)
            .bind(year)
            .bind(statement.sequence)
            .bind(&statement.new_balance)
            .execute(&mut *tx)
            .await?;
            for (index, line) in statement.lines.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO bank_statement_lines
                         (statement_id, line_no, entry_date, value_date, amount, counterparty_name,
                          counterparty_iban, counterparty_bic, communication, structured_reference,
                          bank_reference, transaction_code, details, end_to_end_id)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
                )
                .bind(id)
                .bind(i32::try_from(index + 1)?)
                .bind(line.entry_date)
                .bind(line.value_date)
                .bind(&line.amount)
                .bind(line.counterparty_name.chars().take(255).collect::<String>())
                .bind(&line.counterparty_iban)
                .bind(
                    line.counterparty_bic
                        .as_ref()
                        .map(|b| b.chars().take(11).collect::<String>()),
                )
                .bind(&line.communication)
                .bind(&line.structured_reference)
                .bind(line.bank_reference.chars().take(21).collect::<String>())
                .bind(line.transaction_code.chars().take(8).collect::<String>())
                .bind(&line.details)
                .bind(
                    line.end_to_end_id
                        .as_ref()
                        .map(|r| r.chars().take(35).collect::<String>()),
                )
                .execute(&mut *tx)
                .await?;
            }
            created.push(id);
        }
        let mut auto_matched = 0;
        for id in &created {
            auto_matched += auto_match(&mut tx, *id, sub).await?;
        }
        crate::modules::hooks::sync_payments(&mut tx, Some(sub)).await?;
        let mut result = Vec::with_capacity(created.len());
        for id in created {
            result.push(statement_on(&mut tx, id).await?);
        }
        tx.commit().await?;
        Ok(ImportOutcome::Imported(ImportResult {
            statements: result,
            auto_matched,
        }))
    }

    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<DeleteOutcome> {
        let mut tx = self.begin().await?;
        let (status,): (String,) =
            sqlx::query_as("SELECT status FROM bank_statements WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        if status != "draft" {
            return Ok(DeleteOutcome::NotDraft);
        }
        sqlx::query("DELETE FROM bank_statements WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        crate::modules::hooks::sync_payments(&mut tx, None).await?;
        tx.commit().await?;
        Ok(DeleteOutcome::Deleted)
    }

    async fn post(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<PostOutcome> {
        #[derive(sqlx::FromRow)]
        struct Head {
            journal_id: Uuid,
            status: String,
            year: i32,
            sequence: i32,
            new_balance_date: NaiveDate,
            updated_at: DateTime<Utc>,
        }
        let mut tx = self.begin().await?;
        // The VAT lock date with a share lock before any other lock, as
        // the generated postings do: a closing VAT return and this posting
        // wait for each other (the trigger then sees the new lock date).
        crate::tenant::vat_return::lock::locked_until(&mut tx).await?;
        // The journal first, as every posting does (no deadlock).
        let (journal_id,): (Uuid,) =
            sqlx::query_as("SELECT journal_id FROM bank_statements WHERE id = $1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        let (active, bank_account): (bool, Option<Uuid>) = sqlx::query_as(
            "SELECT is_active, account_id FROM accounting_journals WHERE id = $1 FOR UPDATE",
        )
        .bind(journal_id)
        .fetch_one(&mut *tx)
        .await?;
        let head = sqlx::query_as::<_, Head>(
            "SELECT journal_id, status, year, sequence, new_balance_date, updated_at
             FROM bank_statements WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if head.status != "draft" {
            return Ok(PostOutcome::NotDraft);
        }
        if head.updated_at != updated_at {
            return Ok(PostOutcome::Changed);
        }
        let earlier: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM bank_statements
             WHERE journal_id = $1 AND status = 'draft' AND id <> $2
               AND (year < $3 OR (year = $3 AND sequence < $4)) LIMIT 1",
        )
        .bind(head.journal_id)
        .bind(id)
        .bind(head.year)
        .bind(head.sequence)
        .fetch_optional(&mut *tx)
        .await?;
        if earlier.is_some() {
            return Ok(PostOutcome::EarlierDraft);
        }
        let (true, Some(bank_account)) = (active, bank_account) else {
            return Ok(PostOutcome::JournalInactive);
        };
        let fiscal_year_id = match fiscal_year(&mut tx, head.new_balance_date).await? {
            YearCheck::None => return Ok(PostOutcome::NoFiscalYear),
            YearCheck::Closed => return Ok(PostOutcome::ClosedFiscalYear),
            YearCheck::Open(id) => id,
        };
        let lines = lines_on(&mut tx, id).await?;
        let allocations = sqlx::query_as::<_, AllocationView>(AssertSqlSafe(format!(
            "{ALLOCATION_SELECT}
             WHERE a.line_id IN (SELECT id FROM bank_statement_lines WHERE statement_id = $1)
             ORDER BY a.created_at, a.id"
        )))
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let suspense = if lines.iter().any(|l| !l.rest.is_zero()) {
            match suspense_account(&mut tx).await? {
                Some(account) => Some(account),
                None => return Ok(PostOutcome::SuspenseMissing),
            }
        } else {
            None
        };
        let statement = statement_on(&mut tx, id).await?;
        let company = document_currency::company_currency(&mut tx).await?;
        let foreign_bank = statement.currency_code != company;
        let mut entry_lines = Vec::new();
        for line in &lines {
            let description = line_description(line);
            let bank_index = entry_lines.len();
            let mut bank_company = BigDecimal::zero();
            for allocation in allocations.iter().filter(|a| a.line_id == line.id) {
                let target = match allocation.target.as_str() {
                    "invoice" => {
                        AllocationTarget::Invoice(allocation.invoice_id.unwrap_or_default())
                    }
                    "purchase_invoice" => AllocationTarget::PurchaseInvoice(
                        allocation.purchase_invoice_id.unwrap_or_default(),
                    ),
                    "opening_item" => AllocationTarget::OpeningItem(
                        allocation.opening_item_id.unwrap_or_default(),
                    ),
                    _ => AllocationTarget::Account {
                        account_id: allocation.account_id.unwrap_or_default(),
                        customer_id: allocation.customer_id,
                    },
                };
                let Some(account) = document_account(&mut tx, &target).await? else {
                    return Ok(PostOutcome::UnusableAccount);
                };
                let allocated = allocation
                    .amount_company
                    .clone()
                    .unwrap_or_else(|| allocation.amount.clone());
                let currency = match (
                    &allocation.amount_currency,
                    target_currency(&mut tx, &target).await?,
                ) {
                    (Some(amount), Some(code)) if code != company => Some(LineCurrency {
                        code,
                        amount: amount.clone(),
                    }),
                    _ => None,
                };
                let Some(counter) = counter_lines(
                    &mut tx,
                    account,
                    &description,
                    &allocated,
                    &allocation.exchange_difference,
                    currency,
                )
                .await?
                else {
                    return Ok(PostOutcome::Currency(EXCHANGE_ACCOUNTS_MISSING));
                };
                bank_company += &allocated;
                entry_lines.extend(counter);
            }
            if let (false, Some(suspense)) = (line.rest.is_zero(), suspense) {
                let rest = if foreign_bank {
                    document_currency::convert(&line.rest, &statement.currency_rate, 2)
                } else {
                    line.rest.clone()
                };
                bank_company += &rest;
                entry_lines.push(entry_line(suspense, &-rest, None, &description));
            }
            if !foreign_bank {
                // Rounded parts add up to the line in company currency.
                bank_company = line.amount.clone();
            }
            let mut bank = entry_line(bank_account, &bank_company, None, &description);
            if foreign_bank {
                bank.amount_currency = Some(LineCurrency {
                    code: statement.currency_code.clone(),
                    amount: line.amount.clone(),
                });
            }
            entry_lines.insert(bank_index, bank);
        }
        if !accounts_usable(&mut tx, &entry_lines).await? {
            return Ok(PostOutcome::UnusableAccount);
        }
        let entry_id = if entry_lines.is_empty() {
            None
        } else {
            Some(
                post_entry(
                    &mut tx,
                    head.journal_id,
                    fiscal_year_id,
                    head.new_balance_date,
                    format!("{} {}", statement.display_number, statement.journal_name)
                        .chars()
                        .take(255)
                        .collect(),
                    entry_lines,
                    sub,
                )
                .await?
                .id,
            )
        };
        let Some(entry_id) = entry_id else {
            // Without movements there is nothing to post: delete it instead.
            return Ok(PostOutcome::NoLines);
        };
        sqlx::query(
            "UPDATE bank_statements SET status = 'posted', journal_entry_id = $2, posted_at = now(),
                 posted_by_id = $3
             WHERE id = $1",
        )
        .bind(id)
        .bind(entry_id)
        .bind(sub)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(PostOutcome::Posted)
    }

    async fn allocate(
        &self,
        request: AllocationRequest,
        sub: Uuid,
    ) -> RepositoryResult<AllocateOutcome> {
        let mut tx = self.begin().await?;
        // The VAT lock date with a share lock before any other lock: the
        // lock order of every posting (docs/integrity.md, "Concurrency").
        crate::tenant::vat_return::lock::locked_until(&mut tx).await?;
        let (statement_id, journal_id): (Uuid, Uuid) = sqlx::query_as(
            "SELECT s.id, s.journal_id FROM bank_statement_lines l
             JOIN bank_statements s ON s.id = l.statement_id WHERE l.id = $1",
        )
        .bind(request.line_id)
        .fetch_one(&mut *tx)
        .await?;
        // Journal, then statement, line and document group: the order of a
        // posting, so allocations and postings queue without deadlock.
        let (active, bank_account): (bool, Option<Uuid>) = sqlx::query_as(
            "SELECT is_active, account_id FROM accounting_journals WHERE id = $1 FOR UPDATE",
        )
        .bind(journal_id)
        .fetch_one(&mut *tx)
        .await?;
        let (status, statement_date): (String, NaiveDate) = sqlx::query_as(
            "SELECT status, new_balance_date FROM bank_statements WHERE id = $1 FOR UPDATE",
        )
        .bind(statement_id)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("SELECT id FROM bank_statement_lines WHERE id = $1 FOR UPDATE")
            .bind(request.line_id)
            .execute(&mut *tx)
            .await?;
        lock_group(&mut tx, &request.target).await?;
        let line = line_on(&mut tx, request.line_id).await?;
        let booking = match check_allocation(&mut tx, &line, &request).await? {
            Ok(booking) => booking,
            Err(refused) => return Ok(refused),
        };
        let mut entry_id = None;
        if status == "posted" {
            // The amount sits on the suspense account: move it.
            if !active || bank_account.is_none() {
                return Ok(AllocateOutcome::JournalInactive);
            }
            let Some(suspense) = suspense_account(&mut tx).await? else {
                return Ok(AllocateOutcome::SuspenseMissing);
            };
            // Dated as the posting of the statement it completes.
            let fiscal_year_id = match fiscal_year(&mut tx, statement_date).await? {
                YearCheck::None => return Ok(AllocateOutcome::NoFiscalYear),
                YearCheck::Closed => return Ok(AllocateOutcome::ClosedFiscalYear),
                YearCheck::Open(id) => id,
            };
            let Some(account) = document_account(&mut tx, &request.target).await? else {
                return Ok(AllocateOutcome::UnusableAccount);
            };
            let sign = |amount: &BigDecimal| {
                if line.amount.is_positive() {
                    amount.clone()
                } else {
                    -amount.clone()
                }
            };
            let signed = sign(&booking.bank_company);
            let company = document_currency::company_currency(&mut tx).await?;
            let currency = match (
                &booking.settlement,
                target_currency(&mut tx, &request.target).await?,
            ) {
                (Some(settlement), Some(code)) if code != company => Some(LineCurrency {
                    code,
                    amount: sign(&settlement.amount_currency),
                }),
                _ => None,
            };
            let difference = booking
                .settlement
                .as_ref()
                .map_or_else(BigDecimal::zero, |s| s.exchange_difference.clone());
            let description = line_description(&line);
            let Some(counter) = counter_lines(
                &mut tx,
                account,
                &description,
                &signed,
                &difference,
                currency,
            )
            .await?
            else {
                return Ok(AllocateOutcome::Currency(EXCHANGE_ACCOUNTS_MISSING));
            };
            let mut lines = vec![entry_line(suspense, &signed, None, &description)];
            lines.extend(counter);
            if !accounts_usable(&mut tx, &lines).await? {
                return Ok(AllocateOutcome::UnusableAccount);
            }
            let statement = statement_on(&mut tx, statement_id).await?;
            let entry = post_entry(
                &mut tx,
                journal_id,
                fiscal_year_id,
                statement_date,
                format!("{} {}", statement.display_number, description)
                    .chars()
                    .take(255)
                    .collect(),
                lines,
                sub,
            )
            .await?;
            entry_id = Some(entry.id);
        } else {
            // A draft changes: a /post with the old version must fail.
            sqlx::query("UPDATE bank_statements SET updated_at = clock_timestamp() WHERE id = $1")
                .bind(statement_id)
                .execute(&mut *tx)
                .await?;
        }
        insert_allocation(&mut tx, &line, &request, &booking, false, entry_id, sub).await?;
        if let AllocationTarget::Account {
            account_id,
            customer_id,
        } = &request.target
            && let Some(key) = counterparty_key(&line)
        {
            sqlx::query(
                "INSERT INTO bank_counterparty_accounts (counterparty_key, account_id, customer_id)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (counterparty_key) DO UPDATE
                 SET account_id = EXCLUDED.account_id, customer_id = EXCLUDED.customer_id,
                     updated_at = now()",
            )
            .bind(key)
            .bind(account_id)
            .bind(customer_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(AllocateOutcome::Allocated(statement_id))
    }

    async fn unallocate(&self, id: Uuid, sub: Uuid) -> RepositoryResult<UnallocateOutcome> {
        let mut tx = self.begin().await?;
        // The VAT lock date with a share lock before any other lock: the
        // lock order of every posting (docs/integrity.md, "Concurrency").
        crate::tenant::vat_return::lock::locked_until(&mut tx).await?;
        let (statement_id, journal_id): (Uuid, Uuid) = sqlx::query_as(
            "SELECT s.id, s.journal_id FROM bank_allocations a
             JOIN bank_statement_lines l ON l.id = a.line_id
             JOIN bank_statements s ON s.id = l.statement_id WHERE a.id = $1",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        let (active,): (bool,) =
            sqlx::query_as("SELECT is_active FROM accounting_journals WHERE id = $1 FOR UPDATE")
                .bind(journal_id)
                .fetch_one(&mut *tx)
                .await?;
        let (status,): (String,) =
            sqlx::query_as("SELECT status FROM bank_statements WHERE id = $1 FOR UPDATE")
                .bind(statement_id)
                .fetch_one(&mut *tx)
                .await?;
        let (entry_id,): (Option<Uuid>,) = sqlx::query_as(
            "SELECT journal_entry_id FROM bank_allocations WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if status == "posted" {
            let siblings: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM bank_allocations a
                 JOIN bank_allocations b ON b.supplier_payment_id = a.supplier_payment_id
                     AND b.line_id = a.line_id AND b.id <> a.id
                 WHERE a.id = $1",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if siblings > 0 {
                return Ok(UnallocateOutcome::PaymentAsWhole);
            }
            let Some(entry_id) = entry_id else {
                return Ok(UnallocateOutcome::PartOfPosting);
            };
            if !active {
                return Ok(UnallocateOutcome::JournalInactive);
            }
            let original = sqlx::query_as::<_, JournalEntry>(
                "SELECT * FROM accounting_entries WHERE id = $1 AND status = 'posted' FOR UPDATE",
            )
            .bind(entry_id)
            .fetch_one(&mut *tx)
            .await?;
            let YearCheck::Open(fiscal_year_id) = fiscal_year(&mut tx, original.entry_date).await?
            else {
                return Ok(UnallocateOutcome::ClosedFiscalYear);
            };
            let reversal = sqlx::query_as::<_, JournalEntry>(
                "INSERT INTO accounting_entries
                     (journal_id, fiscal_year_id, entry_date, description, reversal_of_id, created_by_id)
                 VALUES ($1, $2, $3, $4, $5, $6) RETURNING *",
            )
            .bind(original.journal_id)
            .bind(fiscal_year_id)
            .bind(original.entry_date)
            .bind(original.description.chars().take(255).collect::<String>())
            .bind(original.id)
            .bind(sub)
            .fetch_one(&mut *tx)
            .await?;
            sqlx::query(
                "INSERT INTO accounting_entry_lines
                     (entry_id, line_no, account_id, description, debit, credit, customer_id,
                      currency_code, amount_currency)
                 SELECT $1, line_no, account_id, description, credit, debit, customer_id,
                     currency_code, -amount_currency
                 FROM accounting_entry_lines WHERE entry_id = $2",
            )
            .bind(reversal.id)
            .bind(original.id)
            .execute(&mut *tx)
            .await?;
            number_and_post(&mut tx, &reversal, sub).await?;
        } else {
            sqlx::query("UPDATE bank_statements SET updated_at = clock_timestamp() WHERE id = $1")
                .bind(statement_id)
                .execute(&mut *tx)
                .await?;
        }
        // A payment is matched as a whole: undoing one of its allocations
        // on a draft statement undoes the others of the line too.
        sqlx::query(
            "DELETE FROM bank_allocations
             WHERE id = $1
                OR (journal_entry_id IS NULL
                    AND (supplier_payment_id, line_id) = (SELECT supplier_payment_id, line_id
                                                          FROM bank_allocations WHERE id = $1))",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        crate::modules::hooks::sync_payments(&mut tx, Some(sub)).await?;
        tx.commit().await?;
        Ok(UnallocateOutcome::Removed(statement_id))
    }

    async fn statement_of_line(&self, line_id: Uuid) -> RepositoryResult<Uuid> {
        Ok(
            sqlx::query_scalar("SELECT statement_id FROM bank_statement_lines WHERE id = $1")
                .bind(line_id)
                .fetch_one(self)
                .await?,
        )
    }

    async fn open_documents(
        &self,
        incoming: bool,
        customer_id: Option<Uuid>,
        search: Option<String>,
    ) -> RepositoryResult<Vec<OpenDocument>> {
        Ok(sqlx::query_as::<_, OpenDocument>(AssertSqlSafe(format!(
            "SELECT target, id, kind, display_number, customer_id, customer_name, supplier_name, invoice_date,
                 due_date, amount, open_amount, structured_reference, supplier_number, currency_code,
                 open_amount_company
             FROM ({OPEN_DOCUMENTS}) d
             WHERE d.incoming = $1 AND d.open_amount > 0
               AND ($2::UUID IS NULL OR d.customer_id = $2)
               AND ($3::TEXT IS NULL
                    OR d.display_number ILIKE '%' || $3 || '%'
                    OR d.customer_name ILIKE '%' || $3 || '%'
                    OR d.supplier_number ILIKE '%' || $3 || '%'
                    OR {} LIKE '%' || regexp_replace($3, '[^0-9]', '', 'g') || '%'
                       AND regexp_replace($3, '[^0-9]', '', 'g') <> '')
             ORDER BY d.due_date, d.display_number
             LIMIT 50",
            reference_digits_sql("d.structured_reference")
        )))
        .bind(incoming)
        .bind(customer_id)
        .bind(search)
        .fetch_all(self)
        .await?)
    }
}
