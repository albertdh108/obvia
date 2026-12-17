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

//! The KvK filing of a fiscal year: the view and the PDF.

use crate::common::AppStateInterface;
use crate::common::i18n::{Lang, current};
use crate::common::service::BaseService;
use crate::countries::nl::{balance_sheet, size_class};
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::annual_accounts::dto::{MODEL_INVALID, WHOLE_NUMBER};
use crate::tenant::annual_accounts::model::Download;
use crate::tenant::annual_accounts::service::YEAR_NOT_FOUND;
use crate::tenant::kvk_filing::print::print;
use crate::tenant::kvk_filing::repository::KvkBooks;
use crate::tenant::kvk_filing::view::{Choices, KvkFilingView, Rules, build};
use crate::tenant::vat_returns::dto::ID_INVALID;
use chrono::Months;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

/// The report key of the KvK filing in the packs.
pub const REPORT: &str = "kvk_filing";
pub const NO_LAYOUT: &str = "Erre az üzleti évre nincs mérlegséma";

/// `?fiscal_year_id=&model=&employees=&previous_employees=`
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct KvkQuery {
    #[serde(default)]
    pub fiscal_year_id: String,
    /// "micro" or "small"; empty: by the size class.
    #[serde(default)]
    pub model: String,
    /// The average number of employees in the year.
    #[serde(default)]
    pub employees: String,
    /// The same for the previous year.
    #[serde(default)]
    pub previous_employees: String,
}

pub fn parse_query(query: &KvkQuery) -> AccountingServiceResult<(Uuid, Choices)> {
    let mut fields = serde_json::Map::new();
    let id = Uuid::parse_str(query.fiscal_year_id.trim())
        .map_err(|_| fields.insert("fiscal_year_id".into(), ID_INVALID.into()))
        .ok();
    let model = match query.model.trim() {
        "" => None,
        m @ ("micro" | "small") => Some(m.to_string()),
        _ => {
            fields.insert("model".into(), MODEL_INVALID.into());
            None
        }
    };
    let mut number = |name: &str, text: &str| match text.trim() {
        "" => None,
        t => t
            .parse::<u32>()
            .map_err(|_| fields.insert(name.into(), WHOLE_NUMBER.into()))
            .ok(),
    };
    let employees = number("employees", &query.employees);
    let previous_employees = number("previous_employees", &query.previous_employees);
    match id {
        Some(id) if fields.is_empty() => Ok((
            id,
            Choices {
                model,
                employees,
                previous_employees,
            },
        )),
        _ => Err(AccountingServiceError::Fields(fields.into())),
    }
}

/// The view of the books by the layout and the size classes of the pack
/// for the fiscal year.
pub fn view_of(
    books: &KvkBooks,
    choices: &Choices,
    lang: Lang,
) -> AccountingServiceResult<KvkFilingView> {
    let start = books.year.start_date;
    let previous_start = books
        .previous_year
        .as_ref()
        .map_or(start - Months::new(12), |p| p.start_date);
    let limits = |on| Some((size_class("micro", on)?, size_class("small", on)?));
    let (Some((layout, version)), Some(now), Some(before)) =
        (balance_sheet(start), limits(start), limits(previous_start))
    else {
        return Err(AccountingServiceError::Rule(NO_LAYOUT));
    };
    let mut sources = vec![now.0.source.clone(), now.1.source.clone()];
    for source in [&before.0.source, &before.1.source] {
        if !sources.contains(source) {
            sources.push(source.clone());
        }
    }
    let rules = Rules {
        layout,
        source: &version.source,
        limits: (&now.0.value, &now.1.value),
        previous_limits: (&before.0.value, &before.1.value),
        sources,
    };
    Ok(build(books, &rules, choices, lang))
}

pub trait KvkFilingService {
    fn view(
        &self,
        query: &KvkQuery,
    ) -> impl Future<Output = AccountingServiceResult<KvkFilingView>> + Send;
    fn pdf(
        &self,
        query: &KvkQuery,
    ) -> impl Future<Output = AccountingServiceResult<Download>> + Send;
}

impl<'a, T> KvkFilingService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn view(&self, query: &KvkQuery) -> AccountingServiceResult<KvkFilingView> {
        let tenant = self.active_tenant()?;
        let (id, choices) = parse_query(query)?;
        let Some(books) = self.module().kvk_filing_repo(tenant)?.books(id).await? else {
            return Err(AccountingServiceError::Fields(
                json!({"fiscal_year_id": YEAR_NOT_FOUND}),
            ));
        };
        view_of(&books, &choices, current())
    }

    async fn pdf(&self, query: &KvkQuery) -> AccountingServiceResult<Download> {
        use crate::common::pdf::{PdfGenerator, PdfTemplates};
        let view = self.view(query).await?;
        let document = print(&view, current());
        let content = PdfGenerator::gen_pdf_temporary(&PdfTemplates::KvkFilingView, document)
            .map_err(|e| AccountingServiceError::Internal(e.to_string()))?;
        Ok(Download {
            file_name: format!("kvk-balans-{}-{}.pdf", view.fiscal_year, view.model),
            content_type: "application/pdf",
            content,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(id: &str, model: &str, employees: &str) -> KvkQuery {
        KvkQuery {
            fiscal_year_id: id.into(),
            model: model.into(),
            employees: employees.into(),
            previous_employees: String::new(),
        }
    }

    #[test]
    fn test_parse_query() {
        let id = Uuid::now_v7().to_string();
        let (_, choices) = parse_query(&query(&id, "small", "3")).unwrap();
        assert_eq!(choices.model.as_deref(), Some("small"));
        assert_eq!(choices.employees, Some(3));
        assert_eq!(choices.previous_employees, None);
        let Err(AccountingServiceError::Fields(fields)) = parse_query(&query("x", "large", "-1"))
        else {
            panic!("fields expected");
        };
        assert_eq!(fields["fiscal_year_id"], ID_INVALID);
        assert_eq!(fields["model"], MODEL_INVALID);
        assert_eq!(fields["employees"], WHOLE_NUMBER);
    }

    #[test]
    fn test_dated_rules_of_the_pack() {
        let on = |d: &str| d.parse().unwrap();
        assert!(balance_sheet(on("2027-01-01")).is_some());
        assert!(balance_sheet(on("2015-01-01")).is_none());
        let micro = size_class("micro", on("2024-01-01")).unwrap();
        assert_eq!(micro.value.assets.to_string(), "450000");
        let micro = size_class("micro", on("2023-07-01")).unwrap();
        assert_eq!(micro.value.turnover.to_string(), "700000");
        let small = size_class("small", on("2027-01-01")).unwrap();
        assert_eq!(small.value.employees_below, 50);
        assert_eq!(
            size_class("small", on("2023-01-01"))
                .unwrap()
                .value
                .assets
                .to_string(),
            "6000000"
        );
    }
}
