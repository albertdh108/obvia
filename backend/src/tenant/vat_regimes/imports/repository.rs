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

use crate::common::error::{RepositoryError, RepositoryResult};
use crate::tenant::invoicing_settings::repository::settings_on;
use crate::tenant::journal_entries::dto::user_input::{
    JournalEntryLineInput, JournalEntryUserInput,
};
use crate::tenant::journal_entries::model::JournalEntry;
use crate::tenant::journal_entries::repository::{
    insert_lines as insert_entry_lines, number_and_post,
};
use crate::tenant::vat_regimes::imports::dto::ImportDraft;
use crate::tenant::vat_regimes::imports::model::ImportDeclarationView;
use crate::tenant::vat_return::lock::{booking_date, locked_until};
use crate::tenant::vat_return::pack::{Grids, ImportFacts, Pack};
use crate::tenant::vat_return::record::record_entry_grids;
use async_trait::async_trait;
use bigdecimal::{BigDecimal, Zero};
use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// The import VAT is deferred, but the company's country pack has no grids
/// for it.
pub const UNMAPPED_IMPORT: &str =
    "Az import áfa fordított adózására az ország áfabevallásában nincs rovat";

const VIEW: &str = "SELECT d.id, d.document_number, d.declaration_date,
        d.supplier_id, s.name as supplier_name, d.paid_to_id, p.name as paid_to_name,
        d.deferred, d.customs_value, d.duties, d.other_costs, d.vat_base, d.vat_amount,
        d.notes, d.status, d.journal_entry_id,
        j.code || '/' || fy.name || '/' || lpad(e.number::TEXT, greatest(5, length(e.number::TEXT)), '0')
            as journal_entry_display_number,
        e.entry_date as booking_date,
        coalesce((SELECT jsonb_agg(jsonb_build_object(
                     'id', pi.id,
                     'display_number', CASE WHEN pi.number IS NULL THEN NULL
                         ELSE pj.code || '/' || pi.year || '/' || lpad(pi.number::TEXT, greatest(5, length(pi.number::TEXT)), '0') END,
                     'supplier_name', coalesce(pi.supplier ->> 'name', ps.name),
                     'supplier_number', pi.supplier_number,
                     'invoice_date', pi.invoice_date,
                     'total_net', coalesce(pi.total_net,
                         (SELECT coalesce(sum(l.net), 0) FROM purchase_invoice_lines l
                          WHERE l.purchase_invoice_id = pi.id))::TEXT)
                   ORDER BY pi.invoice_date, pi.id)
                  FROM import_declaration_purchase_invoices x
                  JOIN purchase_invoices pi ON pi.id = x.purchase_invoice_id
                  JOIN customers ps ON ps.id = pi.supplier_id
                  LEFT JOIN accounting_entries pe ON pe.id = pi.journal_entry_id
                  LEFT JOIN accounting_journals pj ON pj.id = pe.journal_id
                  WHERE x.import_declaration_id = d.id), '[]'::jsonb) as purchase_invoices,
        d.finalized_at, d.created_at, d.updated_at
    FROM import_declarations d
    LEFT JOIN customers s ON s.id = d.supplier_id
    LEFT JOIN customers p ON p.id = d.paid_to_id
    LEFT JOIN accounting_entries e ON e.id = d.journal_entry_id
    LEFT JOIN accounting_journals j ON j.id = e.journal_id
    LEFT JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportFinalizeOutcome {
    Finalized,
    AlreadyFinal,
    Changed,
    /// No VAT on the declaration.
    ZeroVat,
    /// VAT paid to customs, but nobody to owe it to.
    PaidToMissing,
    /// Purchase journal, payable, deductible VAT or (deferred) VAT account
    /// missing.
    SettingsIncomplete,
    /// Deferred, but the pack has no grids for deferred import VAT.
    NotInPack,
    JournalInactive,
    NoFiscalYear,
    NoFiscalYearForLateBooking,
    ClosedFiscalYear,
    UnusableAccount,
}

/// Whether purchase invoices can be linked to a declaration: final
/// invoices (not credit notes) of the declaration's supplier, each on one
/// declaration only (docs/vat-regimes.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkCheck {
    Ok,
    /// Missing, a credit note or still a draft.
    NotFinalInvoice,
    OtherSupplier,
    OnOtherDeclaration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftOutcome {
    Done,
    NotFound,
    NotDraft,
    Changed,
}

#[async_trait]
pub trait ImportDeclarationsRepository: Send + Sync {
    async fn list(
        &self,
        purchase_invoice_id: Option<Uuid>,
    ) -> RepositoryResult<Vec<ImportDeclarationView>>;
    async fn get(&self, id: Uuid) -> RepositoryResult<Option<ImportDeclarationView>>;
    /// The company's setting: deferred by default.
    async fn deferral_default(&self) -> RepositoryResult<bool>;
    /// The contacts among `ids` that exist and are not deleted.
    async fn contacts_exist(&self, ids: &[Uuid]) -> RepositoryResult<bool>;
    /// Whether the purchase invoices can be linked to the declaration `id`
    /// (None: a new one) of `supplier_id`.
    async fn purchase_invoices_linkable(
        &self,
        ids: &[Uuid],
        supplier_id: Option<Uuid>,
        id: Option<Uuid>,
    ) -> RepositoryResult<LinkCheck>;
    /// Another declaration has this number (the MRN is unique).
    async fn document_number_taken(&self, number: &str, id: Option<Uuid>)
    -> RepositoryResult<bool>;
    async fn insert_draft(
        &self,
        draft: &ImportDraft,
        deferred: bool,
        sub: Uuid,
    ) -> RepositoryResult<Uuid>;
    async fn update_draft(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        draft: &ImportDraft,
        deferred: bool,
    ) -> RepositoryResult<DraftOutcome>;
    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<DraftOutcome>;
    async fn finalize(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<ImportFinalizeOutcome>;
}

async fn replace_links(
    conn: &mut PgConnection,
    id: Uuid,
    purchase_invoice_ids: &[Uuid],
) -> RepositoryResult<()> {
    sqlx::query(
        "DELETE FROM import_declaration_purchase_invoices WHERE import_declaration_id = $1",
    )
    .bind(id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO import_declaration_purchase_invoices (import_declaration_id, purchase_invoice_id)
         SELECT $1, unnest($2::UUID[])",
    )
    .bind(id)
    .bind(purchase_invoice_ids)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The grids of the customs declaration posted as `entry_id`, if it is one.
pub async fn entry_grids(
    conn: &mut PgConnection,
    pack: &Pack,
    entry_id: Uuid,
) -> RepositoryResult<Option<Grids>> {
    let row: Option<(bool, BigDecimal, BigDecimal)> = sqlx::query_as(
        "SELECT deferred, vat_base, vat_amount FROM import_declarations WHERE journal_entry_id = $1",
    )
    .bind(entry_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((deferred, vat_base, vat)) = row else {
        return Ok(None);
    };
    let facts = ImportFacts {
        deferred,
        vat_base,
        deductible_vat: vat.clone(),
        vat,
    };
    pack.import_grids(&facts)
        .map(Some)
        .ok_or(RepositoryError::VatRule(UNMAPPED_IMPORT))
}

/// The lines of the entry of a declaration: the deductible VAT on the
/// debit; on the credit the VAT due (deferred) or the party that paid it
/// to customs (with the contact).
pub fn entry_lines(
    vat: &BigDecimal,
    deductible_account: Uuid,
    credit_account: Uuid,
    credit_contact: Option<Uuid>,
) -> Vec<JournalEntryLineInput> {
    vec![
        JournalEntryLineInput {
            account_id: deductible_account,
            description: String::new(),
            debit: vat.clone(),
            credit: BigDecimal::zero(),
            customer_id: None,
        },
        JournalEntryLineInput {
            account_id: credit_account,
            description: String::new(),
            debit: BigDecimal::zero(),
            credit: vat.clone(),
            customer_id: credit_contact,
        },
    ]
}

#[async_trait]
impl ImportDeclarationsRepository for PgPool {
    async fn list(
        &self,
        purchase_invoice_id: Option<Uuid>,
    ) -> RepositoryResult<Vec<ImportDeclarationView>> {
        Ok(
            sqlx::query_as::<_, ImportDeclarationView>(sqlx::AssertSqlSafe(format!(
                "{VIEW} WHERE $1::UUID IS NULL OR EXISTS (
                 SELECT 1 FROM import_declaration_purchase_invoices x
                 WHERE x.import_declaration_id = d.id AND x.purchase_invoice_id = $1)
             ORDER BY d.declaration_date DESC, d.created_at DESC"
            )))
            .bind(purchase_invoice_id)
            .fetch_all(self)
            .await?,
        )
    }

    async fn get(&self, id: Uuid) -> RepositoryResult<Option<ImportDeclarationView>> {
        Ok(
            sqlx::query_as::<_, ImportDeclarationView>(sqlx::AssertSqlSafe(format!(
                "{VIEW} WHERE d.id = $1"
            )))
            .bind(id)
            .fetch_optional(self)
            .await?,
        )
    }

    async fn deferral_default(&self) -> RepositoryResult<bool> {
        Ok(sqlx::query_scalar(
            "SELECT import_vat_deferral FROM invoicing_settings ORDER BY id LIMIT 1",
        )
        .fetch_optional(self)
        .await?
        .unwrap_or(false))
    }

    async fn contacts_exist(&self, ids: &[Uuid]) -> RepositoryResult<bool> {
        // The supplier may also be the one who paid the VAT.
        let mut ids = ids.to_vec();
        ids.sort();
        ids.dedup();
        let found: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM customers WHERE id = ANY($1) AND deleted_at IS NULL",
        )
        .bind(&ids)
        .fetch_one(self)
        .await?;
        Ok(found as usize == ids.len())
    }

    async fn purchase_invoices_linkable(
        &self,
        ids: &[Uuid],
        supplier_id: Option<Uuid>,
        id: Option<Uuid>,
    ) -> RepositoryResult<LinkCheck> {
        if ids.is_empty() {
            return Ok(LinkCheck::Ok);
        }
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, supplier_id FROM purchase_invoices
             WHERE id = ANY($1) AND kind = 'invoice' AND status = 'final'",
        )
        .bind(ids)
        .fetch_all(self)
        .await?;
        if rows.len() != ids.len() {
            return Ok(LinkCheck::NotFinalInvoice);
        }
        if rows
            .iter()
            .any(|(_, supplier)| Some(*supplier) != supplier_id)
        {
            return Ok(LinkCheck::OtherSupplier);
        }
        let elsewhere: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM import_declaration_purchase_invoices
                 WHERE purchase_invoice_id = ANY($1)
                   AND import_declaration_id IS DISTINCT FROM $2)",
        )
        .bind(ids)
        .bind(id)
        .fetch_one(self)
        .await?;
        Ok(if elsewhere {
            LinkCheck::OnOtherDeclaration
        } else {
            LinkCheck::Ok
        })
    }

    async fn document_number_taken(
        &self,
        number: &str,
        id: Option<Uuid>,
    ) -> RepositoryResult<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM import_declarations
                 WHERE upper(btrim(document_number)) = upper(btrim($1))
                   AND id IS DISTINCT FROM $2)",
        )
        .bind(number)
        .bind(id)
        .fetch_one(self)
        .await?)
    }

    async fn insert_draft(
        &self,
        draft: &ImportDraft,
        deferred: bool,
        sub: Uuid,
    ) -> RepositoryResult<Uuid> {
        let mut tx = self.begin().await?;
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO import_declarations (document_number, declaration_date, supplier_id,
                 paid_to_id, deferred, customs_value, duties, other_costs, vat_base, vat_amount,
                 notes, created_by_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) RETURNING id",
        )
        .bind(&draft.document_number)
        .bind(draft.declaration_date)
        .bind(draft.supplier_id)
        .bind(draft.paid_to_id)
        .bind(deferred)
        .bind(&draft.customs_value)
        .bind(&draft.duties)
        .bind(&draft.other_costs)
        .bind(&draft.vat_base)
        .bind(&draft.vat_amount)
        .bind(&draft.notes)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        replace_links(&mut tx, id, &draft.purchase_invoice_ids).await?;
        tx.commit().await?;
        Ok(id)
    }

    async fn update_draft(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        draft: &ImportDraft,
        deferred: bool,
    ) -> RepositoryResult<DraftOutcome> {
        let mut tx = self.begin().await?;
        let head: Option<(String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT status, updated_at FROM import_declarations WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        match head {
            None => return Ok(DraftOutcome::NotFound),
            Some((status, _)) if status != "draft" => return Ok(DraftOutcome::NotDraft),
            Some((_, at)) if at != updated_at => return Ok(DraftOutcome::Changed),
            Some(_) => {}
        }
        sqlx::query(
            "UPDATE import_declarations SET document_number = $2, declaration_date = $3,
                 supplier_id = $4, paid_to_id = $5, deferred = $6, customs_value = $7,
                 duties = $8, other_costs = $9, vat_base = $10, vat_amount = $11, notes = $12,
                 updated_at = clock_timestamp()
             WHERE id = $1",
        )
        .bind(id)
        .bind(&draft.document_number)
        .bind(draft.declaration_date)
        .bind(draft.supplier_id)
        .bind(draft.paid_to_id)
        .bind(deferred)
        .bind(&draft.customs_value)
        .bind(&draft.duties)
        .bind(&draft.other_costs)
        .bind(&draft.vat_base)
        .bind(&draft.vat_amount)
        .bind(&draft.notes)
        .execute(&mut *tx)
        .await?;
        replace_links(&mut tx, id, &draft.purchase_invoice_ids).await?;
        tx.commit().await?;
        Ok(DraftOutcome::Done)
    }

    async fn delete_draft(&self, id: Uuid) -> RepositoryResult<DraftOutcome> {
        let mut tx = self.begin().await?;
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM import_declarations WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        match status.as_deref() {
            None => return Ok(DraftOutcome::NotFound),
            Some("draft") => {}
            Some(_) => return Ok(DraftOutcome::NotDraft),
        }
        sqlx::query("DELETE FROM import_declarations WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(DraftOutcome::Done)
    }

    async fn finalize(
        &self,
        id: Uuid,
        updated_at: DateTime<Utc>,
        sub: Uuid,
    ) -> RepositoryResult<ImportFinalizeOutcome> {
        use ImportFinalizeOutcome as O;
        #[derive(sqlx::FromRow)]
        struct Head {
            status: String,
            document_number: String,
            declaration_date: NaiveDate,
            paid_to_id: Option<Uuid>,
            deferred: bool,
            vat_amount: BigDecimal,
            updated_at: DateTime<Utc>,
        }
        let mut tx = self.begin().await?;
        let head = sqlx::query_as::<_, Head>(
            "SELECT status, document_number, declaration_date, paid_to_id, deferred, vat_amount,
                 updated_at
             FROM import_declarations WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if head.status != "draft" {
            return Ok(O::AlreadyFinal);
        }
        if head.updated_at != updated_at {
            return Ok(O::Changed);
        }
        if head.vat_amount.is_zero() {
            return Ok(O::ZeroVat);
        }
        if !head.deferred && head.paid_to_id.is_none() {
            return Ok(O::PaidToMissing);
        }
        // As a purchase invoice: dated in a closed VAT period, booked on
        // the first open day.
        let booking_date = booking_date(locked_until(&mut tx).await?, head.declaration_date);
        let late = booking_date != head.declaration_date;
        if head.deferred {
            let pack = crate::countries::pack_for(&mut tx)
                .await?
                .vat_return(booking_date);
            if pack.is_some_and(|p| p.imports.is_none()) {
                return Ok(O::NotInPack);
            }
        }
        let settings = settings_on(&mut tx).await?;
        let (Some(journal_id), Some(deductible), Some(payable)) = (
            settings.purchase_journal_id,
            settings.deductible_vat_account_id,
            settings.payable_account_id,
        ) else {
            return Ok(O::SettingsIncomplete);
        };
        let (credit_account, credit_contact) = if head.deferred {
            match settings.vat_account_id {
                Some(account) => (account, None),
                None => return Ok(O::SettingsIncomplete),
            }
        } else {
            (payable, head.paid_to_id)
        };
        let (journal_active,): (bool,) =
            sqlx::query_as("SELECT is_active FROM accounting_journals WHERE id = $1 FOR UPDATE")
                .bind(journal_id)
                .fetch_one(&mut *tx)
                .await?;
        if !journal_active {
            return Ok(O::JournalInactive);
        }
        let year: Option<(Uuid, bool)> = sqlx::query_as(
            "SELECT id, status = 'open' FROM accounting_fiscal_years
             WHERE $1 BETWEEN start_date AND end_date FOR SHARE",
        )
        .bind(booking_date)
        .fetch_optional(&mut *tx)
        .await?;
        let fiscal_year_id = match year {
            None if late => return Ok(O::NoFiscalYearForLateBooking),
            None => return Ok(O::NoFiscalYear),
            Some((_, false)) if late => return Ok(O::NoFiscalYearForLateBooking),
            Some((_, false)) => return Ok(O::ClosedFiscalYear),
            Some((id, true)) => id,
        };
        let lines = entry_lines(&head.vat_amount, deductible, credit_account, credit_contact);
        let mut used: Vec<Uuid> = lines.iter().map(|l| l.account_id).collect();
        used.sort();
        used.dedup();
        let usable: Vec<(bool,)> = sqlx::query_as(
            "SELECT is_active AND allows_posting FROM accounting_accounts WHERE id = ANY($1)
             FOR SHARE",
        )
        .bind(&used)
        .fetch_all(&mut *tx)
        .await?;
        if usable.len() != used.len() || usable.iter().any(|(ok,)| !ok) {
            return Ok(O::UnusableAccount);
        }
        // The customs document number, as a purchase entry carries the
        // supplier's number.
        let description: String = head.document_number.chars().take(255).collect();
        let entry = sqlx::query_as::<_, JournalEntry>(
            "INSERT INTO accounting_entries (journal_id, fiscal_year_id, entry_date, description, created_by_id)
             VALUES ($1, $2, $3, $4, $5) RETURNING *",
        )
        .bind(journal_id)
        .bind(fiscal_year_id)
        .bind(booking_date)
        .bind(&description)
        .bind(sub)
        .fetch_one(&mut *tx)
        .await?;
        let input = JournalEntryUserInput {
            id: Some(entry.id),
            journal_id,
            entry_date: booking_date,
            description,
            lines,
        };
        insert_entry_lines(&mut tx, entry.id, &input).await?;
        let posted = number_and_post(&mut tx, &entry, sub).await?;
        sqlx::query(
            "UPDATE import_declarations SET status = 'final', journal_entry_id = $2,
                 finalized_at = now(), finalized_by_id = $3, updated_at = clock_timestamp()
             WHERE id = $1",
        )
        .bind(id)
        .bind(posted.id)
        .bind(sub)
        .execute(&mut *tx)
        .await?;
        record_entry_grids(&mut tx, posted.id).await?;
        tx.commit().await?;
        Ok(O::Finalized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::str::FromStr;

    #[test]
    fn test_entry_lines_balance() {
        let (ded, due, forwarder) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let vat = BigDecimal::from_str("254.10").unwrap();
        let lines = entry_lines(&vat, ded, due, Some(forwarder));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].debit, vat);
        assert_eq!(lines[1].credit, vat);
        assert_eq!(lines[1].customer_id, Some(forwarder));
    }
}
