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

use crate::common::AppStateInterface;
use crate::common::dto::PaginatorMeta;
use crate::common::query_parser::ResourceQuery;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::invoices::repository::{CreditOutcome, FinalizeOutcome};
use crate::tenant::invoices::service::{
    ALREADY_FINAL, CREDIT_EXCEEDS_INVOICE, DATE_BEFORE_LAST_FINAL, ONLY_FINAL_CREDITABLE,
    ZERO_TOTAL,
};
use crate::tenant::invoicing_settings::service::ACCOUNT_NOT_FOUND;
use crate::tenant::journal_entries::service::{
    CLOSED_FISCAL_YEAR, JOURNAL_INACTIVE, NO_FISCAL_YEAR,
};
use crate::tenant::journals::service::ACCOUNT_UNUSABLE;
use crate::tenant::purchase_invoices::calc::default_reverse_charge;
use crate::tenant::purchase_invoices::dto::{
    CreditInput, PurchaseDraft, PurchaseDraftLine, PurchaseInvoiceInput, parse_supplier_number,
};
use crate::tenant::purchase_invoices::model::{
    AttachmentFile, AttachmentInfo, PurchaseInvoiceFull, PurchaseInvoiceResolved,
};
use crate::tenant::purchase_invoices::repository::AttachmentUpload;
use crate::tenant::sales::document::{NO_LINES, ONLY_DRAFT, TAX_UNUSABLE, VersionInput};
use crate::tenant::sales::lines::REQUIRED;
use crate::tenant::sales::query::{PurchaseInvoiceFilterBy, PurchaseInvoiceOrderBy};
use crate::tenant::sales::service::{TAX_NOT_ON_INVOICE, TaxRule};
use chrono::Days;
use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const PURCHASE_INVOICE_CHANGED: &str = "A beszerzési számla időközben módosult, töltse be újra";
pub const PURCHASE_SETTINGS_INCOMPLETE: &str =
    "A számlázási beállítások hiányosak (beszerzési napló és számlák)";
pub const SUPPLIER_NOT_FOUND: &str = "A szállító nem található";
pub const NOT_A_SUPPLIER: &str = "A partner nincs szállítóként megjelölve";
pub const SUPPLIER_NUMBER_DUPLICATE: &str =
    "Ez a szállítói számlaszám ennél a szállítónál már szerepel";
pub const ATTACHMENT_TOO_LARGE: &str = "A fájl legfeljebb 10 MB lehet";
pub const ATTACHMENT_TYPE: &str = "Csak PDF, PNG vagy JPEG fájl tölthető fel";
pub const ATTACHMENT_EMPTY: &str = "A fájl üres";

pub const MAX_ATTACHMENT: usize = 10 * 1024 * 1024;

/// The type of a file from its first bytes; the name the client gives is
/// not trusted.
pub fn sniff(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(b"\xFF\xD8\xFF") {
        Some("image/jpeg")
    } else {
        None
    }
}

/// A file name without path, control characters or quotes, at most 255
/// characters.
pub fn clean_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .take(255)
        .collect();
    match clean.trim() {
        "" => "bijlage".to_string(),
        name => name.to_string(),
    }
}

pub trait PurchaseInvoicesService {
    fn get_full(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<PurchaseInvoiceFull>> + Send;
    fn get_paged(
        &self,
        query: &ResourceQuery<PurchaseInvoiceOrderBy, PurchaseInvoiceFilterBy>,
    ) -> impl Future<Output = AccountingServiceResult<(PaginatorMeta, Vec<PurchaseInvoiceResolved>)>>
    + Send;
    fn create(
        &self,
        input: &PurchaseInvoiceInput,
    ) -> impl Future<Output = AccountingServiceResult<PurchaseInvoiceFull>> + Send;
    fn update(
        &self,
        input: &PurchaseInvoiceInput,
    ) -> impl Future<Output = AccountingServiceResult<PurchaseInvoiceFull>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn finalize(
        &self,
        input: &VersionInput,
    ) -> impl Future<Output = AccountingServiceResult<PurchaseInvoiceFull>> + Send;
    fn credit(
        &self,
        input: &CreditInput,
    ) -> impl Future<Output = AccountingServiceResult<PurchaseInvoiceFull>> + Send;
    fn upload_attachment(
        &self,
        purchase_invoice_id: Uuid,
        file: AttachmentUpload,
    ) -> impl Future<Output = AccountingServiceResult<AttachmentInfo>> + Send;
    fn get_attachment(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<AttachmentFile>> + Send;
    fn delete_attachment(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<()>> + Send;
}

impl<'a, T> BaseService<'a, T>
where
    T: AppStateInterface,
{
    /// Checks supplier, taxes and expense accounts, and fills in the due
    /// date, reverse charge and missing expense accounts.
    async fn purchase_draft(
        &self,
        input: &PurchaseInvoiceInput,
        tax_rule: TaxRule,
    ) -> AccountingServiceResult<PurchaseDraft> {
        let tenant = self.active_tenant()?;
        let repo = self.module().purchase_invoices_repo(tenant)?;
        let supplier = match repo.supplier(input.supplier_id).await? {
            None => {
                return Err(AccountingServiceError::Fields(
                    json!({"supplier_id": SUPPLIER_NOT_FOUND}),
                ));
            }
            Some(s) if !s.is_supplier => {
                return Err(AccountingServiceError::Fields(
                    json!({"supplier_id": NOT_A_SUPPLIER}),
                ));
            }
            Some(s) => s,
        };
        let mut wanted: Vec<Uuid> = input.lines.iter().map(|l| l.tax_id).collect();
        wanted.sort();
        wanted.dedup();
        let (usable_taxes, tax_message) = match tax_rule {
            TaxRule::Usable => (
                self.module()
                    .sales_repo(tenant)?
                    .usable_taxes(wanted)
                    .await?,
                TAX_UNUSABLE,
            ),
            TaxRule::OneOf(allowed) => (allowed, TAX_NOT_ON_INVOICE),
        };
        let account_of = |id: Option<Uuid>| id.or(supplier.expense_account_id);
        let mut account_ids: Vec<Uuid> = input
            .lines
            .iter()
            .filter_map(|l| account_of(l.expense_account_id))
            .collect();
        account_ids.sort();
        account_ids.dedup();
        let accounts = if account_ids.is_empty() {
            Vec::new()
        } else {
            self.module()
                .accounts_repo(tenant)?
                .get_by_ids(account_ids)
                .await?
        };
        let mut lines = Vec::new();
        let mut errors: Vec<Value> = Vec::new();
        for line in &input.lines {
            let mut error = Map::new();
            if !usable_taxes.contains(&line.tax_id) {
                error.insert("tax_id".into(), tax_message.into());
            }
            let account = account_of(line.expense_account_id);
            match account.map(|id| accounts.iter().find(|a| a.id == id)) {
                None => {
                    error.insert("expense_account_id".into(), REQUIRED.into());
                }
                Some(None) => {
                    error.insert("expense_account_id".into(), ACCOUNT_NOT_FOUND.into());
                }
                Some(Some(a)) if !(a.is_active && a.allows_posting) => {
                    error.insert("expense_account_id".into(), ACCOUNT_UNUSABLE.into());
                }
                Some(Some(_)) => {}
            }
            if let (true, Some(expense_account_id)) = (error.is_empty(), account) {
                lines.push(PurchaseDraftLine {
                    description: line.description.clone(),
                    quantity: line.quantity.clone(),
                    unit_price: line.unit_price.clone(),
                    tax_id: line.tax_id,
                    deductible_percent: line.deductible_percent.clone(),
                    expense_account_id,
                    net: line.net.clone(),
                    purchase_order_line_id: line.purchase_order_line_id,
                    keep_order_link: line.keep_order_link,
                });
                errors.push(Value::Null);
            } else {
                errors.push(Value::Object(error));
            }
        }
        if errors.iter().any(|e| !e.is_null()) {
            return Err(AccountingServiceError::Fields(
                json!({"line_errors": errors}),
            ));
        }
        let due_date = match input.due_date {
            Some(date) => date,
            None => {
                let days = match supplier.payment_days {
                    Some(days) => days,
                    None => {
                        self.module()
                            .invoicing_settings_repo(tenant)?
                            .get()
                            .await?
                            .payment_days
                    }
                };
                input
                    .invoice_date
                    .checked_add_days(Days::new(u64::try_from(days.max(0)).unwrap_or(0)))
                    .unwrap_or(input.invoice_date)
            }
        };
        let reverse_charge = match input.reverse_charge {
            Some(given) => given,
            None => {
                let home = self
                    .module()
                    .countries_repo(tenant)?
                    .company_country()
                    .await?;
                default_reverse_charge(
                    supplier.vat_number.as_deref(),
                    home.as_deref(),
                    input.invoice_date,
                )
            }
        };
        Ok(PurchaseDraft {
            id: input.id,
            supplier_id: input.supplier_id,
            supplier_number: input.supplier_number.clone(),
            invoice_date: input.invoice_date,
            due_date,
            reverse_charge,
            notes: input.notes.clone(),
            payment_reference: input.payment_reference.clone(),
            purchase_order_id: None,
            lines,
        })
    }

    /// The invoice of an attachment, which must still be a draft.
    async fn draft_of_attachment(&self, purchase_invoice_id: Uuid) -> AccountingServiceResult<()> {
        let invoice = self.get_full(purchase_invoice_id).await?;
        if !invoice.invoice.is_draft() {
            return Err(AccountingServiceError::Rule(ONLY_DRAFT));
        }
        Ok(())
    }
}

fn duplicate() -> impl Fn(crate::common::error::RepositoryError) -> AccountingServiceError {
    AccountingServiceError::duplicate_or(SUPPLIER_NUMBER_DUPLICATE, "supplier_number")
}

impl<'a, T> PurchaseInvoicesService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn get_full(&self, id: Uuid) -> AccountingServiceResult<PurchaseInvoiceFull> {
        Ok(self
            .module()
            .purchase_invoices_repo(self.active_tenant()?)?
            .get_full(id)
            .await?)
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<PurchaseInvoiceOrderBy, PurchaseInvoiceFilterBy>,
    ) -> AccountingServiceResult<(PaginatorMeta, Vec<PurchaseInvoiceResolved>)> {
        Ok(self
            .module()
            .purchase_invoices_repo(self.active_tenant()?)?
            .get_paged(query)
            .await?)
    }

    async fn create(
        &self,
        input: &PurchaseInvoiceInput,
    ) -> AccountingServiceResult<PurchaseInvoiceFull> {
        let draft = self.purchase_draft(input, TaxRule::Usable).await?;
        self.module()
            .purchase_invoices_repo(self.active_tenant()?)?
            .insert_draft(draft, self.claims()?.sub())
            .await
            .map_err(duplicate())
    }

    async fn update(
        &self,
        input: &PurchaseInvoiceInput,
    ) -> AccountingServiceResult<PurchaseInvoiceFull> {
        let repo = self
            .module()
            .purchase_invoices_repo(self.active_tenant()?)?;
        let Some(id) = input.id else {
            return Err(AccountingServiceError::Fields(json!({"id": REQUIRED})));
        };
        let current = repo.get_full(id).await?.invoice;
        if !current.is_draft() {
            return Err(AccountingServiceError::Rule(ONLY_DRAFT));
        }
        let mut input = input.clone();
        // A credit note stays with the supplier of the invoice it credits
        // and uses only its taxes.
        let tax_rule = match current.credited_invoice_id {
            Some(credited_id) => {
                input.supplier_id = current.supplier_id;
                TaxRule::OneOf(repo.invoice_taxes(credited_id).await?)
            }
            None => TaxRule::Usable,
        };
        let draft = self.purchase_draft(&input, tax_rule).await?;
        repo.update_draft(draft).await.map_err(duplicate())
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self
            .module()
            .purchase_invoices_repo(self.active_tenant()?)?;
        if !repo.get_full(id).await?.invoice.is_draft() {
            return Err(AccountingServiceError::Rule(ONLY_DRAFT));
        }
        Ok(repo.delete_draft(id).await?)
    }

    async fn finalize(&self, input: &VersionInput) -> AccountingServiceResult<PurchaseInvoiceFull> {
        let repo = self
            .module()
            .purchase_invoices_repo(self.active_tenant()?)?;
        let outcome = repo
            .finalize(input.id, input.updated_at, self.claims()?.sub())
            .await?;
        let rule = |message| Err(AccountingServiceError::Rule(message));
        match outcome {
            FinalizeOutcome::Finalized => Ok(repo.get_full(input.id).await?),
            FinalizeOutcome::AlreadyFinal => rule(ALREADY_FINAL),
            FinalizeOutcome::Changed => {
                Err(AccountingServiceError::Conflict(PURCHASE_INVOICE_CHANGED))
            }
            FinalizeOutcome::NoLines => rule(NO_LINES),
            FinalizeOutcome::ZeroTotal => rule(ZERO_TOTAL),
            FinalizeOutcome::SettingsIncomplete | FinalizeOutcome::SellerIncomplete => {
                rule(PURCHASE_SETTINGS_INCOMPLETE)
            }
            FinalizeOutcome::JournalInactive => rule(JOURNAL_INACTIVE),
            FinalizeOutcome::NoFiscalYear => rule(NO_FISCAL_YEAR),
            FinalizeOutcome::NoFiscalYearForLateBooking => {
                rule(crate::tenant::vat_return::lock::LATE_BOOKING_NO_FISCAL_YEAR)
            }
            FinalizeOutcome::ClosedFiscalYear => rule(CLOSED_FISCAL_YEAR),
            FinalizeOutcome::UnusableAccount => rule(ACCOUNT_UNUSABLE),
            FinalizeOutcome::UnusableTax => rule(TAX_UNUSABLE),
            FinalizeOutcome::CustomerNotFound => rule(SUPPLIER_NOT_FOUND),
            FinalizeOutcome::CreditExceedsInvoice => rule(CREDIT_EXCEEDS_INVOICE),
            FinalizeOutcome::DateBeforeLastFinal => rule(DATE_BEFORE_LAST_FINAL),
            FinalizeOutcome::MarginWithoutPurchasePrice
            | FinalizeOutcome::NoMarginScheme
            | FinalizeOutcome::MarginMixedWithExempt => rule(TAX_UNUSABLE),
            FinalizeOutcome::Rule(message) => rule(message),
        }
    }

    async fn credit(&self, input: &CreditInput) -> AccountingServiceResult<PurchaseInvoiceFull> {
        let supplier_number = parse_supplier_number(&input.supplier_number)
            .map_err(|e| AccountingServiceError::Fields(json!({"supplier_number": e})))?;
        let repo = self
            .module()
            .purchase_invoices_repo(self.active_tenant()?)?;
        match repo
            .credit(
                input.id,
                supplier_number,
                self.today(),
                self.claims()?.sub(),
            )
            .await
            .map_err(duplicate())?
        {
            CreditOutcome::Created(id) => Ok(repo.get_full(id).await?),
            CreditOutcome::NotCreditable => {
                Err(AccountingServiceError::Rule(ONLY_FINAL_CREDITABLE))
            }
        }
    }

    async fn upload_attachment(
        &self,
        purchase_invoice_id: Uuid,
        file: AttachmentUpload,
    ) -> AccountingServiceResult<AttachmentInfo> {
        if file.data.is_empty() {
            return Err(AccountingServiceError::Fields(
                json!({"file": ATTACHMENT_EMPTY}),
            ));
        }
        if file.data.len() > MAX_ATTACHMENT {
            return Err(AccountingServiceError::Fields(
                json!({"file": ATTACHMENT_TOO_LARGE}),
            ));
        }
        let Some(content_type) = sniff(&file.data) else {
            return Err(AccountingServiceError::Fields(
                json!({"file": ATTACHMENT_TYPE}),
            ));
        };
        self.draft_of_attachment(purchase_invoice_id).await?;
        Ok(self
            .module()
            .purchase_invoices_repo(self.active_tenant()?)?
            .add_attachment(
                purchase_invoice_id,
                AttachmentUpload {
                    file_name: clean_file_name(&file.file_name),
                    content_type: content_type.to_string(),
                    data: file.data,
                },
                self.claims()?.sub(),
            )
            .await?)
    }

    async fn get_attachment(&self, id: Uuid) -> AccountingServiceResult<AttachmentFile> {
        Ok(self
            .module()
            .purchase_invoices_repo(self.active_tenant()?)?
            .get_attachment(id)
            .await?)
    }

    async fn delete_attachment(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self
            .module()
            .purchase_invoices_repo(self.active_tenant()?)?;
        let file = repo.get_attachment(id).await?;
        self.draft_of_attachment(file.purchase_invoice_id).await?;
        Ok(repo.delete_attachment(id).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sniff_and_file_name() {
        assert_eq!(sniff(b"%PDF-1.7 ..."), Some("application/pdf"));
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n..."), Some("image/png"));
        assert_eq!(sniff(b"\xFF\xD8\xFF\xE0"), Some("image/jpeg"));
        assert_eq!(sniff(b"<html>"), None);
        assert_eq!(clean_file_name("C:\\scan\\fac\"tuur.pdf"), "factuur.pdf");
        assert_eq!(clean_file_name("../../etc/passwd"), "passwd");
        assert_eq!(clean_file_name("  "), "bijlage");
    }
}
