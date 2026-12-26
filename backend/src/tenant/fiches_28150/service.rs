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
use crate::common::i18n::{Lang, current, tr};
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::fiches_28150::dto::{
    BeneficiaryInput, CustomerQuery, JsonlQuery, YEAR_TOO_EARLY, YearQuery, parse_customer_id,
    parse_year,
};
use crate::tenant::fiches_28150::model::{
    Beneficiary, JsonlFile, Report, ReportContact, ReportDebtor, ReportRow,
};
use crate::tenant::fiches_28150::repository::{ReportData, SaveOutcome};
use crate::tenant::fiches_28150::rules::{
    self, Amounts, CONTACT_EMAIL, FIRST_JSONL_YEAR, Fiche, above_threshold, email_valid,
    enterprise_number, international_phone, mask_national_number,
};
use crate::tenant::purchase_invoices::service::SUPPLIER_NOT_FOUND;
use bigdecimal::{BigDecimal, Zero};
use chrono::Utc;

pub const NOT_A_SUPPLIER: &str = "Fiche 281.50 csak szállítónak készülhet";
pub const PHONE_INVALID: &str = "Hibás telefonszám (pl. +32 470 12 34 56)";
pub const NO_FICHES: &str = "Erre az évre nincs 281.50-es fiche";
pub const FILE_BLOCKED: &str = "A fájl nem készíthető el: előbb javítsa a jelzett hibákat";

pub trait Fiches28150Service {
    fn beneficiary(
        &self,
        query: &CustomerQuery,
    ) -> impl Future<Output = AccountingServiceResult<Beneficiary>> + Send;
    fn save_beneficiary(
        &self,
        input: &BeneficiaryInput,
    ) -> impl Future<Output = AccountingServiceResult<Beneficiary>> + Send;
    /// Checks the 281.50 data before the contact is saved.
    fn check_beneficiary(
        &self,
        input: &BeneficiaryInput,
    ) -> impl Future<Output = AccountingServiceResult<()>> + Send;
    fn report(
        &self,
        query: &YearQuery,
    ) -> impl Future<Output = AccountingServiceResult<Report>> + Send;
    fn jsonl(
        &self,
        query: &JsonlQuery,
    ) -> impl Future<Output = AccountingServiceResult<JsonlFile>> + Send;
}

/// The language of the names in the file: French for a French-speaking
/// user, Dutch otherwise.
pub fn file_language(lang: Lang) -> &'static str {
    if lang == Lang::Fr { "fr" } else { "nl" }
}

fn box_value(amounts: &Amounts, code: &str) -> BigDecimal {
    amounts
        .boxes
        .get(code)
        .cloned()
        .unwrap_or_else(|| BigDecimal::zero().with_scale(2))
}

/// The report of a year and the fiches of the file.
pub fn build(year: i32, data: &ReportData) -> (Report, Vec<Fiche>) {
    let amounts = rules::amounts(year, &data.docs, &data.box_nets, &data.paid);
    let mut problems = Vec::new();
    if year < FIRST_JSONL_YEAR {
        problems.push(tr(YEAR_TOO_EARLY));
    }
    // A year before the rules Obvia has: no fiches, and the report says why.
    if rules::threshold(year).is_none() {
        problems.push(tr(rules::NO_RULES_FOR_YEAR));
    }
    problems.extend(data.debtor.problems());
    let mut rows = Vec::new();
    let mut fiches = Vec::new();
    for beneficiary in &data.beneficiaries {
        let Some(amount) = amounts.get(&beneficiary.customer_id) else {
            continue;
        };
        let total = amount.total();
        let fiche = above_threshold(&total, year);
        let (blocking, mut warnings) = if fiche {
            beneficiary.problems()
        } else {
            (Vec::new(), Vec::new())
        };
        if amount.negative {
            warnings.push(tr(rules::NEGATIVE_YEAR));
        }
        if amount.unallocated {
            warnings.push(tr(rules::UNALLOCATED));
        }
        let sequence = fiche.then(|| fiches.len() + 1);
        let identification = if beneficiary.is_person() {
            beneficiary
                .national_number
                .as_deref()
                .map(mask_national_number)
                .unwrap_or_default()
        } else {
            enterprise_number(beneficiary.vat_number.as_deref())
                .or_else(|| beneficiary.vat_number.clone())
                .unwrap_or_default()
        };
        rows.push(ReportRow {
            customer_id: beneficiary.customer_id,
            name: beneficiary.name.clone(),
            kind: if beneficiary.is_person() {
                "person"
            } else {
                "organisation"
            }
            .into(),
            identification,
            box_2060: box_value(amount, "2060"),
            box_2061: box_value(amount, "2061"),
            box_2062: box_value(amount, "2062"),
            box_2063: box_value(amount, "2063"),
            total: total.with_scale(2),
            excluded: amount.excluded.with_scale(2),
            status: if fiche {
                "fiche"
            } else if total.is_zero() && !amount.excluded.is_zero() {
                // Only invoices with VAT of an EU VAT number.
                "excluded"
            } else {
                "below_threshold"
            }
            .into(),
            sequence,
            problems: blocking,
            warnings,
        });
        if let Some(sequence) = sequence {
            fiches.push(Fiche {
                beneficiary: beneficiary.clone(),
                amounts: amount.clone(),
                sequence,
            });
        }
    }
    let can_download =
        !fiches.is_empty() && problems.is_empty() && rows.iter().all(|r| r.problems.is_empty());
    let debtor = &data.debtor;
    let report = Report {
        year,
        debtor: ReportDebtor {
            name: debtor.name.clone(),
            enterprise_number: enterprise_number(debtor.vat_number.as_deref()),
            address: debtor
                .address
                .as_ref()
                .map(rules::FicheAddress::text)
                .unwrap_or_default(),
            problems: debtor.problems(),
        },
        contact: ReportContact {
            first_name: data.contact.first_name.clone(),
            last_name: data.contact.last_name.clone(),
            email: data.contact.email.clone(),
            phone: data.contact.phone.clone(),
        },
        fiche_count: fiches.len(),
        rows,
        problems,
        can_download,
    };
    (report, fiches)
}

impl<'a, T> Fiches28150Service for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn beneficiary(&self, query: &CustomerQuery) -> AccountingServiceResult<Beneficiary> {
        let tenant = self.active_tenant()?;
        let customer_id = parse_customer_id(query).map_err(AccountingServiceError::Fields)?;
        self.module()
            .fiches_28150_repo(tenant)?
            .beneficiary(customer_id, query.full())
            .await?
            .ok_or(AccountingServiceError::Rule(SUPPLIER_NOT_FOUND))
    }

    async fn save_beneficiary(
        &self,
        input: &BeneficiaryInput,
    ) -> AccountingServiceResult<Beneficiary> {
        let tenant = self.active_tenant()?;
        let user_id = self.claims()?.sub();
        let (customer_id, data) = input
            .check(Utc::now().date_naive())
            .map_err(AccountingServiceError::Fields)?;
        match self
            .module()
            .fiches_28150_repo(tenant)?
            .save_beneficiary(customer_id, data, user_id)
            .await?
        {
            SaveOutcome::Saved(beneficiary) => Ok(*beneficiary),
            SaveOutcome::NotFound => Err(AccountingServiceError::Rule(SUPPLIER_NOT_FOUND)),
            SaveOutcome::NotSupplier => Err(AccountingServiceError::Rule(NOT_A_SUPPLIER)),
        }
    }

    async fn check_beneficiary(&self, input: &BeneficiaryInput) -> AccountingServiceResult<()> {
        self.active_tenant()?;
        input
            .check_fields(Utc::now().date_naive())
            .map_err(AccountingServiceError::Fields)
    }

    async fn report(&self, query: &YearQuery) -> AccountingServiceResult<Report> {
        let tenant = self.active_tenant()?;
        let user_id = self.claims()?.sub();
        let year = parse_year(&query.year).map_err(AccountingServiceError::Fields)?;
        let data = self
            .module()
            .fiches_28150_repo(tenant)?
            .report_data(year, user_id)
            .await?;
        Ok(build(year, &data).0)
    }

    async fn jsonl(&self, query: &JsonlQuery) -> AccountingServiceResult<JsonlFile> {
        let tenant = self.active_tenant()?;
        let user_id = self.claims()?.sub();
        let year = parse_year(&query.year).map_err(AccountingServiceError::Fields)?;
        let mut data = self
            .module()
            .fiches_28150_repo(tenant)?
            .report_data(year, user_id)
            .await?;
        if !query.email.trim().is_empty() {
            data.contact.email = query.email.trim().to_string();
        }
        if !query.phone.trim().is_empty() {
            data.contact.phone = query.phone.trim().to_string();
        }
        let mut fields = serde_json::Map::new();
        if !email_valid(&data.contact.email) {
            fields.insert("email".into(), CONTACT_EMAIL.into());
        }
        if !data.contact.phone.trim().is_empty()
            && international_phone(&data.contact.phone).is_none()
        {
            fields.insert("phone".into(), PHONE_INVALID.into());
        }
        if !fields.is_empty() {
            return Err(AccountingServiceError::Fields(fields.into()));
        }
        data.contact.language = file_language(current()).into();
        let (report, fiches) = build(year, &data);
        if !report.problems.is_empty() {
            return Err(AccountingServiceError::Messages(report.problems));
        }
        if fiches.is_empty() {
            return Err(AccountingServiceError::Rule(NO_FICHES));
        }
        if !report.can_download {
            return Err(AccountingServiceError::Rule(FILE_BLOCKED));
        }
        Ok(JsonlFile {
            file_name: format!("fiches-28150-{year}.jsonl"),
            content: rules::jsonl(year, &data.contact, &data.debtor, &fiches)
                .map_err(AccountingServiceError::Rule)?,
        })
    }
}
