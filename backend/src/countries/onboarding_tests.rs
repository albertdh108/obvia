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

//! Onboarding on a real database: one transaction, nothing left after a
//! failure, nothing changed by a second run. Needs a scratch database with
//! all tenant migrations and nothing else (never a real tenant):
//!
//!   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch_onboarding \
//!     cargo test onboarding_on_a_database -- --ignored
//!
//! It commits; recreate the scratch database before running it again.

use crate::countries::onboarding::{
    InstallOutcome, OnboardingInput, OnboardingInputHelper, OnboardingState, plan,
};
use crate::countries::repository::CountriesRepository;
use crate::tenant::address::dto::user_input::AddressUserInputHelper;
use crate::tenant::owner_profile::dto::user_input::OwnerProfileUserInputHelper;
use pretty_assertions::assert_eq;
use sqlx::PgPool;
use uuid::Uuid;

const USER: &str = "00000000-0000-0000-0000-000000000001";

fn helper(country: &str) -> OnboardingInputHelper {
    OnboardingInputHelper {
        country: country.into(),
        language: "nl".into(),
        owner_profile: OwnerProfileUserInputHelper {
            id: None,
            name: "Voorbeeld BV".into(),
            contact_name: "Jan Voorbeeld".into(),
            email: "info@voorbeeld.example".into(),
            website: String::new(),
            document_prefix: String::new(),
            phone_number: String::new(),
            vat_number: "BE0123456749".into(),
            owner_profile_type: "legal".into(),
            billing_address: Some(AddressUserInputHelper {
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
            }),
            mailing_address: None,
        },
        iban: "BE68539007547034".into(),
    }
}

async fn counts(pool: &PgPool) -> (i64, i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM accounting_accounts), (SELECT count(*) FROM accounting_journals),
                (SELECT count(*) FROM taxes), (SELECT count(*) FROM company_country)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore]
async fn onboarding_on_a_database() {
    let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
        return;
    };
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::query("INSERT INTO users (id, email) VALUES ($1, 'test@example.com')")
        .bind(Uuid::parse_str(USER).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let sub = Uuid::parse_str(USER).unwrap();
    let owner: Uuid = sqlx::query_scalar("SELECT id FROM owner_profile")
        .fetch_one(&pool)
        .await
        .unwrap();
    let on = "2027-01-15".parse().unwrap();
    let mut input = OnboardingInput::try_from(helper("BE")).unwrap();
    input.owner_profile.id = owner.to_string().parse().unwrap();
    let install = plan(&input, on).await.unwrap();
    assert_eq!(
        pool.onboarding_state().await.unwrap(),
        OnboardingState::Needed
    );
    assert_eq!(counts(&pool).await, (0, 0, 0, 0));

    // Fails at the last step (a country the table refuses): nothing stays.
    let mut broken = install.clone();
    broken.country = "be".into();
    assert!(pool.install(&broken, sub).await.is_err());
    assert_eq!(counts(&pool).await, (0, 0, 0, 0));
    let name: String = sqlx::query_scalar("SELECT name FROM owner_profile")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "");

    // The real one.
    let outcome = pool.install(&install, sub).await.unwrap();
    let InstallOutcome::Installed {
        accounts,
        journals,
        taxes,
    } = outcome
    else {
        panic!("{outcome:?}");
    };
    assert!(accounts > 400);
    assert_eq!((journals, taxes), (5, 8));
    let after = counts(&pool).await;
    assert_eq!(
        pool.onboarding_state().await.unwrap(),
        OnboardingState::Done
    );
    assert_eq!(pool.company_country().await.unwrap().as_deref(), Some("BE"));
    let (language, iban, vat, sales, bank): (String, Option<String>, Option<String>, Option<String>, Option<String>) =
        sqlx::query_as(
            "SELECT s.language, s.iban,
                    (SELECT code FROM accounting_accounts WHERE id = s.vat_account_id),
                    (SELECT code FROM accounting_journals WHERE id = s.sales_journal_id),
                    (SELECT a.code FROM accounting_journals j JOIN accounting_accounts a ON a.id = j.account_id
                     WHERE j.iban = 'BE68539007547034')
             FROM invoicing_settings s",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(language, "nl");
    assert_eq!(iban.as_deref(), Some("BE68539007547034"));
    assert_eq!(vat.as_deref(), Some("4510"));
    assert_eq!(sales.as_deref(), Some("VER"));
    assert_eq!(bank.as_deref(), Some("5500"));
    let (vat_number, country): (String, String) = sqlx::query_as(
        "SELECT o.vat_number, a.country_code FROM owner_profile o JOIN address a ON a.id = o.billing_address",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (vat_number.as_str(), country.as_str()),
        ("BE0123456749", "BE")
    );
    let defaults: Vec<String> =
        sqlx::query_scalar("SELECT description FROM taxes WHERE is_default")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(defaults, ["Btw 21%"]);
    let k: Option<String> =
        sqlx::query_scalar("SELECT legal_text FROM taxes WHERE tax_category = 'K'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(k.unwrap().contains("39bis"));

    // Again (a double click, a retry): nothing changes.
    assert_eq!(
        pool.install(&install, sub).await.unwrap(),
        InstallOutcome::AlreadyDone
    );
    assert_eq!(counts(&pool).await, after);
    // Another country is refused once one is set.
    let mut other = install.clone();
    other.country = "HU".into();
    assert_eq!(
        pool.install(&other, sub).await.unwrap(),
        InstallOutcome::HasCountry
    );
    assert_eq!(counts(&pool).await, after);
}
