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

//! Service steps that quotes and invoices share: completing a draft from
//! the customer and the settings, and e-mailing a PDF.

use crate::common::AppStateInterface;
use crate::common::i18n;
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::sales::document::{
    CUSTOMER_NOT_FOUND, CustomerFacts, DocumentDraft, DocumentInput, EMAIL_INVALID, MAIL_OFF,
    TAX_UNUSABLE,
};
use crate::tenant::sales::lines::REQUIRED;
use crate::tenant::sales::print::{document_lang, message};
use chrono::{Days, NaiveDate, Utc};
use serde_json::{Value, json};
use tracing::error;
use uuid::Uuid;

pub const MAIL_FAILED: &str = "Az e-mail küldése nem sikerült";
pub const TAX_NOT_ON_INVOICE: &str = "Ez az adókulcs nem szerepel a jóváírt számlán";

/// Which taxes a draft may use.
#[derive(Clone, Debug, PartialEq)]
pub enum TaxRule {
    /// Any tax that is active and not deleted.
    Usable,
    /// Only these (a credit note: the taxes of the invoice it credits,
    /// active or not).
    OneOf(Vec<Uuid>),
}

/// How the second date of a draft is found when it is left empty.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SecondDate {
    /// Quote date plus the quote validity of the settings.
    QuoteValidity,
    /// Invoice date plus the customer's payment term, else the settings'.
    PaymentTerm,
    /// The document date itself (the delivery date of an order).
    SameDay,
}

impl<'a, T> BaseService<'a, T>
where
    T: AppStateInterface,
{
    /// Today in the user's time zone.
    pub fn today(&self) -> NaiveDate {
        match self.claims().ok().and_then(|c| c.tz().ok()) {
            Some(tz) => Utc::now().with_timezone(&tz).date_naive(),
            None => Utc::now().date_naive(),
        }
    }

    /// Checks the customer and the taxes and fills in the language and the
    /// second date.
    pub async fn complete_draft(
        &self,
        input: &DocumentInput,
        second: SecondDate,
        tax_rule: TaxRule,
    ) -> AccountingServiceResult<(DocumentDraft, CustomerFacts)> {
        let tenant = self.active_tenant()?;
        let sales = self.module().sales_repo(tenant)?;
        let Some(customer) = sales.customer(input.customer_id).await? else {
            return Err(AccountingServiceError::Fields(
                json!({"customer_id": CUSTOMER_NOT_FOUND}),
            ));
        };
        let mut wanted: Vec<Uuid> = input.lines.iter().map(|l| l.tax_id).collect();
        wanted.sort();
        wanted.dedup();
        let (usable, message) = match tax_rule {
            TaxRule::Usable => (sales.usable_taxes(wanted).await?, TAX_UNUSABLE),
            TaxRule::OneOf(allowed) => (allowed, TAX_NOT_ON_INVOICE),
        };
        let line_errors: Vec<Value> = input
            .lines
            .iter()
            .map(|line| {
                if usable.contains(&line.tax_id) {
                    Value::Null
                } else {
                    json!({"tax_id": message})
                }
            })
            .collect();
        if line_errors.iter().any(|e| !e.is_null()) {
            return Err(AccountingServiceError::Fields(
                json!({"line_errors": line_errors}),
            ));
        }
        let settings = self.module().invoicing_settings_repo(tenant)?.get().await?;
        let language = input
            .language
            .clone()
            .or_else(|| customer.language.clone())
            .unwrap_or_else(|| settings.language.clone());
        let second_date = match input.second_date {
            Some(date) => date,
            None => {
                let days = match second {
                    SecondDate::QuoteValidity => settings.quote_validity_days,
                    SecondDate::PaymentTerm => {
                        customer.payment_days.unwrap_or(settings.payment_days)
                    }
                    SecondDate::SameDay => 0,
                };
                input
                    .date
                    .checked_add_days(Days::new(u64::try_from(days.max(0)).unwrap_or(0)))
                    .unwrap_or(input.date)
            }
        };
        Ok((
            DocumentDraft {
                id: input.id,
                customer_id: input.customer_id,
                date: input.date,
                second_date,
                language,
                notes: input.notes.clone(),
                lines: input.lines.clone(),
                currency: input.currency.clone(),
            },
            customer,
        ))
    }

    /// E-mails a PDF in the document's language. Without mail settings the
    /// message is only logged (dry run) and the user is told it was not sent.
    #[expect(clippy::too_many_arguments)]
    pub async fn send_document(
        &self,
        to: &str,
        fallback_to: Option<&str>,
        language: &str,
        seller: &Value,
        subject_line: impl Fn() -> String,
        pdf_name: &str,
        pdf: Vec<u8>,
    ) -> AccountingServiceResult<()> {
        let to = match to.trim() {
            "" => fallback_to.unwrap_or_default().trim().to_string(),
            to => to.to_string(),
        };
        if to.is_empty() {
            return Err(AccountingServiceError::Fields(json!({"to": REQUIRED})));
        }
        if to.parse::<lettre::Address>().is_err() {
            return Err(AccountingServiceError::Fields(json!({"to": EMAIL_INVALID})));
        }
        let config = self.module().config();
        let mail = i18n::scope(document_lang(language), async {
            message(config, &to, seller, &subject_line(), pdf_name, pdf)
        })
        .await
        .ok_or(AccountingServiceError::Fields(json!({"to": EMAIL_INVALID})))?;
        let enabled = config.mail().mail_enabled();
        match self.module().send(mail).await {
            Ok(_) if enabled => Ok(()),
            Ok(_) => Err(AccountingServiceError::Rule(MAIL_OFF)),
            Err(e) => {
                error!("Sending a sales document failed: {e:?}");
                Err(AccountingServiceError::Rule(MAIL_FAILED))
            }
        }
    }
}
