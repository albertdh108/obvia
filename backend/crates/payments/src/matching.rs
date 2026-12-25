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

//! What the bank statements need from payments: proposals for an outgoing
//! line (a validated batch payment as a whole, matched by its reference or
//! its total, as Odoo does; or one payment by its end-to-end
//! identification, or by IBAN and amount), the automatic match of a
//! proposal and the status of payments after bank allocations change.

use crate::repository;
use bigdecimal::{BigDecimal, Zero};
use obvia::common::error::{RepositoryError, RepositoryResult};
use obvia::tenant::accounting_error::AccountingServiceError;
use obvia::tenant::bank_statements::model::{BankLineView, Suggestion};
use sqlx::{Connection, FromRow, PgConnection};
use uuid::Uuid;

fn repo_error(error: AccountingServiceError) -> RepositoryError {
    match error {
        AccountingServiceError::Repository(e) => e,
        other => RepositoryError::Custom(other.to_string()),
    }
}

/// The status of payments and batches from the bank allocations.
pub async fn sync(conn: &mut PgConnection, actor: Option<Uuid>) -> RepositoryResult<()> {
    repository::sync_status(conn, actor)
        .await
        .map_err(repo_error)
}

#[derive(FromRow)]
struct Candidate {
    kind: String,
    id: Uuid,
    reference: String,
    supplier_id: Option<Uuid>,
    supplier_name: Option<String>,
    amount: BigDecimal,
    by_reference: bool,
    by_iban: bool,
    covers: Vec<Uuid>,
}

/// Proposals for an outgoing line with nothing matched yet.
pub async fn suggestions(
    conn: &mut PgConnection,
    line: &BankLineView,
) -> RepositoryResult<Vec<Suggestion>> {
    if line.amount >= BigDecimal::zero() || !line.allocated.is_zero() {
        return Ok(Vec::new());
    }
    let amount = -line.amount.clone();
    // A reference matches whole (issue #9): the end-to-end identification
    // or the communication holds it with no letter or digit right before
    // or after it, so PAY/2026/10000 is not in PAY/2026/100000 but is in
    // /EREF/PAY/2026/10000/ or PAY/2026/10000-1 (see [`holds_reference`]).
    // Two absent IBANs are no match (NULL = NULL is not true, and not NULL
    // either for the decoded bool). The candidates are those of the amount
    // and journal; the reference is checked here.
    let text = format!(
        "{} {}",
        line.end_to_end_id.as_deref().unwrap_or_default(),
        line.communication
    );
    // Only payments of the line's own bank journal; a batch's amount and
    // documents per batch (not multiplied by the join of its items).
    let candidates = sqlx::query_as::<_, Candidate>(
        "WITH line_journal AS (
             SELECT s.journal_id FROM bank_statement_lines l
             JOIN bank_statements s ON s.id = l.statement_id WHERE l.id = $2
         ),
         batches AS (
             SELECT b.id, b.reference,
                 (SELECT sum(p.amount) FROM supplier_payments p
                  WHERE p.batch_id = b.id AND p.status = 'in_process' AND NOT p.not_executed)
                     as amount,
                 coalesce((SELECT array_agg(coalesce(i.purchase_invoice_id, i.opening_item_id))
                           FROM supplier_payments p
                           JOIN supplier_payment_items i ON i.payment_id = p.id
                           WHERE p.batch_id = b.id AND p.status = 'in_process'
                             AND NOT p.not_executed), '{}') as covers
             FROM batch_payments b
             WHERE b.status = 'validated' AND b.journal_id = (SELECT journal_id FROM line_journal)
         )
         SELECT 'batch_payment' as kind, b.id, b.reference, NULL::uuid as supplier_id,
             NULL::text as supplier_name, b.amount,
             false as by_reference, false as by_iban, b.covers
         FROM batches b
         WHERE b.amount = $1
         UNION ALL
         SELECT 'supplier_payment', p.id, p.reference, p.supplier_id, p.creditor_name, p.amount,
             false, coalesce(p.creditor_iban = $3, false),
             coalesce((SELECT array_agg(coalesce(i.purchase_invoice_id, i.opening_item_id))
                       FROM supplier_payment_items i WHERE i.payment_id = p.id), '{}')
         FROM supplier_payments p
         LEFT JOIN batch_payments b ON b.id = p.batch_id
         WHERE p.status = 'in_process' AND p.amount = $1
           AND p.journal_id = (SELECT journal_id FROM line_journal)
           AND (p.payment_method = 'manual' OR b.status IN ('validated', 'reconciled'))
         ORDER BY 1, 3",
    )
    .bind(&amount)
    .bind(line.id)
    .bind(&line.counterparty_iban)
    .fetch_all(&mut *conn)
    .await?;
    Ok(candidates
        .into_iter()
        .map(|mut c| {
            c.by_reference = holds_reference(&text, &c.reference);
            c
        })
        // A batch is proposed by its amount alone, a payment only with its
        // reference or IBAN.
        .filter(|c| c.kind == "batch_payment" || c.by_reference || c.by_iban)
        .map(|c| {
            let reason = match (c.kind.as_str(), c.by_reference, c.by_iban) {
                ("batch_payment", true, _) => "batch_reference",
                ("batch_payment", false, _) => "batch_amount",
                (_, true, _) => "payment_reference",
                _ => "payment_iban",
            };
            Suggestion {
                index: 0,
                target: c.kind,
                target_id: c.id,
                label: c.reference,
                customer_id: c.supplier_id,
                customer_name: c.supplier_name,
                amount: c.amount,
                reason: reason.into(),
                covers: c.covers,
            }
        })
        .collect())
}

/// Whether `text` holds `reference` whole, case ignored: at a place with
/// no letter or digit right before or after it. Separators such as `/`,
/// `-` or a space may touch it (an `/EREF/.../` field, our batch message id
/// `BATCH/OUT/2026/0001-20261225120000`, `PAY/2026/00012/F1341`), another
/// digit may not (PAY/2026/10000 is not in PAY/2026/100000).
fn holds_reference(text: &str, reference: &str) -> bool {
    let text = text.to_uppercase();
    let reference = reference.trim().to_uppercase();
    if reference.is_empty() {
        return false;
    }
    text.match_indices(&reference).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + reference.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// Reconciles a line with the proposal, inside a savepoint: a proposal
/// that no longer fits leaves nothing behind. Whether it was booked.
pub async fn auto_reconcile(
    conn: &mut PgConnection,
    line_id: Uuid,
    suggestion: &Suggestion,
    sub: Uuid,
) -> RepositoryResult<bool> {
    let mut savepoint = conn.begin().await?;
    match accept(&mut savepoint, line_id, suggestion, true, sub).await {
        Ok(_) => {
            savepoint.commit().await?;
            Ok(true)
        }
        Err(AccountingServiceError::Repository(e)) => Err(e),
        Err(_) => {
            savepoint.rollback().await?;
            Ok(false)
        }
    }
}

/// Reconciles a line with a batch payment (all its payments in process) or
/// one payment; the statement id.
pub async fn accept(
    conn: &mut PgConnection,
    line_id: Uuid,
    suggestion: &Suggestion,
    auto: bool,
    sub: Uuid,
) -> Result<Uuid, AccountingServiceError> {
    match suggestion.target.as_str() {
        "batch_payment" => {
            repository::reconcile(
                conn,
                line_id,
                &[],
                Some((suggestion.target_id, Vec::new())),
                auto,
                sub,
            )
            .await
        }
        _ => repository::reconcile(conn, line_id, &[suggestion.target_id], None, auto, sub).await,
    }
}

#[cfg(test)]
mod tests {
    use super::holds_reference;

    #[test]
    fn a_reference_is_held_whole() {
        // Separators may touch it.
        for text in [
            "PAY/2026/00012",
            "Betaling (pay/2026/00012), dank u",
            "REF-PAY/2026/00012-1",
            "/EREF/PAY/2026/00012/",
            "PAY/2026/00012/F1341",
            "PAY/2026/00012_x",
        ] {
            assert!(holds_reference(text, "PAY/2026/00012"), "{text}");
        }
        // A letter or digit may not.
        for text in [
            "PAY/2026/000123",
            "XPAY/2026/00012",
            "PAY/2026/0001",
            "1PAY/2026/00012",
            "",
        ] {
            assert!(!holds_reference(text, "PAY/2026/00012"), "{text}");
        }
        assert!(!holds_reference("PAY/2026/100000", "PAY/2026/10000"));
        assert!(holds_reference(
            "PAY/2026/100000 PAY/2026/10000.",
            "PAY/2026/10000"
        ));
        // The batch's own message id comes back from the bank.
        assert!(holds_reference(
            "BATCH/OUT/2026/0001-20261225120000",
            "BATCH/OUT/2026/0001"
        ));
        assert!(!holds_reference(
            "BATCH/OUT/2026/00010",
            "BATCH/OUT/2026/0001"
        ));
        assert!(!holds_reference("anything", "  "));
    }
}
