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
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::annual_accounts::model::Download;
use crate::tenant::vat_listings::icp::{IcpOutcome, IcpView, NO_ROWS, print_icp};
use crate::tenant::vat_listings::model::{ClientListingRow, IntraListingRow};
use crate::tenant::vat_returns::dto::{YEAR_INVALID, parse_date};
use crate::tenant::vat_returns::model::XmlFile;
use crate::tenant::vat_returns::service::{NO_PACK, xml_result};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::json;

pub const PERIOD_INVALID: &str = "Az időszak vége nem lehet korábbi a kezdeténél";

/// `?year=`
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct YearQuery {
    #[serde(default)]
    pub year: String,
}

/// `?period_start=&period_end=`
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct PeriodQuery {
    #[serde(default)]
    pub period_start: String,
    #[serde(default)]
    pub period_end: String,
}

fn year(query: &YearQuery) -> AccountingServiceResult<i32> {
    match query.year.trim().parse::<i32>() {
        Ok(year) if (2000..=9999).contains(&year) => Ok(year),
        _ => Err(AccountingServiceError::Fields(
            json!({"year": YEAR_INVALID}),
        )),
    }
}

fn period(query: &PeriodQuery) -> AccountingServiceResult<(NaiveDate, NaiveDate)> {
    let start = parse_date(&query.period_start);
    let end = parse_date(&query.period_end);
    match (start, end) {
        (Ok(start), Ok(end)) if end >= start => Ok((start, end)),
        (Ok(_), Ok(_)) => Err(AccountingServiceError::Fields(
            json!({"period_end": PERIOD_INVALID}),
        )),
        (start, end) => {
            let mut fields = serde_json::Map::new();
            if let Err(e) = start {
                fields.insert("period_start".into(), e.into());
            }
            if let Err(e) = end {
                fields.insert("period_end".into(), e.into());
            }
            Err(AccountingServiceError::Fields(fields.into()))
        }
    }
}

pub trait VatListingsService {
    fn clients(
        &self,
        query: &YearQuery,
    ) -> impl Future<Output = AccountingServiceResult<Vec<ClientListingRow>>> + Send;
    fn clients_xml(
        &self,
        query: &YearQuery,
    ) -> impl Future<Output = AccountingServiceResult<XmlFile>> + Send;
    fn intra(
        &self,
        query: &PeriodQuery,
    ) -> impl Future<Output = AccountingServiceResult<Vec<IntraListingRow>>> + Send;
    fn intra_xml(
        &self,
        query: &PeriodQuery,
    ) -> impl Future<Output = AccountingServiceResult<XmlFile>> + Send;
    fn icp(
        &self,
        query: &PeriodQuery,
    ) -> impl Future<Output = AccountingServiceResult<IcpView>> + Send;
    fn icp_pdf(
        &self,
        query: &PeriodQuery,
    ) -> impl Future<Output = AccountingServiceResult<Download>> + Send;
}

impl<'a, T> VatListingsService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn clients(&self, query: &YearQuery) -> AccountingServiceResult<Vec<ClientListingRow>> {
        let tenant = self.active_tenant()?;
        let year = year(query)?;
        self.module()
            .vat_listings_repo(tenant)?
            .clients(year)
            .await?
            .ok_or(AccountingServiceError::Rule(NO_PACK))
    }

    async fn clients_xml(&self, query: &YearQuery) -> AccountingServiceResult<XmlFile> {
        let tenant = self.active_tenant()?;
        let year = year(query)?;
        xml_result(
            self.module()
                .vat_listings_repo(tenant)?
                .clients_xml(year)
                .await?,
        )
    }

    async fn intra(&self, query: &PeriodQuery) -> AccountingServiceResult<Vec<IntraListingRow>> {
        let tenant = self.active_tenant()?;
        let (start, end) = period(query)?;
        self.module()
            .vat_listings_repo(tenant)?
            .intra(start, end)
            .await?
            .ok_or(AccountingServiceError::Rule(NO_PACK))
    }

    async fn intra_xml(&self, query: &PeriodQuery) -> AccountingServiceResult<XmlFile> {
        let tenant = self.active_tenant()?;
        let (start, end) = period(query)?;
        xml_result(
            self.module()
                .vat_listings_repo(tenant)?
                .intra_xml(start, end)
                .await?,
        )
    }

    async fn icp(&self, query: &PeriodQuery) -> AccountingServiceResult<IcpView> {
        let tenant = self.active_tenant()?;
        let (start, end) = period(query)?;
        match self
            .module()
            .vat_listings_repo(tenant)?
            .icp(start, end)
            .await?
        {
            IcpOutcome::View(view) => Ok(view),
            IcpOutcome::Refused(message) => Err(AccountingServiceError::Rule(message)),
        }
    }

    async fn icp_pdf(&self, query: &PeriodQuery) -> AccountingServiceResult<Download> {
        use crate::common::pdf::{PdfGenerator, PdfTemplates};
        let view = self.icp(query).await?;
        if view.rows.is_empty() {
            return Err(AccountingServiceError::Rule(NO_ROWS));
        }
        let tenant = self.active_tenant()?;
        let owner = self.module().owner_profile_repo(tenant)?.get_full().await?;
        let document = print_icp(
            &view,
            &owner.name,
            owner.vat_number.as_deref().unwrap_or_default(),
            crate::common::i18n::current(),
        );
        let content = PdfGenerator::gen_pdf_temporary(&PdfTemplates::IcpView, document)
            .map_err(|e| AccountingServiceError::Internal(e.to_string()))?;
        Ok(Download {
            file_name: format!("opgaaf-icp-{}.pdf", view.period_start.format("%Y-%m-%d")),
            content_type: "application/pdf",
            content,
        })
    }
}
