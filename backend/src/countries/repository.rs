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

//! The company's country, for the services and the middleware that need its
//! pack.

use crate::common::error::RepositoryResult;
use crate::countries::onboarding::{Install, InstallOutcome, OnboardingState};
use crate::countries::small_business::{self as sb, Setting, Switch, SwitchPlan};
use async_trait::async_trait;
use bigdecimal::BigDecimal;
#[cfg(test)]
use mockall::automock;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

#[cfg_attr(test, automock)]
#[async_trait]
pub trait CountriesRepository: Send + Sync {
    /// The company's country: stored, else derived; `None` when unknown.
    async fn company_country(&self) -> RepositoryResult<Option<String>>;
    /// Whether the country is stored, and chosen or derived. A company
    /// without a stored country whose country can be derived gets it stored
    /// as derived, to confirm.
    async fn onboarding_state(&self) -> RepositoryResult<OnboardingState>;
    /// The stored country and whether it was derived (not yet confirmed).
    async fn stored_country(&self) -> RepositoryResult<Option<(String, bool)>>;
    /// A derived (unconfirmed) country follows the corrected owner profile.
    async fn update_derived_country(&self, country: &str) -> RepositoryResult<()>;
    /// The owner confirms the derived country.
    async fn confirm_country(&self) -> RepositoryResult<()>;
    /// Install a pack for a new company, in one transaction.
    async fn install(&self, install: &Install, sub: Uuid) -> RepositoryResult<InstallOutcome>;
    /// The small business exemption setting, the turnover of `year` that
    /// counts towards the limit (for a company in `country`) and what the
    /// books cover.
    async fn small_business(
        &self,
        year: i32,
        country: String,
    ) -> RepositoryResult<(Setting, BigDecimal, sb::Books)>;
    /// The small business exemption setting (off when never set).
    async fn small_business_setting(&self) -> RepositoryResult<Setting>;
    /// Turn the small business exemption on or off for a company in
    /// `country` (its pack gives the limit): the periods change by the
    /// rules of [`sb::plan`], in one transaction.
    async fn switch_small_business(
        &self,
        switch: Switch,
        country: Option<String>,
        sub: Uuid,
    ) -> RepositoryResult<SwitchPlan>;
}

#[async_trait]
impl CountriesRepository for PgPool {
    async fn small_business(
        &self,
        year: i32,
        country: String,
    ) -> RepositoryResult<(Setting, BigDecimal, sb::Books)> {
        let mut conn = self.acquire().await?;
        let setting = sb::setting_on(&mut conn).await?;
        let turnover = sb::turnover_on(&mut conn, year, &country, None).await?;
        let books = sb::books_on(&mut conn).await?;
        Ok((setting, turnover, books))
    }

    async fn small_business_setting(&self) -> RepositoryResult<Setting> {
        let mut conn = self.acquire().await?;
        sb::setting_on(&mut conn).await
    }

    async fn switch_small_business(
        &self,
        switch: Switch,
        country: Option<String>,
        sub: Uuid,
    ) -> RepositoryResult<SwitchPlan> {
        let pack = crate::countries::pack_of(country.as_deref());
        let mut tx = self.begin().await?;
        let plan = sb::switch(&mut tx, pack, &switch, crate::countries::eu::today(), sub).await?;
        tx.commit().await?;
        Ok(plan)
    }

    async fn company_country(&self) -> RepositoryResult<Option<String>> {
        let mut conn = self.acquire().await?;
        super::company_country(&mut conn).await
    }

    async fn onboarding_state(&self) -> RepositoryResult<OnboardingState> {
        let mut conn = self.acquire().await?;
        state(&mut conn).await
    }

    async fn stored_country(&self) -> RepositoryResult<Option<(String, bool)>> {
        Ok(
            sqlx::query_as("SELECT country_code, derived FROM company_country WHERE id")
                .fetch_optional(self)
                .await?,
        )
    }

    async fn update_derived_country(&self, country: &str) -> RepositoryResult<()> {
        sqlx::query(
            "UPDATE company_country SET country_code = $1, updated_at = now()
             WHERE id AND derived AND country_code <> $1",
        )
        .bind(country)
        .execute(self)
        .await?;
        Ok(())
    }

    async fn confirm_country(&self) -> RepositoryResult<()> {
        sqlx::query(
            "UPDATE company_country SET derived = false, updated_at = now() WHERE id AND derived",
        )
        .execute(self)
        .await?;
        Ok(())
    }

    async fn install(&self, install: &Install, sub: Uuid) -> RepositoryResult<InstallOutcome> {
        let mut tx = self.begin().await?;
        let outcome = install_in(&mut tx, install, sub).await?;
        if matches!(outcome, InstallOutcome::Installed { .. }) {
            tx.commit().await?;
        }
        Ok(outcome)
    }
}

/// The state of the company. Without a stored country:
///
/// - a country derived from the owner profile is stored as derived, to
///   confirm, when the company has data or no pack can be chosen for that
///   country (a company of a country without a pack keeps the legacy pack);
/// - an empty company whose country has a pack gets the onboarding, which
///   installs that pack;
/// - a company with data and no country works on as before (legacy).
pub async fn state(conn: &mut PgConnection) -> RepositoryResult<OnboardingState> {
    let derived: Option<bool> = sqlx::query_scalar("SELECT derived FROM company_country WHERE id")
        .fetch_optional(&mut *conn)
        .await?;
    match derived {
        Some(true) => return Ok(OnboardingState::Confirm),
        Some(false) => return Ok(OnboardingState::Done),
        None => {}
    }
    let country = super::company_country(conn).await?;
    let data = has_data(conn).await?;
    Ok(match country {
        Some(country) if data || !super::pack(&country).selectable() => {
            sqlx::query(
                "INSERT INTO company_country (country_code, derived) VALUES ($1, true)
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind(&country)
            .execute(&mut *conn)
            .await?;
            OnboardingState::Confirm
        }
        None if data => OnboardingState::Legacy,
        _ => OnboardingState::Needed,
    })
}

/// Whether the company has taxes, accounts, journals, entries or invoices:
/// then no pack is installed on top of them.
pub async fn has_data(conn: &mut PgConnection) -> RepositoryResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM taxes)
             OR EXISTS (SELECT 1 FROM accounting_accounts)
             OR EXISTS (SELECT 1 FROM accounting_journals)
             OR EXISTS (SELECT 1 FROM accounting_entries)
             OR EXISTS (SELECT 1 FROM invoices)
             OR EXISTS (SELECT 1 FROM purchase_invoices)",
    )
    .fetch_one(&mut *conn)
    .await?)
}

/// The invoicing setting column of an account setting of a pack.
fn setting_column(setting: &str) -> Option<&'static str> {
    Some(match setting {
        "receivable" => "receivable_account_id",
        "revenue" => "revenue_account_id",
        "vat" => "vat_account_id",
        "payable" => "payable_account_id",
        "deductible_vat" => "deductible_vat_account_id",
        "suspense" => "suspense_account_id",
        "vat_settlement_payable" => "vat_settlement_payable_account_id",
        "vat_settlement_recoverable" => "vat_settlement_recoverable_account_id",
        _ => return None,
    })
}

/// Onboarding in the caller's transaction. Every step only adds what is
/// missing, so the same install twice gives the same company.
pub async fn install_in(
    conn: &mut PgConnection,
    install: &Install,
    sub: Uuid,
) -> RepositoryResult<InstallOutcome> {
    // One onboarding at a time; a second one waits and then sees the first.
    sqlx::query("LOCK TABLE company_country IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *conn)
        .await?;
    let stored: Option<(String, bool)> =
        sqlx::query_as("SELECT country_code, derived FROM company_country WHERE id")
            .fetch_optional(&mut *conn)
            .await?;
    match stored {
        Some((country, false)) if country == install.country => {
            return Ok(InstallOutcome::AlreadyDone);
        }
        Some(_) => return Ok(InstallOutcome::HasCountry),
        None => {}
    }
    // Never on top of existing data: the taxes would come twice (no unique
    // key), the invoicing language and settings would change.
    if has_data(conn).await? {
        return Ok(InstallOutcome::HasData);
    }

    let accounts = crate::tenant::accounts::repository::insert_missing_accounts(
        conn,
        install.accounts.clone(),
        sub,
    )
    .await?;
    let mut journals = crate::tenant::journals::repository::insert_default_journals(
        conn,
        install.journals.clone(),
        sub,
    )
    .await?;
    if let Some(bank) = &install.bank_journal {
        journals += sqlx::query(
            "INSERT INTO accounting_journals (code, name, journal_type, account_id, iban, created_by_id)
             SELECT $1, $2, 'financial', a.id, $4, $5
             FROM accounting_accounts a
             WHERE a.code = $3 AND a.allows_posting AND a.is_active
               AND NOT EXISTS (SELECT 1 FROM accounting_journals WHERE iban = $4)
             ON CONFLICT (code) DO NOTHING",
        )
        .bind(&bank.code)
        .bind(&bank.name)
        .bind(&bank.account_code)
        .bind(&bank.iban)
        .bind(sub)
        .execute(&mut *conn)
        .await?
        .rows_affected();
    }
    let mut taxes = 0;
    for tax in &install.taxes {
        taxes += sqlx::query(
            "INSERT INTO taxes (rate, description, country_code, tax_category, is_rate_applicable,
                 legal_text, is_default, status, created_by_id, exemption_reason_code)
             SELECT $1, $2, $3, $4, $1 IS NOT NULL, $5,
                 $6 AND NOT EXISTS (SELECT 1 FROM taxes WHERE is_default AND deleted_at IS NULL),
                 'active', $7, $8
             ON CONFLICT DO NOTHING",
        )
        .bind(&tax.rate)
        .bind(&tax.description)
        .bind(&install.country)
        .bind(&tax.category)
        .bind(&tax.legal_text)
        .bind(tax.is_default)
        .bind(sub)
        .bind(&tax.exemption_reason_code)
        .execute(&mut *conn)
        .await?
        .rows_affected();
    }
    // Settings only where still empty: the owner may have set them.
    for (setting, code) in &install.settings_accounts {
        let Some(column) = setting_column(setting) else {
            continue;
        };
        // Security: the column comes from the fixed list above.
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE invoicing_settings SET {column} = coalesce({column},
                 (SELECT id FROM accounting_accounts
                  WHERE code = $1 AND allows_posting AND is_active))"
        )))
        .bind(code)
        .execute(&mut *conn)
        .await?;
    }
    sqlx::query(
        "UPDATE invoicing_settings SET
             language = $1,
             iban = coalesce($2, iban),
             sales_journal_id = coalesce(sales_journal_id,
                 (SELECT id FROM accounting_journals WHERE journal_type = 'sale' AND is_active
                  ORDER BY created_at, code LIMIT 1)),
             purchase_journal_id = coalesce(purchase_journal_id,
                 (SELECT id FROM accounting_journals WHERE journal_type = 'purchase' AND is_active
                  ORDER BY created_at, code LIMIT 1))",
    )
    .bind(&install.language)
    .bind(&install.iban)
    .execute(&mut *conn)
    .await?;
    crate::tenant::owner_profile::repository::update_owner_profile(
        conn,
        &install.owner_profile,
        sub,
    )
    .await?;
    sqlx::query("INSERT INTO company_country (country_code, derived) VALUES ($1, false)")
        .bind(&install.country)
        .execute(&mut *conn)
        .await?;
    Ok(InstallOutcome::Installed {
        accounts,
        journals,
        taxes,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::common::tests::MockAppState;
    use std::sync::Arc;

    /// The company of the mocked tenant is in `country`.
    pub fn with_country(state: &mut MockAppState, country: Option<&str>) {
        let country = country.map(str::to_string);
        let stored = country.clone().map(|c| (c, false));
        let mut repo = MockCountriesRepository::new();
        repo.expect_company_country()
            .returning(move || Ok(country.clone()));
        repo.expect_onboarding_state()
            .returning(|| Ok(OnboardingState::Done));
        repo.expect_stored_country()
            .returning(move || Ok(stored.clone()));
        repo.expect_small_business_setting()
            .returning(|| Ok(Setting::default()));
        let repo = Arc::new(repo);
        state
            .expect_countries_repo()
            .returning(move |_| Ok(repo.clone()));
    }
}
