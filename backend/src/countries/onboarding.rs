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

//! Onboarding (step A7 in `docs/country-pack.md`): the first start of a new
//! company. The owner chooses the country among the complete packs, gives
//! the identifiers of that country, and the pack installs its data: chart of
//! accounts, VAT rates with their legal mentions, the standard journals, a
//! bank journal, the default accounts, currency and language. Everything is
//! written in one transaction together with `company_country`: a cancelled
//! or failed onboarding leaves nothing behind, and a repeated one changes
//! nothing.
//!
//! An existing company whose country can be derived (by the migration, or
//! from its owner profile later) only confirms it once; nothing is
//! installed. A company that already has data never gets the install: it
//! confirms its country, or works on as before (legacy pack) when none can
//! be derived. Only the owner of the company installs or confirms.

use crate::common::AppStateInterface;
use crate::common::extractors::{ClientContext, UserInput};
use crate::common::handler::{HandlerResult, map_handler_err};
use crate::common::i18n::{self, Lang};
use crate::countries::setup::Setup;
use crate::countries::{CountryPack, derive_country, eu, pack};
use crate::manager::auth::middleware::AuthenticatedUser;
use crate::tenant::accounting_error::AccountingServiceError;
use crate::tenant::accounts::template::{NewAccount, TemplateAccount, accounts_for};
use crate::tenant::invoicing_settings::dto::normalize_iban;
use crate::tenant::journals::model::NewJournal;
use crate::tenant::journals::service::default_journals;
use crate::tenant::owner_profile::dto::user_input::{
    OwnerProfileUserInput, OwnerProfileUserInputError, OwnerProfileUserInputHelper,
};
use crate::tenant::sales::handler::respond;
use axum::extract::State;
use axum::http::StatusCode;
use bigdecimal::BigDecimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use tracing::instrument;
use uuid::Uuid;

pub const REQUIRED: &str = "A mező kitöltése kötelező";
pub const VAT_NUMBER_OF_OTHER_COUNTRY: &str = "Az adószám nem a választott ország adószáma";
pub const ADDRESS_IN_OTHER_COUNTRY: &str = "A cím nem a választott országban van";
pub const LANGUAGE_NOT_IN_COUNTRY: &str = "Ez a nyelv ebben az országban nem választható";
pub const ALREADY_SET_UP: &str = "A cég országa már be van állítva";
pub const NOTHING_TO_CONFIRM: &str = "Nincs megerősítendő ország";
pub const COMPANY_HAS_DATA: &str = "A cégnek már vannak adatai, ezért a csomag nem telepíthető";
pub const OWNER_ONLY: &str = "Ezt csak a cég tulajdonosa teheti meg";

/// Where the company stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OnboardingState {
    /// No country stored: the first start.
    Needed,
    /// The migration derived the country: the owner confirms it once.
    Confirm,
    /// The owner chose or confirmed the country.
    Done,
    /// A company with data whose country cannot be derived: it works on as
    /// before (legacy pack) and is not sent to the onboarding.
    Legacy,
}

/// `GET /api/onboarding`.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct OnboardingStatus {
    pub state: OnboardingState,
    /// The stored country, else the one derived from the owner profile.
    pub country: Option<String>,
}

/// A VAT rate to install.
#[derive(Clone, Debug, PartialEq)]
pub struct NewTax {
    pub category: String,
    pub rate: Option<BigDecimal>,
    pub description: String,
    pub is_default: bool,
    pub legal_text: Option<String>,
    pub exemption_reason_code: Option<String>,
}

/// The bank journal made with the company's IBAN.
#[derive(Clone, Debug, PartialEq)]
pub struct BankJournal {
    pub code: String,
    pub name: String,
    pub account_code: String,
    pub iban: String,
}

/// Everything onboarding writes, in one transaction.
#[derive(Clone, Debug, PartialEq)]
pub struct Install {
    pub country: String,
    pub language: String,
    pub accounts: Vec<NewAccount>,
    pub journals: Vec<NewJournal>,
    pub bank_journal: Option<BankJournal>,
    pub taxes: Vec<NewTax>,
    /// Invoicing setting (see `setup::ACCOUNT_SETTINGS`) and account code.
    pub settings_accounts: Vec<(String, String)>,
    pub iban: Option<String>,
    pub owner_profile: OwnerProfileUserInput,
}

/// What the repository did.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum InstallOutcome {
    /// Installed now: the number of rows added.
    Installed {
        accounts: u64,
        journals: u64,
        taxes: u64,
    },
    /// The same country was already set up: nothing changed.
    AlreadyDone,
    /// The company already has a country (another one, or one to confirm).
    HasCountry,
    /// The company already has taxes, accounts, journals, entries or
    /// invoices: nothing is installed on top of them.
    HasData,
}

/// The body of `POST /api/onboarding`.
#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OnboardingInputHelper {
    pub country: String,
    #[serde(default)]
    pub language: String,
    pub owner_profile: OwnerProfileUserInputHelper,
    #[serde(default)]
    pub iban: String,
}

/// Field errors: those of the owner profile, plus the onboarding fields.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct OnboardingInputError {
    pub country: Option<String>,
    pub language: Option<String>,
    pub iban: Option<String>,
    pub owner_profile: Option<OwnerProfileUserInputError>,
}

/// The checked onboarding input.
#[derive(Clone)]
pub struct OnboardingInput {
    pub pack: &'static dyn CountryPack,
    pub setup: &'static Setup,
    pub language: String,
    pub iban: Option<String>,
    pub owner_profile: OwnerProfileUserInput,
}

impl From<OnboardingInputError> for crate::common::error::v2::AppError {
    fn from(value: OnboardingInputError) -> Self {
        AccountingServiceError::Fields(json!(value)).into()
    }
}

/// Check the input against the rules of the chosen pack.
impl TryFrom<OnboardingInputHelper> for OnboardingInput {
    type Error = OnboardingInputError;

    fn try_from(value: OnboardingInputHelper) -> Result<Self, Self::Error> {
        let mut error = OnboardingInputError::default();
        let country = value.country.trim().to_uppercase();
        let chosen = pack(&country);
        let setup = (chosen.country() == country && chosen.selectable())
            .then(|| chosen.setup())
            .flatten();
        let Some(setup) = setup else {
            error.country =
                Some(crate::tenant::owner_profile::service::NO_PACK_FOR_COUNTRY.to_string());
            return Err(error);
        };
        let language = if value.language.trim().is_empty() {
            setup.languages[0].clone()
        } else {
            value.language.trim().to_lowercase()
        };
        if !setup.languages.contains(&language) {
            error.language = Some(LANGUAGE_NOT_IN_COUNTRY.to_string());
        }
        let wants = |id: &str| setup.identifiers.iter().any(|i| i == id);
        let iban = match normalize_iban(&value.iban) {
            Ok(None) if wants("iban") => {
                error.iban = Some(REQUIRED.to_string());
                None
            }
            Ok(iban) => iban,
            Err(e) => {
                error.iban = Some(e.to_string());
                None
            }
        };
        let helper = value.owner_profile;
        let vat_number = helper.vat_number.trim().to_string();
        let address_country = helper
            .billing_address
            .as_ref()
            .map(|a| a.country_code.trim().to_uppercase());
        let mut profile_error = OwnerProfileUserInputError::default();
        if vat_number.is_empty() {
            if wants("vat_number") {
                profile_error.vat_number = Some(REQUIRED.to_string());
            }
        } else if derive_country(Some(&vat_number), None).is_some_and(|c| c != country) {
            profile_error.vat_number = Some(VAT_NUMBER_OF_OTHER_COUNTRY.to_string());
        } else {
            let normalized: String = vat_number
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '.')
                .collect::<String>()
                .to_uppercase();
            if let Err(e) = chosen.check_vat_number(&normalized) {
                profile_error.vat_number = Some(e.to_string());
            }
        }
        match crate::tenant::owner_profile::dto::user_input::registration_number(
            helper.registration_number.as_deref().unwrap_or_default(),
        ) {
            Ok(None) if wants("registration_number") => {
                profile_error.registration_number = Some(REQUIRED.to_string());
            }
            Ok(Some(number)) => {
                if let Err(e) = chosen.check_registration_number(&number) {
                    profile_error.registration_number = Some(e.to_string());
                }
            }
            // The owner profile reports a malformed number itself.
            _ => {}
        }
        match address_country.as_deref() {
            None => profile_error.billing_address.country_code = Some(REQUIRED.to_string()),
            Some(c) if c != country => {
                profile_error.billing_address.country_code =
                    Some(ADDRESS_IN_OTHER_COUNTRY.to_string())
            }
            _ => {}
        }
        let parsed = OwnerProfileUserInput::try_from(helper);
        let owner_profile = match parsed {
            Ok(profile) if profile_error.is_empty() => Some(profile),
            Ok(_) => {
                error.owner_profile = Some(profile_error);
                None
            }
            Err(mut e) => {
                // The checks of the pack come first.
                e.vat_number = profile_error.vat_number.or(e.vat_number);
                e.registration_number = profile_error.registration_number.or(e.registration_number);
                e.billing_address.country_code = profile_error
                    .billing_address
                    .country_code
                    .or(e.billing_address.country_code);
                error.owner_profile = Some(e);
                None
            }
        };
        match owner_profile {
            Some(owner_profile) if error.language.is_none() && error.iban.is_none() => {
                Ok(OnboardingInput {
                    pack: chosen,
                    setup,
                    language,
                    iban,
                    owner_profile,
                })
            }
            _ => Err(error),
        }
    }
}

/// What the pack installs for `input`, on `on`, with names in the
/// company's language.
pub async fn plan(input: &OnboardingInput, on: chrono::NaiveDate) -> Result<Install, String> {
    let lang = Lang::from_tag(&input.language).unwrap_or(Lang::Nl);
    let pack = input.pack;
    let setup = input.setup;
    let accounts = match &setup.chart_template {
        Some(name) => {
            let source = pack
                .chart_template(name, on)
                .ok_or_else(|| format!("chart template {name} missing on {on}"))?;
            let template: Vec<TemplateAccount> =
                serde_json::from_str(source).map_err(|e| e.to_string())?;
            accounts_for(&template, lang)
        }
        None => Vec::new(),
    };
    let (journals, bank_name) = i18n::scope(lang, async {
        (default_journals(), i18n::tr("Bankszámla"))
    })
    .await;
    let bank_journal = match (&setup.bank_account, &input.iban) {
        (Some(account_code), Some(iban)) => Some(BankJournal {
            code: "BNK".to_string(),
            name: bank_name,
            account_code: account_code.clone(),
            iban: iban.clone(),
        }),
        _ => None,
    };
    let mentions = pack.legal_mentions(on);
    let mut taxes = Vec::new();
    for rate in pack.vat_rates(on) {
        let v = &rate.value;
        let rate_value = match &v.rate {
            Some(r) => Some(r.parse::<BigDecimal>().map_err(|e| e.to_string())?),
            None => None,
        };
        taxes.push(NewTax {
            category: v.category.clone(),
            rate: rate_value,
            description: v
                .description
                .get(&input.language)
                .cloned()
                .unwrap_or_else(|| rate.key.clone()),
            is_default: v.default,
            legal_text: mentions
                .iter()
                .find(|m| m.value.category == v.category)
                .and_then(|m| m.value.text.get(&input.language).cloned()),
            exemption_reason_code: v.exemption_reason_code.clone(),
        });
    }
    Ok(Install {
        country: pack.country().to_string(),
        language: input.language.clone(),
        accounts,
        journals,
        bank_journal,
        taxes,
        settings_accounts: setup
            .accounts
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        iban: input.iban.clone(),
        owner_profile: input.owner_profile.clone(),
    })
}

/// Installing or confirming the country is for the owner of the company
/// (`user_tenants.role`), not for every user of it.
async fn require_owner<A: AppStateInterface + ?Sized>(
    app_state: &A,
    claims: &crate::manager::auth::dto::claims::Claims,
    tenant_id: Uuid,
) -> Result<(), AccountingServiceError> {
    let role = app_state
        .tenants_repo()
        .user_role(claims.sub(), tenant_id)
        .await?;
    match role.as_deref() {
        Some("owner") => Ok(()),
        _ => Err(AccountingServiceError::Forbidden(OWNER_ONLY)),
    }
}

/// The onboarding asks no website, document prefix, phone number or mailing
/// address: those of the saved profile stay. A saved value that no longer
/// passes the checks is left out, as the screen would send it.
fn keep_unasked_fields(
    profile: &mut OwnerProfileUserInput,
    current: &crate::tenant::owner_profile::model::OwnerProfileFull,
) {
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    if let Ok(website) = text(&current.website).parse() {
        profile.website = website;
    }
    if let Ok(prefix) = text(&current.document_prefix).parse() {
        profile.document_prefix = prefix;
    }
    if let Ok(phone) = text(&current.phone_number).parse() {
        profile.phone_number = phone;
    }
    if let Some(saved) = &current.mailing_address {
        let helper = crate::tenant::address::dto::user_input::AddressUserInputHelper {
            id: Some(saved.id.to_string()),
            address_type: saved.address_type.clone(),
            country_code: saved.country_code.clone(),
            postal_code: saved.postal_code.clone(),
            settlement: saved.settlement.clone(),
            mailbox: text(&saved.mailbox),
            topographic_number: text(&saved.topographic_number),
            name_of_public_space: text(&saved.name_of_public_space),
            type_of_public_space: text(&saved.type_of_public_space),
            house_number: text(&saved.house_number),
            building: text(&saved.building),
            stairway: text(&saved.stairway),
            floor: text(&saved.floor),
            door: text(&saved.door),
        };
        profile.mailing_address =
            crate::tenant::address::dto::user_input::AddressUserInput::try_from(helper).ok();
    }
}

fn tenant(
    claims: &crate::manager::auth::dto::claims::Claims,
) -> Result<Uuid, AccountingServiceError> {
    claims
        .active_tenant()
        .ok_or(AccountingServiceError::Unauthorized)
}

#[utoipa::path(
    get, path = "/api/onboarding", tag = "Accounting",
    summary = "Whether the company still has to choose or confirm its country",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "The onboarding state", body = OnboardingStatus),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::countries::onboarding::status", skip_all)]
pub async fn get_status<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let status = async {
        let repo = app_state.countries_repo(tenant(&claims)?)?;
        Ok::<_, AccountingServiceError>(OnboardingStatus {
            state: repo.onboarding_state().await?,
            country: repo.company_country().await?,
        })
    }
    .await;
    let status = map_handler_err(status, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, status).await
}

#[utoipa::path(
    post, path = "/api/onboarding", tag = "Accounting",
    summary = "Set up a new company: country, identifiers, and the pack's data",
    security(("bearer_auth" = [])),
    request_body = OnboardingInputHelper,
    responses(
        (status = 200, description = "Installed, or already set up", body = InstallOutcome),
        (status = 403, description = "Only the owner of the company"),
        (status = 409, description = "The company already has a country, or already has data"),
        (status = 422, description = "Invalid fields"),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::countries::onboarding::install", skip_all)]
pub async fn install<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
    UserInput(input, _): UserInput<OnboardingInput, OnboardingInputHelper>,
) -> HandlerResult {
    let outcome = async {
        let tenant_id = tenant(&claims)?;
        require_owner(app_state.as_ref(), &claims, tenant_id).await?;
        // The owner profile row exists from the first migration; its id and
        // that of a billing address already saved go with the update.
        let current = app_state.owner_profile_repo(tenant_id)?.get_full().await?;
        let mut input = input;
        keep_unasked_fields(&mut input.owner_profile, &current);
        input.owner_profile.id = current
            .id
            .to_string()
            .parse()
            .map_err(|_| AccountingServiceError::Internal("owner profile id".to_string()))?;
        if let (Some(address), Some(saved)) = (
            input.owner_profile.billing_address.as_mut(),
            &current.billing_address,
        ) {
            address.id = saved
                .id
                .to_string()
                .parse()
                .map_err(|_| AccountingServiceError::Internal("address id".to_string()))?;
        }
        let install = plan(&input, eu::today())
            .await
            .map_err(AccountingServiceError::Internal)?;
        let outcome = app_state
            .countries_repo(tenant_id)?
            .install(&install, claims.sub())
            .await?;
        match outcome {
            InstallOutcome::HasCountry => Err(AccountingServiceError::Conflict(ALREADY_SET_UP)),
            InstallOutcome::HasData => Err(AccountingServiceError::Conflict(COMPANY_HAS_DATA)),
            other => Ok(other),
        }
    }
    .await;
    let outcome = map_handler_err(outcome, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, outcome).await
}

#[utoipa::path(
    post, path = "/api/onboarding/confirm", tag = "Accounting",
    summary = "Confirm the country the migration derived (once)",
    request_body = crate::common::dto::EmptyType,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Confirmed", body = OnboardingStatus),
        (status = 403, description = "Only the owner of the company"),
        (status = 409, description = "No derived country to confirm"),
        (status = 401, description = "Authentication required")
    )
)]
#[instrument(name = "obvia::countries::onboarding::confirm", skip_all)]
pub async fn confirm<A: AppStateInterface>(
    AuthenticatedUser(claims): AuthenticatedUser,
    State(app_state): State<Arc<A>>,
    _client_context: ClientContext,
) -> HandlerResult {
    let status = async {
        let tenant_id = tenant(&claims)?;
        require_owner(app_state.as_ref(), &claims, tenant_id).await?;
        let repo = app_state.countries_repo(tenant_id)?;
        match repo.onboarding_state().await? {
            OnboardingState::Confirm => repo.confirm_country().await?,
            OnboardingState::Done => {}
            OnboardingState::Needed | OnboardingState::Legacy => {
                return Err(AccountingServiceError::Conflict(NOTHING_TO_CONFIRM));
            }
        }
        Ok::<_, AccountingServiceError>(OnboardingStatus {
            state: OnboardingState::Done,
            country: repo.company_country().await?,
        })
    }
    .await;
    let status = map_handler_err(status, app_state.clone()).await?;
    respond(app_state, StatusCode::OK, status).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tenant::address::dto::user_input::AddressUserInputHelper;
    use pretty_assertions::assert_eq;
    use serde_json::Value;

    fn be_address() -> AddressUserInputHelper {
        AddressUserInputHelper {
            id: None,
            address_type: "full_address".into(),
            country_code: "BE".into(),
            postal_code: "9000".into(),
            settlement: "Gent".into(),
            mailbox: String::new(),
            topographic_number: String::new(),
            name_of_public_space: "Voorbeeldstraat".into(),
            type_of_public_space: String::new(),
            house_number: "1".into(),
            building: String::new(),
            stairway: String::new(),
            floor: String::new(),
            door: String::new(),
        }
    }

    fn be_input() -> OnboardingInputHelper {
        OnboardingInputHelper {
            country: "be".into(),
            language: "fr".into(),
            owner_profile: OwnerProfileUserInputHelper {
                id: None,
                name: "Voorbeeld BV".into(),
                contact_name: "Jan Voorbeeld".into(),
                email: "info@voorbeeld.example".into(),
                website: String::new(),
                document_prefix: String::new(),
                phone_number: String::new(),
                vat_number: "BE 0123.456.749".into(),
                owner_profile_type: "legal".into(),
                billing_address: Some(be_address()),
                mailing_address: None,
                registration_number: None,
            },
            iban: "BE68 5390 0754 7034".into(),
        }
    }

    fn errors(input: OnboardingInputHelper) -> serde_json::Value {
        match OnboardingInput::try_from(input) {
            Ok(_) => panic!("accepted"),
            Err(e) => json!(e),
        }
    }

    #[test]
    fn a_belgian_company_is_accepted() {
        let input = OnboardingInput::try_from(be_input()).unwrap();
        assert_eq!(input.pack.country(), "BE");
        assert_eq!(input.language, "fr");
        assert_eq!(input.iban.as_deref(), Some("BE68539007547034"));
    }

    #[test]
    fn only_a_complete_pack_can_be_chosen() {
        for country in ["NL", "XX", ""] {
            let mut input = be_input();
            input.country = country.into();
            assert_eq!(
                errors(input)["country"],
                crate::tenant::owner_profile::service::NO_PACK_FOR_COUNTRY
            );
        }
    }

    #[test]
    fn the_identifiers_of_the_country_are_required() {
        let mut input = be_input();
        input.iban = String::new();
        input.owner_profile.vat_number = String::new();
        let e = errors(input);
        assert_eq!(e["iban"], REQUIRED);
        assert_eq!(e["owner_profile"]["vat_number"], REQUIRED);
        // Hungary asks no IBAN (no bank journal without a chart).
        let mut hu = be_input();
        hu.country = "HU".into();
        hu.language = String::new();
        hu.iban = String::new();
        hu.owner_profile.vat_number = String::new();
        let e = errors(hu);
        assert!(e["iban"].is_null());
        assert_eq!(e["owner_profile"]["vat_number"], REQUIRED);
    }

    #[test]
    fn number_address_and_language_belong_to_the_country() {
        let mut input = be_input();
        input.owner_profile.vat_number = "NL123456789B01".into();
        input
            .owner_profile
            .billing_address
            .as_mut()
            .unwrap()
            .country_code = "NL".into();
        input.language = "hu".into();
        let e = errors(input);
        assert_eq!(
            e["owner_profile"]["vat_number"],
            VAT_NUMBER_OF_OTHER_COUNTRY
        );
        assert_eq!(
            e["owner_profile"]["billing_address"]["country_code"],
            ADDRESS_IN_OTHER_COUNTRY
        );
        assert_eq!(e["language"], LANGUAGE_NOT_IN_COUNTRY);
        let mut input = be_input();
        input.owner_profile.billing_address = None;
        assert_eq!(
            errors(input)["owner_profile"]["billing_address"]["country_code"],
            REQUIRED
        );
    }

    #[tokio::test]
    async fn the_belgian_pack_installs_its_data() {
        let input = OnboardingInput::try_from(be_input()).unwrap();
        let on = "2027-01-15".parse().unwrap();
        let plan = plan(&input, on).await.unwrap();
        assert_eq!(plan.country, "BE");
        assert_eq!(plan.language, "fr");
        assert!(plan.accounts.len() > 400);
        assert!(plan.accounts.iter().any(|a| a.code == "400"));
        let journal_codes: Vec<&str> = plan.journals.iter().map(|j| j.code.as_str()).collect();
        assert_eq!(journal_codes, ["VEN", "ACH", "OD", "OUV"]);
        let bank = plan.bank_journal.unwrap();
        assert_eq!(
            (bank.code.as_str(), bank.account_code.as_str()),
            ("BNK", "5500")
        );
        assert_eq!(bank.name, "Compte bancaire");
        assert_eq!(bank.iban, "BE68539007547034");
        let s21 = plan
            .taxes
            .iter()
            .find(|t| t.description == "TVA 21%")
            .unwrap();
        assert!(s21.is_default && s21.legal_text.is_none());
        let k = plan.taxes.iter().find(|t| t.category == "K").unwrap();
        assert!(k.rate.is_none());
        assert_eq!(k.exemption_reason_code.as_deref(), Some("VATEX-EU-IC"));
        assert!(k.legal_text.as_deref().unwrap().contains("39bis"));
        assert!(
            plan.settings_accounts
                .contains(&("vat".to_string(), "4510".to_string()))
        );
    }

    #[tokio::test]
    async fn the_hungarian_pack_installs_rates_and_journals_only() {
        let mut input = be_input();
        input.country = "HU".into();
        input.language = String::new();
        input.iban = String::new();
        input.owner_profile.vat_number = "12345678-2-41".into();
        let address = input.owner_profile.billing_address.as_mut().unwrap();
        address.country_code = "HU".into();
        address.postal_code = "1132".into();
        address.settlement = "Budapest".into();
        address.type_of_public_space = "út".into();
        let input = OnboardingInput::try_from(input).unwrap();
        let plan = plan(&input, "2027-01-15".parse().unwrap()).await.unwrap();
        assert_eq!(plan.language, "hu");
        assert!(plan.accounts.is_empty() && plan.bank_journal.is_none());
        assert!(plan.settings_accounts.is_empty());
        let codes: Vec<&str> = plan.journals.iter().map(|j| j.code.as_str()).collect();
        assert_eq!(codes, ["ÉRT", "BESZ", "VEGY", "NYIT"]);
        let categories: Vec<&str> = plan.taxes.iter().map(|t| t.category.as_str()).collect();
        assert_eq!(categories, ["AAM", "AK", "AK", "AK"]);
    }

    mod api {
        use super::*;
        use crate::common::config::tests::test_app_config_builder;
        use crate::common::handler::tests::{extract_json_response, generate_valid_jwt};
        use crate::common::tests::MockAppState;
        use crate::countries::repository::MockCountriesRepository;
        use crate::tenant::owner_profile::model::tests::test_owner_profile_full_builder;
        use crate::tenant::owner_profile::repository::MockOwnerProfileRepository;
        use axum::Router;
        use axum::body::Body;
        use axum::http::Request;
        use pretty_assertions::assert_eq;
        use tower::ServiceExt;

        fn app(repo: MockCountriesRepository, with_profile: bool) -> Router {
            app_as(repo, with_profile, "owner")
        }

        /// The app for a user with `role` in the company.
        fn app_as(repo: MockCountriesRepository, with_profile: bool, role: &str) -> Router {
            let profile = with_profile.then(|| test_owner_profile_full_builder().build().unwrap());
            build(repo, profile, role)
        }

        /// The app with a saved owner profile changed by `change`.
        fn app_with_profile(
            repo: MockCountriesRepository,
            change: impl FnOnce(&mut crate::tenant::owner_profile::model::OwnerProfileFull),
        ) -> Router {
            let mut profile = test_owner_profile_full_builder().build().unwrap();
            change(&mut profile);
            build(repo, Some(profile), "owner")
        }

        fn build(
            repo: MockCountriesRepository,
            profile: Option<crate::tenant::owner_profile::model::OwnerProfileFull>,
            role: &str,
        ) -> Router {
            let mut state = MockAppState::new();
            let mut tenants = crate::manager::tenants::repository::MockTenantsRepository::new();
            let role = role.to_string();
            tenants
                .expect_user_role()
                .returning(move |_, _| Ok(Some(role.clone())));
            let tenants: Arc<
                dyn crate::manager::tenants::repository::TenantsRepository + Send + Sync,
            > = Arc::new(tenants);
            state
                .expect_tenants_repo()
                .returning(move || tenants.clone());
            state
                .expect_config()
                .return_const(test_app_config_builder().build().unwrap());
            let repo = Arc::new(repo);
            state
                .expect_countries_repo()
                .returning(move |_| Ok(repo.clone()));
            if let Some(saved) = profile {
                let mut profile = MockOwnerProfileRepository::new();
                profile
                    .expect_get_full()
                    .returning(move || Ok(saved.clone()));
                let profile = Arc::new(profile);
                state
                    .expect_owner_profile_repo()
                    .returning(move |_| Ok(profile.clone()));
            }
            Router::new().nest("/api", crate::countries::routes::routes(Arc::new(state)))
        }

        async fn call(
            app: Router,
            method: &str,
            uri: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let token = generate_valid_jwt(None, Some(Uuid::now_v7()));
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .header("Authorization", format!("Bearer {token}"));
            let body = match body {
                Some(b) => {
                    request = request.header("Content-Type", "application/json");
                    Body::from(b.to_string())
                }
                None => Body::empty(),
            };
            let response = app.oneshot(request.body(body).unwrap()).await.unwrap();
            let status = response.status();
            (status, extract_json_response(response).await)
        }

        #[tokio::test]
        async fn the_state_of_a_new_company() {
            let mut repo = MockCountriesRepository::new();
            repo.expect_onboarding_state()
                .returning(|| Ok(OnboardingState::Needed));
            repo.expect_company_country().returning(|| Ok(None));
            let (status, body) = call(app(repo, false), "GET", "/api/onboarding", None).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(body["data"], json!({"state": "needed", "country": null}));
        }

        #[tokio::test]
        async fn a_derived_country_is_confirmed_once() {
            let mut repo = MockCountriesRepository::new();
            repo.expect_onboarding_state()
                .times(1)
                .returning(|| Ok(OnboardingState::Confirm));
            repo.expect_confirm_country().times(1).returning(|| Ok(()));
            repo.expect_company_country()
                .returning(|| Ok(Some("BE".into())));
            let (status, body) =
                call(app(repo, false), "POST", "/api/onboarding/confirm", None).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(body["data"]["state"], "done");
            // A new company has nothing to confirm.
            let mut repo = MockCountriesRepository::new();
            repo.expect_onboarding_state()
                .returning(|| Ok(OnboardingState::Needed));
            repo.expect_confirm_country().never();
            let (status, _) = call(app(repo, false), "POST", "/api/onboarding/confirm", None).await;
            assert_eq!(status, StatusCode::CONFLICT);
        }

        #[tokio::test]
        async fn install_sends_the_whole_company_at_once() {
            let mut repo = MockCountriesRepository::new();
            repo.expect_install()
                .withf(|install, _| {
                    install.country == "BE"
                        && install.language == "fr"
                        && install.owner_profile.id.as_uuid().is_some()
                        && install.taxes.len() == 8
                })
                .times(1)
                .returning(|_, _| {
                    Ok(InstallOutcome::Installed {
                        accounts: 479,
                        journals: 5,
                        taxes: 8,
                    })
                });
            let (status, body) = call(
                app(repo, true),
                "POST",
                "/api/onboarding",
                Some(json!(be_input())),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert_eq!(body["data"]["outcome"], "installed");
        }

        #[tokio::test]
        async fn install_refuses_a_company_with_a_country() {
            let mut repo = MockCountriesRepository::new();
            repo.expect_install()
                .returning(|_, _| Ok(InstallOutcome::HasCountry));
            let (status, body) = call(
                app(repo, true),
                "POST",
                "/api/onboarding",
                Some(json!(be_input())),
            )
            .await;
            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(body["error"]["message"], ALREADY_SET_UP);
            // A country without a pack never reaches the repository.
            let mut repo = MockCountriesRepository::new();
            repo.expect_install().never();
            let mut input = be_input();
            input.country = "NL".into();
            let (status, body) = call(
                app(repo, false),
                "POST",
                "/api/onboarding",
                Some(json!(input)),
            )
            .await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(
                body["error"]["fields"]["country"],
                crate::tenant::owner_profile::service::NO_PACK_FOR_COUNTRY
            );
        }
        /// Only the owner installs or confirms (`user_tenants.role`).
        #[tokio::test]
        async fn only_the_owner_installs_or_confirms() {
            let mut repo = MockCountriesRepository::new();
            repo.expect_install().never();
            repo.expect_confirm_country().never();
            let (status, body) = call(
                app_as(repo, true, "member"),
                "POST",
                "/api/onboarding",
                Some(json!(be_input())),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert_eq!(body["error"]["message"], OWNER_ONLY);
            let mut repo = MockCountriesRepository::new();
            repo.expect_onboarding_state().never();
            repo.expect_confirm_country().never();
            let (status, _) = call(
                app_as(repo, false, "member"),
                "POST",
                "/api/onboarding/confirm",
                None,
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
        }

        /// A company with data gets no pack on top of it.
        #[tokio::test]
        async fn install_refuses_a_company_with_data() {
            let mut repo = MockCountriesRepository::new();
            repo.expect_install()
                .returning(|_, _| Ok(InstallOutcome::HasData));
            let (status, body) = call(
                app(repo, true),
                "POST",
                "/api/onboarding",
                Some(json!(be_input())),
            )
            .await;
            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(body["error"]["message"], COMPANY_HAS_DATA);
        }

        /// The onboarding keeps the profile fields it does not ask.
        #[tokio::test]
        async fn install_keeps_the_fields_it_does_not_ask() {
            let mut repo = MockCountriesRepository::new();
            repo.expect_install()
                .withf(|install, _| {
                    let p = &install.owner_profile;
                    p.website.as_str() == Some("https://example.com")
                        && p.phone_number.as_str() == Some("+36301234567")
                })
                .times(1)
                .returning(|_, _| Ok(InstallOutcome::AlreadyDone));
            let (status, body) = call(
                app_with_profile(repo, |p| {
                    p.website = Some("https://example.com".into());
                    p.phone_number = Some("+36301234567".into());
                }),
                "POST",
                "/api/onboarding",
                Some(json!(be_input())),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }

        /// A company without a country but with data is not sent to the
        /// onboarding, and has nothing to confirm.
        #[tokio::test]
        async fn a_legacy_company_has_nothing_to_confirm() {
            let mut repo = MockCountriesRepository::new();
            repo.expect_onboarding_state()
                .returning(|| Ok(OnboardingState::Legacy));
            repo.expect_company_country().returning(|| Ok(None));
            repo.expect_confirm_country().never();
            let (status, body) = call(app(repo, false), "GET", "/api/onboarding", None).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(body["data"]["state"], "legacy");
            let mut repo = MockCountriesRepository::new();
            repo.expect_onboarding_state()
                .returning(|| Ok(OnboardingState::Legacy));
            repo.expect_confirm_country().never();
            let (status, _) = call(app(repo, false), "POST", "/api/onboarding/confirm", None).await;
            assert_eq!(status, StatusCode::CONFLICT);
        }
    }
}
