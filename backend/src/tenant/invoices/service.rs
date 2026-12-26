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
use crate::common::i18n;
use crate::common::query_parser::ResourceQuery;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::invoices::dto::InvoiceInput;
use crate::tenant::invoices::model::{InvoiceFull, InvoiceResolved};
use crate::tenant::invoices::repository::{CreditOutcome, FinalizeOutcome};
use crate::tenant::journal_entries::service::{
    CLOSED_FISCAL_YEAR, JOURNAL_INACTIVE, NO_FISCAL_YEAR,
};
use crate::tenant::journals::service::ACCOUNT_UNUSABLE;
use crate::tenant::sales::document::{
    CUSTOMER_NOT_FOUND, IdInput, NO_LINES, NOT_ISSUED, ONLY_DRAFT, SendInput, TAX_UNUSABLE,
    VersionInput,
};
use crate::tenant::sales::lines::REQUIRED;
use crate::tenant::sales::print::{
    CurrencySource, PrintSource, document_lang, file_name, print_document, render, subject,
};
use crate::tenant::sales::query::{InvoiceFilterBy, InvoiceOrderBy};
use crate::tenant::sales::service::{SecondDate, TaxRule};
use serde_json::{Value, json};
use uuid::Uuid;

pub const INVOICE_CHANGED: &str = "A számla időközben módosult, töltse be újra";
pub const ALREADY_FINAL: &str = "Ez a számla már végleges";
pub const ZERO_TOTAL: &str = "A számla végösszege nem lehet nulla";
pub const SETTINGS_INCOMPLETE: &str =
    "A számlázási beállítások hiányosak (értékesítési napló és számlák)";
pub const CREDIT_EXCEEDS_INVOICE: &str =
    "A jóváírások ÁFA-kulcsonként nem haladhatják meg a jóváírt számla összegét";
pub const SELLER_INCOMPLETE: &str =
    "Előbb add meg a cég nevét, címét és adószámát (Beállítások / Saját adatok)";
pub const MARGIN_WITHOUT_PURCHASE_PRICE: &str =
    "A különbözeti adózás alá eső tételhez meg kell adni a beszerzési árat";
pub const NO_MARGIN_SCHEME: &str = "A cég országának áfabevallásában nincs különbözeti adózás";
pub const MARGIN_MIXED_WITH_EXEMPT: &str = "Különbözeti adózású tétel nem állhat más adómentes (E) tétellel egy számlán; állíts ki két számlát";
pub const DATE_BEFORE_LAST_FINAL: &str =
    "A dátum nem lehet korábbi az év utolsó végleges számlájának vagy jóváírásának dátumánál";
pub const ONLY_FINAL_CREDITABLE: &str = "Csak végleges számlát lehet jóváírni";

pub trait InvoicesService {
    fn get_full(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<InvoiceFull>> + Send;
    fn get_paged(
        &self,
        query: &ResourceQuery<InvoiceOrderBy, InvoiceFilterBy>,
    ) -> impl Future<Output = AccountingServiceResult<(PaginatorMeta, Vec<InvoiceResolved>)>> + Send;
    fn create(
        &self,
        input: &InvoiceInput,
    ) -> impl Future<Output = AccountingServiceResult<InvoiceFull>> + Send;
    fn update(
        &self,
        input: &InvoiceInput,
    ) -> impl Future<Output = AccountingServiceResult<InvoiceFull>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn finalize(
        &self,
        input: &VersionInput,
    ) -> impl Future<Output = AccountingServiceResult<InvoiceFull>> + Send;
    fn credit(
        &self,
        input: &IdInput,
    ) -> impl Future<Output = AccountingServiceResult<InvoiceFull>> + Send;
    /// The PDF and its file name.
    fn print(
        &self,
        id: Uuid,
    ) -> impl Future<Output = AccountingServiceResult<(Vec<u8>, String)>> + Send;
    fn send(&self, input: &SendInput) -> impl Future<Output = AccountingServiceResult<()>> + Send;
}

impl<'a, T> BaseService<'a, T>
where
    T: AppStateInterface,
{
    /// The PDF of an invoice: a final one with the copies it keeps, a draft
    /// with the seller and customer as they are now.
    pub(crate) async fn invoice_pdf(
        &self,
        invoice: &InvoiceFull,
    ) -> AccountingServiceResult<(Vec<u8>, Value)> {
        let i = &invoice.invoice;
        let lang = document_lang(&i.language);
        let (seller, customer) = match (&invoice.seller_copy, &invoice.customer_copy) {
            (Some(seller), Some(customer)) => (seller.clone(), customer.clone()),
            // A draft: the addresses as they are now, in the document's language.
            _ => {
                i18n::scope(lang, async {
                    self.module()
                        .sales_repo(self.active_tenant()?)?
                        .parties(i.customer_id, i.language.clone())
                        .await
                        .map_err(AccountingServiceError::from)
                })
                .await?
            }
        };
        let document = print_document(
            PrintSource {
                kind: &i.kind,
                number: i.display_number.as_deref(),
                date: i.invoice_date,
                second_date: i.due_date,
                seller: seller.clone(),
                customer,
                customer_type: &i.customer_type,
                lines: &invoice.lines,
                vat_breakdown: &invoice.vat_breakdown,
                total_net: &i.total_net,
                total_vat: &i.total_vat,
                total: &i.total,
                structured_reference: i.structured_reference.as_deref(),
                credited_number: i.credited_invoice_display_number.as_deref(),
                notes: &i.notes,
                currency: CurrencySource::of(
                    &i.currency_code,
                    &i.company_currency,
                    &i.currency_rate,
                    i.currency_rate_date,
                    match (&i.total_net_company, &i.total_vat_company, &i.total_company) {
                        (Some(net), Some(vat), Some(total)) => Some((net, vat, total)),
                        _ => None,
                    },
                ),
            },
            lang,
        );
        let pdf = i18n::scope(lang, async { render(document) })
            .await
            .map_err(|e| AccountingServiceError::Internal(e.to_string()))?;
        Ok((pdf, seller))
    }
}

impl<'a, T> InvoicesService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn get_full(&self, id: Uuid) -> AccountingServiceResult<InvoiceFull> {
        Ok(self
            .module()
            .invoices_repo(self.active_tenant()?)?
            .get_full(id)
            .await?)
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<InvoiceOrderBy, InvoiceFilterBy>,
    ) -> AccountingServiceResult<(PaginatorMeta, Vec<InvoiceResolved>)> {
        Ok(self
            .module()
            .invoices_repo(self.active_tenant()?)?
            .get_paged(query)
            .await?)
    }

    async fn create(&self, input: &InvoiceInput) -> AccountingServiceResult<InvoiceFull> {
        let (draft, _) = self
            .complete_draft(&input.0, SecondDate::PaymentTerm, TaxRule::Usable)
            .await?;
        Ok(self
            .module()
            .invoices_repo(self.active_tenant()?)?
            .insert_draft(draft, self.claims()?.sub())
            .await?)
    }

    async fn update(&self, input: &InvoiceInput) -> AccountingServiceResult<InvoiceFull> {
        let repo = self.module().invoices_repo(self.active_tenant()?)?;
        let Some(id) = input.0.id else {
            return Err(AccountingServiceError::Fields(json!({"id": REQUIRED})));
        };
        let current = repo.get_full(id).await?.invoice;
        if !current.is_draft() {
            return Err(AccountingServiceError::Rule(ONLY_DRAFT));
        }
        let mut input = input.0.clone();
        // A credit note stays with the customer of the invoice it credits
        // and uses only its taxes (with the VAT copies of that invoice).
        let tax_rule = match current.credited_invoice_id {
            Some(credited_id) if current.kind == "credit_note" => {
                input.customer_id = current.customer_id;
                TaxRule::OneOf(repo.invoice_taxes(credited_id).await?)
            }
            _ => TaxRule::Usable,
        };
        let (draft, _) = self
            .complete_draft(&input, SecondDate::PaymentTerm, tax_rule)
            .await?;
        Ok(repo.update_draft(draft).await?)
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self.module().invoices_repo(self.active_tenant()?)?;
        if !repo.get_full(id).await?.invoice.is_draft() {
            return Err(AccountingServiceError::Rule(ONLY_DRAFT));
        }
        Ok(repo.delete_draft(id).await?)
    }

    async fn finalize(&self, input: &VersionInput) -> AccountingServiceResult<InvoiceFull> {
        let repo = self.module().invoices_repo(self.active_tenant()?)?;
        let language = repo.get_full(input.id).await?.invoice.language;
        // The copied addresses are written in the document's language.
        let outcome = i18n::scope(
            document_lang(&language),
            repo.finalize(input.id, input.updated_at, self.claims()?.sub()),
        )
        .await?;
        let rule = |message| Err(AccountingServiceError::Rule(message));
        match outcome {
            FinalizeOutcome::Finalized => Ok(repo.get_full(input.id).await?),
            FinalizeOutcome::AlreadyFinal => rule(ALREADY_FINAL),
            FinalizeOutcome::Changed => Err(AccountingServiceError::Conflict(INVOICE_CHANGED)),
            FinalizeOutcome::NoLines => rule(NO_LINES),
            FinalizeOutcome::ZeroTotal => rule(ZERO_TOTAL),
            FinalizeOutcome::SettingsIncomplete => rule(SETTINGS_INCOMPLETE),
            FinalizeOutcome::JournalInactive => rule(JOURNAL_INACTIVE),
            FinalizeOutcome::NoFiscalYear | FinalizeOutcome::NoFiscalYearForLateBooking => {
                rule(NO_FISCAL_YEAR)
            }
            FinalizeOutcome::ClosedFiscalYear => rule(CLOSED_FISCAL_YEAR),
            FinalizeOutcome::UnusableAccount => rule(ACCOUNT_UNUSABLE),
            FinalizeOutcome::UnusableTax => rule(TAX_UNUSABLE),
            FinalizeOutcome::CustomerNotFound => rule(CUSTOMER_NOT_FOUND),
            FinalizeOutcome::CreditExceedsInvoice => rule(CREDIT_EXCEEDS_INVOICE),
            FinalizeOutcome::DateBeforeLastFinal => rule(DATE_BEFORE_LAST_FINAL),
            FinalizeOutcome::MarginWithoutPurchasePrice => rule(MARGIN_WITHOUT_PURCHASE_PRICE),
            FinalizeOutcome::NoMarginScheme => rule(NO_MARGIN_SCHEME),
            FinalizeOutcome::MarginMixedWithExempt => rule(MARGIN_MIXED_WITH_EXEMPT),
            FinalizeOutcome::Rule(message) => rule(message),
            FinalizeOutcome::SellerIncomplete => rule(SELLER_INCOMPLETE),
        }
    }

    async fn credit(&self, input: &IdInput) -> AccountingServiceResult<InvoiceFull> {
        let repo = self.module().invoices_repo(self.active_tenant()?)?;
        match repo
            .credit(input.id, self.today(), self.claims()?.sub())
            .await?
        {
            CreditOutcome::Created(id) => Ok(repo.get_full(id).await?),
            CreditOutcome::NotCreditable => {
                Err(AccountingServiceError::Rule(ONLY_FINAL_CREDITABLE))
            }
        }
    }

    async fn print(&self, id: Uuid) -> AccountingServiceResult<(Vec<u8>, String)> {
        let invoice = self.get_full(id).await?;
        let (pdf, _) = self.invoice_pdf(&invoice).await?;
        Ok((
            pdf,
            file_name(
                &invoice.invoice.kind,
                invoice.invoice.display_number.as_deref(),
            ),
        ))
    }

    async fn send(&self, input: &SendInput) -> AccountingServiceResult<()> {
        let invoice = self.get_full(input.id).await?;
        let i = &invoice.invoice;
        let Some(number) = i.display_number.clone() else {
            return Err(AccountingServiceError::Rule(NOT_ISSUED));
        };
        let (pdf, seller) = self.invoice_pdf(&invoice).await?;
        self.send_document(
            &input.to,
            i.customer_email.as_deref(),
            &i.language,
            &seller,
            || subject(&i.kind, &number),
            &file_name(&i.kind, Some(&number)),
            pdf,
        )
        .await
    }
}
