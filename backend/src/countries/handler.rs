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

//! Country data for the screens.

use crate::common::AppStateInterface;
use crate::common::extractors::ClientContext;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::countries::address::AddressFormat;
use crate::countries::be::LegalMention;
use crate::countries::dated::Source;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError;
use crate::tenant::sales::handler::respond;
use crate::tenant::vat_returns::dto::DATE_INVALID;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use tracing::instrument;

/// `?country=BE&date=YYYY-MM-DD` (date default: today).
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct LegalMentionsQuery {
    /// ISO code of the country, e.g. BE.
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub date: String,
}

/// A legal mention with where it comes from.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct LegalMentionView {
    #[serde(flatten)]
    pub mention: LegalMention,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub law: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct LegalMentions {
    pub country: String,
    pub date: NaiveDate,
    pub legal_mentions: Vec<LegalMentionView>,
}

/// The legal mentions of `country` on `date`; none for a country without
/// a pack.
pub fn legal_mentions(country: &str, date: NaiveDate) -> LegalMentions {
    let pack = crate::countries::pack(&country.trim().to_uppercase());
    LegalMentions {
        country: country.trim().to_uppercase(),
        date,
        legal_mentions: pack
            .legal_mentions(date)
            .into_iter()
            .map(|d| {
                let Source { law, url, .. } = d.source.clone();
                LegalMentionView {
                    mention: d.value.clone(),
                    valid_from: d.valid_from,
                    valid_to: d.valid_to,
                    law,
                    url,
                }
            })
            .collect(),
    }
}

#[utoipa::path(
    get, path = "/api/countries/legal_mentions", tag = "Accounting",
    summary = "Legal mentions per VAT category of a country",
    params(LegalMentionsQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The mentions valid on the date", body = LegalMentions),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid date")
    )
)]
#[instrument(name = "obvia::countries::handler::legal_mentions", skip(app_state))]
pub async fn get_legal_mentions<A: AppStateInterface>(
    AuthenticatedUser(_claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<LegalMentionsQuery>,
) -> HandlerResult {
    let date = map_handler_err(parse_date(&query.date), app_state.clone()).await?;
    respond(
        app_state,
        StatusCode::OK,
        legal_mentions(&query.country, date),
    )
    .await
}

/// Where a country without a pack is explained (how to add a country).
pub const HOW_TO_ADD_A_COUNTRY: &str =
    "https://github.com/albertdh108/obvia/blob/main/countries/README.md";

/// A country folder of `countries/`.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct CountryView {
    /// ISO 3166-1 alpha-2.
    pub country: String,
    /// English name.
    pub name: String,
    /// Complete enough to run a company.
    pub complete: bool,
    /// Can be chosen as the company's country (complete, with code).
    pub selectable: bool,
    /// The pack's address format; `null`: the international one.
    pub address_format: Option<AddressFormat>,
    /// The pack's national VAT categories; `null`: the European ones.
    pub tax_categories: Option<Vec<crate::countries::NationalTaxCategory>>,
    /// What onboarding installs and asks; `null` when it cannot be chosen.
    pub setup: Option<crate::countries::setup::Setup>,
}

/// The country data the screens need.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Countries {
    /// Every country with a folder; any other country has no pack.
    pub countries: Vec<CountryView>,
    /// The format of an address in a country without a pack.
    pub international_address_format: AddressFormat,
    /// ISO codes of the EU member states on `date` (Greece as GR).
    pub eu_member_states: Vec<String>,
    pub date: NaiveDate,
    /// How to add a country, for the message on a country without a pack.
    pub how_to_add_a_country: String,
}

/// The countries and their packs on `date`.
pub fn countries(date: NaiveDate) -> Countries {
    Countries {
        countries: crate::countries::infos()
            .iter()
            .map(|info| {
                let pack = crate::countries::pack(&info.country);
                let has_pack = pack.country() == info.country;
                CountryView {
                    country: info.country.clone(),
                    name: info.name.clone(),
                    complete: info.complete,
                    selectable: has_pack && pack.selectable(),
                    address_format: if has_pack {
                        pack.address_format().cloned()
                    } else {
                        None
                    },
                    tax_categories: pack.tax_categories().map(<[_]>::to_vec),
                    setup: if has_pack {
                        pack.setup().cloned()
                    } else {
                        None
                    },
                }
            })
            .collect(),
        international_address_format: crate::countries::address::INTERNATIONAL.clone(),
        eu_member_states: crate::countries::eu::member_states(date)
            .map(|(code, _)| code.to_string())
            .collect(),
        date,
        how_to_add_a_country: HOW_TO_ADD_A_COUNTRY.to_string(),
    }
}

/// `?date=YYYY-MM-DD` (default: today).
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct DateQuery {
    #[serde(default)]
    pub date: String,
}

fn parse_date(text: &str) -> Result<NaiveDate, AccountingServiceError> {
    if text.trim().is_empty() {
        Ok(crate::countries::eu::today())
    } else {
        text.trim()
            .parse::<NaiveDate>()
            .map_err(|_| AccountingServiceError::Fields(json!({ "date": DATE_INVALID })))
    }
}

#[utoipa::path(
    get, path = "/api/countries", tag = "Accounting",
    summary = "The countries with a pack, their status and address formats",
    params(DateQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The countries", body = Countries),
        (status = 401, description = "Authentication required"),
        (status = 422, description = "Invalid date")
    )
)]
#[instrument(name = "obvia::countries::handler::list", skip(app_state))]
pub async fn get_countries<A: AppStateInterface>(
    AuthenticatedUser(_claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<DateQuery>,
) -> HandlerResult {
    let date = map_handler_err(parse_date(&query.date), app_state.clone()).await?;
    respond(app_state, StatusCode::OK, countries(date)).await
}

/// What the company's pack offers, for the menu and the screens.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct CompanyPack {
    /// ISO code of the company's country; `null` when unknown.
    pub country: Option<String>,
    /// ISO code of the pack; empty for the legacy pack.
    pub pack: String,
    /// Keys of the reports, as the routes (`vat_returns`, `fiches_28150`...).
    pub reports: Vec<String>,
    /// The reports Obvia has for other countries but not for this one: the
    /// screens say they are not available here instead of showing another
    /// country's forms.
    pub unavailable_reports: Vec<String>,
    /// The company's country is not known: it works as before the packs
    /// (the legacy pack) until the owner chooses it.
    pub legacy: bool,
    /// Days after the end of a VAT return period by which it is due;
    /// `null`: the pack has no such rule.
    pub vat_return_due_days: Option<u32>,
    pub bank_formats: Vec<String>,
    pub chart_templates: Vec<String>,
    /// The scheme of the reference code on accounts; `null`: none.
    pub account_reference_scheme: Option<String>,
    /// The default currency of new records; `null`: none (legacy pack).
    pub currency: Option<String>,
    /// The languages a company of the country can choose.
    pub languages: Vec<String>,
}

/// The pack of a company in `country` (`confirmed`: see
/// [`crate::countries::pack_of`]).
pub fn company_pack_view(country: Option<String>, confirmed: bool) -> CompanyPack {
    let pack = crate::countries::pack_of(country.as_deref(), confirmed);
    let owned = |list: &[&str]| list.iter().map(|s| (*s).to_string()).collect();
    CompanyPack {
        country,
        pack: pack.country().to_string(),
        reports: owned(pack.reports()),
        unavailable_reports: crate::countries::REPORTS
            .iter()
            .filter(|r| !pack.reports().contains(r))
            .map(|r| (*r).to_string())
            .collect(),
        legacy: crate::countries::is_legacy(pack),
        vat_return_due_days: pack.vat_return_due_days(),
        bank_formats: owned(pack.bank_formats()),
        chart_templates: owned(pack.chart_templates()),
        account_reference_scheme: pack.account_reference_scheme().map(str::to_string),
        currency: pack.setup().map(|s| s.currency.clone()),
        languages: pack
            .setup()
            .map(|s| s.languages.clone())
            .unwrap_or_default(),
    }
}

#[utoipa::path(
    get, path = "/api/countries/company", tag = "Accounting",
    summary = "The country pack of the active company: its reports and formats",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The company's pack", body = CompanyPack),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::countries::handler::company", skip_all)]
pub async fn get_company<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let country = async {
        let tenant_id = claims
            .active_tenant()
            .ok_or(AccountingServiceError::Unauthorized)?;
        Ok::<_, AccountingServiceError>(
            crate::countries::company_country_state(&*app_state, tenant_id).await?,
        )
    }
    .await;
    let (country, confirmed) = map_handler_err(country, app_state.clone()).await?;
    respond(
        app_state,
        StatusCode::OK,
        company_pack_view(country, confirmed),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn belgian_mentions_with_their_source() {
        let date = "2027-01-15".parse().unwrap();
        let found = legal_mentions(" be ", date);
        assert_eq!(found.country, "BE");
        assert_eq!(found.legal_mentions.len(), 5);
        let k = found
            .legal_mentions
            .iter()
            .find(|m| m.mention.category == "K")
            .unwrap();
        assert_eq!(
            k.mention.text["nl"],
            "Vrijgestelde intracommunautaire levering – art. 39bis W.btw"
        );
        assert!(k.law.contains("39bis"));
        let json = serde_json::to_value(&found).unwrap();
        assert_eq!(json["legal_mentions"][0]["category"], "AE");
        assert!(json["legal_mentions"][0]["text"]["fr"].is_string());
    }

    #[tokio::test]
    async fn the_company_pack_through_the_api() {
        use crate::common::config::tests::test_app_config_builder;
        use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
        use crate::common::tests::MockAppState;
        use crate::countries::repository::tests::with_country;
        use axum::Router;
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;

        let mut state = MockAppState::new();
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        with_country(&mut state, Some("HU"));
        let app = Router::new().nest("/api", crate::countries::routes::routes(Arc::new(state)));
        let token = generate_valid_jwt(None, Some(uuid::Uuid::now_v7()));
        let response = app
            .oneshot(
                Request::builder()
                    .header("Authorization", format!("Bearer {token}"))
                    .uri("/api/countries/company")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = extract_json_response(response).await;
        assert_eq!(body["data"]["country"], "HU");
        assert_eq!(body["data"]["reports"], json!([]));
    }

    #[tokio::test]
    async fn the_countries_through_the_api() {
        use crate::common::config::tests::test_app_config_builder;
        use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
        use crate::common::tests::MockAppState;
        use axum::Router;
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;

        let mut state = MockAppState::new();
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        let app = Router::new().nest("/api", crate::countries::routes::routes(Arc::new(state)));
        let token = generate_valid_jwt(None, Some(uuid::Uuid::now_v7()));
        let response = app
            .oneshot(
                Request::builder()
                    .header("Authorization", format!("Bearer {token}"))
                    .uri("/api/countries?date=2027-01-15")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = extract_json_response(response).await;
        let data = &body["data"];
        let be = data["countries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["country"] == "BE")
            .unwrap();
        assert_eq!(be["selectable"], true);
        assert_eq!(be["address_format"]["line_style"], "street_first");
        assert!(be["tax_categories"].is_null());
        assert_eq!(be["setup"]["identifiers"], json!(["vat_number", "iban"]));
        assert_eq!(be["setup"]["chart_template"], "be_mar");
        // A pack that is not complete (on its own branch `land-<cc>`) is
        // listed, cannot be chosen, and has no address format or setup yet.
        let listed: Vec<&str> = data["countries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["country"].as_str().unwrap())
            .collect();
        for folder in crate::countries::unfinished_pack_folders() {
            let code = folder.to_uppercase();
            assert!(listed.contains(&code.as_str()), "{code}");
            let pack = data["countries"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["country"] == code.as_str())
                .unwrap();
            assert_eq!(pack["selectable"], false);
            assert!(pack["address_format"].is_null());
            assert!(pack["setup"].is_null());
        }
        assert_eq!(
            data["international_address_format"]["types"],
            json!(["full_address"])
        );
        assert!(
            data["how_to_add_a_country"]
                .as_str()
                .unwrap()
                .ends_with("countries/README.md")
        );
    }

    #[test]
    fn the_eu_list_follows_the_date() {
        let on = |d: &str| countries(d.parse().unwrap()).eu_member_states;
        let now = on("2027-01-15");
        assert_eq!(now.len(), 27);
        assert!(now.contains(&"GR".to_string()) && !now.contains(&"GB".to_string()));
        assert!(on("2019-06-01").contains(&"GB".to_string()));
        let hu = countries("2027-01-15".parse().unwrap())
            .countries
            .into_iter()
            .find(|c| c.country == "HU")
            .unwrap();
        assert!(hu.selectable);
        assert_eq!(
            hu.address_format.unwrap().line_style,
            crate::countries::address::LineStyle::Hungarian
        );
        assert_eq!(hu.tax_categories.unwrap()[0].code, "AK");
    }

    #[test]
    fn company_pack_per_country() {
        let be = company_pack_view(Some("BE".into()), true);
        assert_eq!(be.pack, "BE");
        assert_eq!(be.reports.len(), 4);
        assert_eq!(be.vat_return_due_days, Some(20));
        assert_eq!(be.bank_formats, ["coda"]);
        assert_eq!(be.chart_templates, ["be_mar"]);
        assert_eq!(be.account_reference_scheme, None);
        assert_eq!(be.currency.as_deref(), Some("EUR"));
        assert_eq!(be.languages, ["nl", "fr"]);
        let hu = company_pack_view(Some("HU".into()), true);
        assert!(hu.reports.is_empty() && hu.bank_formats.is_empty());
        assert_eq!(hu.vat_return_due_days, None);
        assert!(hu.chart_templates.is_empty());
        assert_eq!(hu.currency.as_deref(), Some("HUF"));
        assert!(be.unavailable_reports.is_empty() && !be.legacy);
        assert_eq!(hu.unavailable_reports, crate::countries::REPORTS);
        assert!(!hu.legacy);
        // Unknown country: no reports, but CODA and the Belgian chart as
        // before the packs.
        let legacy = company_pack_view(None, false);
        assert_eq!(legacy.pack, "");
        assert!(legacy.reports.is_empty() && legacy.legacy);
        assert_eq!(legacy.bank_formats, ["coda"]);
        // A derived country without a pack, not yet confirmed: legacy.
        let derived = company_pack_view(Some("NL".to_string()), false);
        assert!(derived.legacy && derived.bank_formats == ["coda"]);
        // A confirmed country without a pack (issue #7): nothing Belgian,
        // and the screens are told what is not available.
        let nl = company_pack_view(Some("NL".to_string()), true);
        assert_eq!(nl.pack, "");
        assert!(!nl.legacy);
        assert!(nl.reports.is_empty() && nl.bank_formats.is_empty());
        assert!(nl.chart_templates.is_empty());
        assert_eq!(nl.unavailable_reports, crate::countries::REPORTS);
    }

    #[test]
    fn no_mentions_without_a_pack_or_before_they_apply() {
        let date: NaiveDate = "2027-01-15".parse().unwrap();
        assert!(legal_mentions("HU", date).legal_mentions.is_empty());
        assert!(legal_mentions("NL", date).legal_mentions.is_empty());
        let before = "2009-12-31".parse().unwrap();
        assert!(legal_mentions("BE", before).legal_mentions.is_empty());
    }
}
