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

//! The audit file of a fiscal year or a period of it, for the owner or
//! the accountant of the company only.

use crate::common::AppStateInterface;
use crate::common::service::BaseService;
use crate::countries::company_pack;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::annual_accounts::model::Download;
use crate::tenant::annual_accounts::service::YEAR_NOT_FOUND;
use crate::tenant::audit_file::repository::{XafOutcome, XafRequest};
use crate::tenant::audit_file::xaf::write;
use crate::tenant::vat_listings::service::PERIOD_INVALID;
use crate::tenant::vat_returns::dto::{ID_INVALID, parse_date};
use chrono::{NaiveDate, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

/// The report key of the audit file in the packs.
pub const REPORT: &str = "xaf";
pub const OWNER_OR_ACCOUNTANT: &str = "Ezt csak a cég tulajdonosa vagy könyvelője teheti meg";
pub const PERIOD_OUTSIDE: &str = "Az időszak nem esik az üzleti évbe";
pub const NO_RESULT_ACCOUNT: &str = "A korábbi évek eredményéhez nincs számla: állítsa be az eredménytartalék (áthozott eredmény) számláját (Beállítások / Számlázás)";

/// `?fiscal_year_id=&period_start=&period_end=`; without a period the
/// whole fiscal year.
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct XafQuery {
    #[serde(default)]
    pub fiscal_year_id: String,
    #[serde(default)]
    pub period_start: String,
    #[serde(default)]
    pub period_end: String,
}

/// The fiscal year and the optional start and end of the period.
pub fn parse_query(
    query: &XafQuery,
) -> AccountingServiceResult<(Uuid, Option<NaiveDate>, Option<NaiveDate>)> {
    let mut fields = serde_json::Map::new();
    let id = Uuid::parse_str(query.fiscal_year_id.trim())
        .map_err(|_| fields.insert("fiscal_year_id".into(), ID_INVALID.into()))
        .ok();
    let mut date = |name: &str, text: &str| match text.trim() {
        "" => None,
        t => parse_date(t)
            .map_err(|e| fields.insert(name.into(), e.into()))
            .ok(),
    };
    let start = date("period_start", &query.period_start);
    let end = date("period_end", &query.period_end);
    if let (Some(start), Some(end)) = (start, end)
        && end < start
    {
        fields.insert("period_end".into(), PERIOD_INVALID.into());
    }
    match id {
        Some(id) if fields.is_empty() => Ok((id, start, end)),
        _ => Err(AccountingServiceError::Fields(fields.into())),
    }
}

/// Only the owner or the accountant of the company (`user_tenants.role`)
/// may take the whole books with them.
async fn require_owner_or_accountant<A: AppStateInterface + ?Sized>(
    app_state: &A,
    user: Uuid,
    tenant_id: Uuid,
) -> AccountingServiceResult<()> {
    let role = app_state.tenants_repo().user_role(user, tenant_id).await?;
    match role.as_deref() {
        Some("owner" | "accountant") => Ok(()),
        _ => Err(AccountingServiceError::Forbidden(OWNER_OR_ACCOUNTANT)),
    }
}

/// "RGS 3.9" → "3.9".
fn rgs_version(scheme: Option<&str>) -> Option<String> {
    scheme
        .filter(|s| s.starts_with("RGS"))
        .map(|s| s.trim_start_matches("RGS").trim().to_string())
}

pub trait AuditFileService {
    fn xaf(
        &self,
        query: &XafQuery,
    ) -> impl Future<Output = AccountingServiceResult<Download>> + Send;
}

impl<'a, T> AuditFileService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn xaf(&self, query: &XafQuery) -> AccountingServiceResult<Download> {
        let tenant = self.active_tenant()?;
        let (fiscal_year_id, from, to) = parse_query(query)?;
        require_owner_or_accountant(self.module(), self.claims()?.sub(), tenant).await?;
        let pack = company_pack(self.module(), tenant).await?;
        let request = XafRequest {
            fiscal_year_id,
            from,
            to,
            country: pack.country().to_uppercase(),
            currency: pack
                .setup()
                .map_or_else(|| "EUR".to_string(), |s| s.currency.clone()),
            rgs_version: rgs_version(pack.account_reference_scheme()),
            software_version: env!("CARGO_PKG_VERSION").to_string(),
            created: Utc::now().date_naive(),
        };
        match self
            .module()
            .audit_file_repo(tenant)?
            .audit_file(request)
            .await?
        {
            XafOutcome::File(file) => {
                let name = match (from, to) {
                    (None, None) => format!("auditfile-{}.xaf", file.fiscal_year),
                    _ => format!(
                        "auditfile-{}-{}.xaf",
                        from.unwrap_or(file.start),
                        to.unwrap_or(file.end)
                    ),
                };
                Ok(Download {
                    file_name: name,
                    content_type: "application/xml",
                    content: write(&file).into_bytes(),
                })
            }
            XafOutcome::YearNotFound => Err(AccountingServiceError::Fields(
                json!({"fiscal_year_id": YEAR_NOT_FOUND}),
            )),
            XafOutcome::PeriodOutside => Err(AccountingServiceError::Fields(
                json!({"period_start": PERIOD_OUTSIDE}),
            )),
            XafOutcome::NoResultAccount => Err(AccountingServiceError::Rule(NO_RESULT_ACCOUNT)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(id: &str, start: &str, end: &str) -> XafQuery {
        XafQuery {
            fiscal_year_id: id.into(),
            period_start: start.into(),
            period_end: end.into(),
        }
    }

    #[test]
    fn test_parse_query() {
        let id = Uuid::now_v7().to_string();
        assert!(matches!(
            parse_query(&query(&id, "", "")),
            Ok((_, None, None))
        ));
        let (_, start, end) = parse_query(&query(&id, "2027-01-01", "2027-03-31")).unwrap();
        assert_eq!(start, NaiveDate::from_ymd_opt(2027, 1, 1));
        assert_eq!(end, NaiveDate::from_ymd_opt(2027, 3, 31));
        let Err(AccountingServiceError::Fields(fields)) =
            parse_query(&query("x", "2027-13-01", ""))
        else {
            panic!("fields expected");
        };
        assert_eq!(fields["fiscal_year_id"], ID_INVALID);
        assert!(fields["period_start"].is_string());
        let Err(AccountingServiceError::Fields(fields)) =
            parse_query(&query(&id, "2027-03-01", "2027-02-01"))
        else {
            panic!("fields expected");
        };
        assert_eq!(fields["period_end"], PERIOD_INVALID);
    }

    #[test]
    fn test_rgs_version() {
        assert_eq!(rgs_version(Some("RGS 3.9")).as_deref(), Some("3.9"));
        assert_eq!(rgs_version(Some("PCMN")), None);
        assert_eq!(rgs_version(None), None);
    }
}
