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
use crate::common::extractors::ValidJson;
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::countries::address::AddressFormat;
use crate::countries::be::LegalMention;
use crate::countries::dated::Source;
use crate::countries::small_business;
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError;
use crate::tenant::sales::handler::respond;
use crate::tenant::vat_returns::dto::DATE_INVALID;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use bigdecimal::Zero;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::str::FromStr;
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
    pub bank_formats: Vec<String>,
    pub chart_templates: Vec<String>,
    /// The scheme of the reference code on accounts; `null`: none.
    pub account_reference_scheme: Option<String>,
    /// The default currency of new records; `null`: none (legacy pack).
    pub currency: Option<String>,
    /// The languages a company of the country can choose.
    pub languages: Vec<String>,
    /// The yearly limit of the pack's small business exemption (the Dutch
    /// KOR) today; `null`: the pack has none.
    pub small_business_limit: Option<String>,
}

/// The pack of a company in `country`.
pub fn company_pack_view(country: Option<String>) -> CompanyPack {
    company_pack_view_with(country, &small_business::Setting::default())
}

/// The pack of a company in `country` with its small business exemption
/// setting: under the exemption (the Dutch KOR) the VAT return is hidden.
pub fn company_pack_view_with(
    country: Option<String>,
    small_business: &small_business::Setting,
) -> CompanyPack {
    let pack = crate::countries::pack_of(country.as_deref());
    let owned = |list: &[&str]| list.iter().map(|s| (*s).to_string()).collect();
    CompanyPack {
        country,
        pack: pack.country().to_string(),
        reports: {
            let today = crate::countries::eu::today();
            let exempt =
                pack.small_business_exemption(today).is_some() && small_business.applies_on(today);
            pack.reports()
                .iter()
                // Art. 37a lid 1 Wet OB 1968: no ICP listing under the KOR.
                .filter(|r| !(exempt && (**r == "vat_returns" || **r == "icp")))
                .map(|r| (*r).to_string())
                .collect()
        },
        bank_formats: owned(pack.bank_formats()),
        chart_templates: owned(pack.chart_templates()),
        account_reference_scheme: pack.account_reference_scheme().map(str::to_string),
        currency: pack.setup().map(|s| s.currency.clone()),
        languages: pack
            .setup()
            .map(|s| s.languages.clone())
            .unwrap_or_default(),
        small_business_limit: pack
            .small_business_exemption(crate::countries::eu::today())
            .map(|s| s.value.limit().with_scale(2).to_plain_string()),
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
        let repo = app_state.countries_repo(tenant_id)?;
        Ok::<_, AccountingServiceError>((
            repo.company_country().await?,
            repo.small_business_setting().await?,
        ))
    }
    .await;
    let (country, setting) = map_handler_err(country, app_state.clone()).await?;
    respond(
        app_state,
        StatusCode::OK,
        company_pack_view_with(country, &setting),
    )
    .await
}

/// `?year=YYYY` (default: this year).
#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct YearQuery {
    pub year: Option<i32>,
}

/// The small business exemption of the company: its setting, the limit of
/// the pack and the year's domestic turnover.
async fn small_business_status<A: AppStateInterface>(
    app_state: &A,
    claims: &crate::manager::auth::dto::claims::Claims,
    year: Option<i32>,
) -> Result<small_business::Status, AccountingServiceError> {
    let tenant_id = claims
        .active_tenant()
        .ok_or(AccountingServiceError::Unauthorized)?;
    let repo = app_state.countries_repo(tenant_id)?;
    let country = repo.company_country().await?;
    let pack = crate::countries::pack_of(country.as_deref());
    let today = crate::countries::eu::today();
    let year = year.unwrap_or(today.year());
    // A past year: its rules at its end.
    let on = if year < today.year() {
        NaiveDate::from_ymd_opt(year, 12, 31).unwrap_or(today)
    } else {
        today
    };
    let scheme = pack.small_business_exemption(on);
    let (setting, turnover, books) = repo
        .small_business(year, pack.country().to_string())
        .await?;
    Ok(small_business::status(
        scheme, setting, year, turnover, books,
    ))
}

#[utoipa::path(
    get, path = "/api/countries/small_business", tag = "Accounting",
    summary = "The small business exemption (KOR): setting, limit and the year's turnover",
    params(YearQuery),
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The exemption of the company", body = small_business::Status),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::countries::handler::small_business", skip_all)]
pub async fn get_small_business<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    Query(query): Query<YearQuery>,
) -> HandlerResult {
    let status = small_business_status(app_state.as_ref(), &claims, query.year).await;
    let status = map_handler_err(status, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, status).await
}

#[utoipa::path(
    put, path = "/api/countries/small_business", tag = "Accounting",
    summary = "Turn the small business exemption (KOR) on or off",
    request_body = small_business::Switch,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Saved; the exemption of the company", body = small_business::Status),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Without vat_returns.administer"),
        (status = 422, description = "No start date, no exemption in the company's pack, or against the rules of the switch")
    )
)]
#[instrument(name = "obvia::countries::handler::save_small_business", skip_all)]
pub async fn put_small_business<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    ValidJson(switch): ValidJson<small_business::Switch>,
) -> HandlerResult {
    let status = async {
        let tenant_id = claims
            .active_tenant()
            .ok_or(AccountingServiceError::Unauthorized)?;
        // The exemption changes the VAT of every document: the route asks
        // vat_returns.administer (access control R2).
        if switch.enabled && switch.start_date.is_none() {
            return Err(AccountingServiceError::Fields(
                json!({ "start_date": small_business::START_DATE_REQUIRED }),
            ));
        }
        // An amount of zero or more with at most two decimals (not cut).
        let wrong = |text: &Option<String>| {
            text.as_deref().is_some_and(|text| {
                bigdecimal::BigDecimal::from_str(text.trim()).map_or(true, |amount| {
                    amount < bigdecimal::BigDecimal::zero() || amount.fractional_digit_count() > 2
                })
            })
        };
        let mut fields = serde_json::Map::new();
        if wrong(&switch.previous_year_turnover) {
            fields.insert(
                "previous_year_turnover".into(),
                small_business::PREVIOUS_YEAR_TURNOVER_INVALID.into(),
            );
        }
        if wrong(&switch.before_books_turnover) {
            fields.insert(
                "before_books_turnover".into(),
                small_business::BEFORE_BOOKS_TURNOVER_INVALID.into(),
            );
        }
        if !fields.is_empty() {
            return Err(AccountingServiceError::Fields(fields.into()));
        }
        let repo = app_state.countries_repo(tenant_id)?;
        let country = repo.company_country().await?;
        match repo
            .switch_small_business(switch, country, claims.sub())
            .await?
        {
            small_business::SwitchPlan::Refused(
                message @ (small_business::PREVIOUS_YEAR_TURNOVER_REQUIRED
                | small_business::PREVIOUS_YEAR_OVER_LIMIT),
            ) => {
                return Err(AccountingServiceError::Fields(
                    json!({ "previous_year_turnover": message }),
                ));
            }
            small_business::SwitchPlan::Refused(
                message @ small_business::BEFORE_BOOKS_TURNOVER_REQUIRED,
            ) => {
                return Err(AccountingServiceError::Fields(
                    json!({ "before_books_turnover": message }),
                ));
            }
            small_business::SwitchPlan::Refused(
                message @ small_business::END_NOT_AT_PERIOD_END,
            ) => {
                return Err(AccountingServiceError::Fields(
                    json!({ "end_date": message }),
                ));
            }
            small_business::SwitchPlan::Refused(message) => {
                return Err(AccountingServiceError::Rule(message));
            }
            small_business::SwitchPlan::RefusedUntil(message, from) => {
                let message = message.replace("{0}", &from.to_string());
                return Err(AccountingServiceError::Fields(
                    json!({ "start_date": message }),
                ));
            }
            _ => {}
        }
        small_business_status(app_state.as_ref(), &claims, None).await
    }
    .await;
    let status = map_handler_err(status, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, status).await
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
        assert!(body["data"]["small_business_limit"].is_null());
    }

    #[tokio::test]
    async fn the_small_business_exemption_through_the_api() {
        use crate::common::config::tests::test_app_config_builder;
        use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
        use crate::common::tests::MockAppState;
        use crate::countries::repository::MockCountriesRepository;
        use axum::Router;
        use axum::body::Body;
        use axum::http::Request;
        use bigdecimal::BigDecimal;
        use tower::ServiceExt;

        let mut state = MockAppState::new();
        state
            .expect_config()
            .return_const(test_app_config_builder().build().unwrap());
        let mut repo = MockCountriesRepository::new();
        repo.expect_company_country()
            .returning(|| Ok(Some("BE".to_string())));
        repo.expect_small_business().returning(|_, _| {
            Ok((
                small_business::Setting::default(),
                BigDecimal::from(1234),
                small_business::Books::default(),
            ))
        });
        // The repository applies the rules: Belgium has no KOR.
        repo.expect_switch_small_business()
            .times(2)
            .returning(|switch, country, _| {
                assert_eq!(country.as_deref(), Some("BE"));
                Ok(if switch.enabled {
                    small_business::SwitchPlan::Refused(small_business::NO_EXEMPTION_IN_PACK)
                } else {
                    small_business::SwitchPlan::Unchanged
                })
            });
        let repo = Arc::new(repo);
        state
            .expect_countries_repo()
            .returning(move |_| Ok(repo.clone()));
        // Who may switch is the route's permission (vat_returns administer,
        // access control R2): covered by the route tests.
        let app = Router::new().nest("/api", crate::countries::routes::routes(Arc::new(state)));
        let token = generate_valid_jwt(None, Some(uuid::Uuid::now_v7()));
        let call = |method: &str, body: Option<serde_json::Value>| {
            let mut request = Request::builder()
                .method(method)
                .header("Authorization", format!("Bearer {token}"))
                .uri("/api/countries/small_business?year=2027");
            let body = match body {
                Some(body) => {
                    request = request.header("Content-Type", "application/json");
                    Body::from(body.to_string())
                }
                None => Body::empty(),
            };
            app.clone().oneshot(request.body(body).unwrap())
        };

        let response = call("GET", None).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = extract_json_response(response).await;
        assert_eq!(body["data"]["available"], false);
        assert_eq!(body["data"]["enabled"], false);
        assert_eq!(body["data"]["year"], 2027);
        assert_eq!(body["data"]["turnover"], "1234.00");
        assert!(body["data"]["limit"].is_null());

        let response = call("PUT", Some(json!({ "enabled": true, "start_date": null })))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = extract_json_response(response).await;
        assert_eq!(
            body["error"]["fields"]["start_date"],
            small_business::START_DATE_REQUIRED
        );

        let response = call(
            "PUT",
            Some(json!({ "enabled": true, "start_date": "2027-01-01" })),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        // The previous year's turnover is an amount of zero or more.
        for wrong in ["-1", "abc", "1.234"] {
            let response = call(
                "PUT",
                Some(json!({
                    "enabled": true,
                    "start_date": "2027-01-01",
                    "previous_year_turnover": wrong
                })),
            )
            .await
            .unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
            let body = extract_json_response(response).await;
            assert_eq!(
                body["error"]["fields"]["previous_year_turnover"],
                small_business::PREVIOUS_YEAR_TURNOVER_INVALID
            );
        }
        let response = call(
            "PUT",
            Some(json!({
                "enabled": true,
                "start_date": "2027-01-01",
                "before_books_turnover": "10.001"
            })),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = extract_json_response(response).await;
        assert_eq!(
            body["error"]["fields"]["before_books_turnover"],
            small_business::BEFORE_BOOKS_TURNOVER_INVALID
        );

        let response = call("PUT", Some(json!({ "enabled": false, "start_date": null })))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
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
        let be = company_pack_view(Some("BE".into()));
        assert_eq!(be.pack, "BE");
        assert_eq!(be.reports.len(), 4);
        assert_eq!(be.bank_formats, ["coda"]);
        assert_eq!(be.chart_templates, ["be_mar"]);
        assert_eq!(be.account_reference_scheme, None);
        assert_eq!(be.currency.as_deref(), Some("EUR"));
        assert_eq!(be.languages, ["nl", "fr"]);
        let hu = company_pack_view(Some("HU".into()));
        assert!(hu.reports.is_empty() && hu.bank_formats.is_empty());
        assert!(hu.chart_templates.is_empty());
        assert_eq!(hu.currency.as_deref(), Some("HUF"));
        // Unknown country or a country without a pack: no reports, but CODA
        // and the Belgian chart as before the packs.
        for legacy in [None, Some("NL".to_string())] {
            let view = company_pack_view(legacy);
            assert_eq!(view.pack, "");
            assert!(view.reports.is_empty());
            assert_eq!(view.bank_formats, ["coda"]);
        }
    }

    /// Under the KOR the NL VAT return and ICP listing are hidden (Wet OB
    /// 1968 art. 37a lid 1 for the listing).
    #[test]
    fn kor_hides_the_vat_return_and_the_icp_listing() {
        crate::countries::WITH_UNFINISHED.sync_scope(true, || {
            let nl = company_pack_view(Some("NL".into()));
            assert_eq!(nl.reports, ["vat_returns", "icp", "xaf", "kvk_filing"]);
            let kor = small_business::Setting::open_from("2020-01-01".parse().unwrap());
            let nl = company_pack_view_with(Some("NL".into()), &kor);
            // The books, and so the audit file and the filing, stay.
            assert_eq!(nl.reports, ["xaf", "kvk_filing"]);
        });
        assert!(
            !company_pack_view(Some("BE".into()))
                .reports
                .contains(&"icp".to_string())
        );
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
