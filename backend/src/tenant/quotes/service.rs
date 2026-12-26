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
use crate::tenant::invoices::model::InvoiceFull;
use crate::tenant::quotes::dto::{QuoteInput, STATUS_INVALID, SetStatusInput};
use crate::tenant::quotes::model::{QuoteFull, QuoteResolved};
use crate::tenant::quotes::repository::{IssueOutcome, ToInvoiceOutcome};
use crate::tenant::sales::document::{
    IdInput, NO_LINES, NOT_ISSUED, ONLY_DRAFT, SendInput, VersionInput,
};
use crate::tenant::sales::lines::REQUIRED;
use crate::tenant::sales::print::{
    CurrencySource, PrintSource, document_lang, file_name, print_document, render, subject,
};
use crate::tenant::sales::query::{QuoteFilterBy, QuoteOrderBy};
use crate::tenant::sales::service::{SecondDate, TaxRule};
use chrono::Days;
use serde_json::{Value, json};
use uuid::Uuid;

pub const QUOTE_CHANGED: &str = "Az árajánlat időközben módosult, töltse be újra";
pub const NOT_INVOICEABLE: &str =
    "Csak kiadott vagy elfogadott, rendelés nélküli árajánlatból készülhet számla";

pub trait QuotesService {
    fn get_full(&self, id: Uuid)
    -> impl Future<Output = AccountingServiceResult<QuoteFull>> + Send;
    fn get_paged(
        &self,
        query: &ResourceQuery<QuoteOrderBy, QuoteFilterBy>,
    ) -> impl Future<Output = AccountingServiceResult<(PaginatorMeta, Vec<QuoteResolved>)>> + Send;
    fn create(
        &self,
        input: &QuoteInput,
    ) -> impl Future<Output = AccountingServiceResult<QuoteFull>> + Send;
    fn update(
        &self,
        input: &QuoteInput,
    ) -> impl Future<Output = AccountingServiceResult<QuoteFull>> + Send;
    fn delete(&self, id: Uuid) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn issue(
        &self,
        input: &VersionInput,
    ) -> impl Future<Output = AccountingServiceResult<QuoteFull>> + Send;
    fn set_status(
        &self,
        input: &SetStatusInput,
    ) -> impl Future<Output = AccountingServiceResult<QuoteFull>> + Send;
    fn to_invoice(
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
    /// The PDF of a quote, with the seller and customer as they are now.
    async fn quote_pdf(&self, quote: &QuoteFull) -> AccountingServiceResult<(Vec<u8>, Value)> {
        let q = &quote.quote;
        let lang = document_lang(&q.language);
        // The addresses are written in the document's language.
        let (seller, customer) = i18n::scope(lang, async {
            self.module()
                .sales_repo(self.active_tenant()?)?
                .parties(q.customer_id, q.language.clone())
                .await
                .map_err(AccountingServiceError::from)
        })
        .await?;
        let document = print_document(
            PrintSource {
                kind: "quote",
                number: q.display_number.as_deref(),
                date: q.quote_date,
                second_date: q.valid_until,
                seller: seller.clone(),
                customer,
                customer_type: &q.customer_type,
                lines: &quote.lines,
                vat_breakdown: &quote.vat_breakdown,
                total_net: &q.total_net,
                total_vat: &q.total_vat,
                total: &q.total,
                structured_reference: None,
                credited_number: None,
                notes: &q.notes,
                currency: CurrencySource::of(
                    &q.currency_code,
                    &q.company_currency,
                    &q.currency_rate,
                    q.currency_rate_date,
                    None,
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

impl<'a, T> QuotesService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn get_full(&self, id: Uuid) -> AccountingServiceResult<QuoteFull> {
        Ok(self
            .module()
            .quotes_repo(self.active_tenant()?)?
            .get_full(id)
            .await?)
    }

    async fn get_paged(
        &self,
        query: &ResourceQuery<QuoteOrderBy, QuoteFilterBy>,
    ) -> AccountingServiceResult<(PaginatorMeta, Vec<QuoteResolved>)> {
        Ok(self
            .module()
            .quotes_repo(self.active_tenant()?)?
            .get_paged(query)
            .await?)
    }

    async fn create(&self, input: &QuoteInput) -> AccountingServiceResult<QuoteFull> {
        let (draft, _) = self
            .complete_draft(&input.0, SecondDate::QuoteValidity, TaxRule::Usable)
            .await?;
        Ok(self
            .module()
            .quotes_repo(self.active_tenant()?)?
            .insert_draft(draft, self.claims()?.sub())
            .await?)
    }

    async fn update(&self, input: &QuoteInput) -> AccountingServiceResult<QuoteFull> {
        let repo = self.module().quotes_repo(self.active_tenant()?)?;
        let Some(id) = input.0.id else {
            return Err(AccountingServiceError::Fields(json!({"id": REQUIRED})));
        };
        if !repo.get_full(id).await?.quote.is_draft() {
            return Err(AccountingServiceError::Rule(ONLY_DRAFT));
        }
        let (draft, _) = self
            .complete_draft(&input.0, SecondDate::QuoteValidity, TaxRule::Usable)
            .await?;
        Ok(repo.update_draft(draft).await?)
    }

    async fn delete(&self, id: Uuid) -> AccountingServiceResult<()> {
        let repo = self.module().quotes_repo(self.active_tenant()?)?;
        if !repo.get_full(id).await?.quote.is_draft() {
            return Err(AccountingServiceError::Rule(ONLY_DRAFT));
        }
        Ok(repo.delete_draft(id).await?)
    }

    async fn issue(&self, input: &VersionInput) -> AccountingServiceResult<QuoteFull> {
        let repo = self.module().quotes_repo(self.active_tenant()?)?;
        match repo.issue(input.id, input.updated_at).await? {
            IssueOutcome::Issued => Ok(repo.get_full(input.id).await?),
            IssueOutcome::NotDraft => Err(AccountingServiceError::Rule(ONLY_DRAFT)),
            IssueOutcome::Changed => Err(AccountingServiceError::Conflict(QUOTE_CHANGED)),
            IssueOutcome::NoLines => Err(AccountingServiceError::Rule(NO_LINES)),
        }
    }

    async fn set_status(&self, input: &SetStatusInput) -> AccountingServiceResult<QuoteFull> {
        if input.status != "accepted" && input.status != "rejected" {
            return Err(AccountingServiceError::Rule(STATUS_INVALID));
        }
        let repo = self.module().quotes_repo(self.active_tenant()?)?;
        if !repo.set_status(input.id, input.status.clone()).await? {
            // Not found gives 404; another status gives the rule.
            repo.get_full(input.id).await?;
            return Err(AccountingServiceError::Rule(STATUS_INVALID));
        }
        Ok(repo.get_full(input.id).await?)
    }

    async fn to_invoice(&self, input: &IdInput) -> AccountingServiceResult<InvoiceFull> {
        let tenant = self.active_tenant()?;
        let quote = self
            .module()
            .quotes_repo(tenant)?
            .get_full(input.id)
            .await?
            .quote;
        let customer = self
            .module()
            .sales_repo(tenant)?
            .customer(quote.customer_id)
            .await?;
        let settings = self.module().invoicing_settings_repo(tenant)?.get().await?;
        let days = customer
            .and_then(|c| c.payment_days)
            .unwrap_or(settings.payment_days);
        let today = self.today();
        let due = today
            .checked_add_days(Days::new(u64::try_from(days.max(0)).unwrap_or(0)))
            .unwrap_or(today);
        match self
            .module()
            .quotes_repo(tenant)?
            .to_invoice(input.id, today, due, self.claims()?.sub())
            .await?
        {
            ToInvoiceOutcome::Created(invoice_id) => Ok(self
                .module()
                .invoices_repo(tenant)?
                .get_full(invoice_id)
                .await?),
            ToInvoiceOutcome::NotInvoiceable => Err(AccountingServiceError::Rule(NOT_INVOICEABLE)),
        }
    }

    async fn print(&self, id: Uuid) -> AccountingServiceResult<(Vec<u8>, String)> {
        let quote = self.get_full(id).await?;
        let (pdf, _) = self.quote_pdf(&quote).await?;
        Ok((
            pdf,
            file_name("quote", quote.quote.display_number.as_deref()),
        ))
    }

    async fn send(&self, input: &SendInput) -> AccountingServiceResult<()> {
        let quote = self.get_full(input.id).await?;
        let Some(number) = quote.quote.display_number.clone() else {
            return Err(AccountingServiceError::Rule(NOT_ISSUED));
        };
        let (pdf, seller) = self.quote_pdf(&quote).await?;
        self.send_document(
            &input.to,
            quote.quote.customer_email.as_deref(),
            &quote.quote.language,
            &seller,
            || subject("quote", &number),
            &file_name("quote", Some(&number)),
            pdf,
        )
        .await
    }
}
