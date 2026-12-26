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

//! Legal retention (backlog 17, decision 11 and decision 35 in
//! `docs/country-pack.md`, approved by the owner on 26 Dec 2026; the
//! accountant to confirm the Belgian 7 to 10 years and the Hungarian
//! start): what the law says must be kept is not
//! destroyed before the end of its period.
//!
//! | Data | How it is kept |
//! |---|---|
//! | a company (its database) | [`check_company_delete`]: refused until the period of its last posted fiscal year and its last final document has ended |
//! | posted entries and their lines, closed fiscal years, final invoices and purchase invoices with their lines and attachments, closed VAT returns | never deleted or changed (row triggers since the first migrations); `TRUNCATE` refused while they exist (migration `20270101090000_retention`) |
//! | audit rows (`access_audit`, `payment_events`, `followup_events`, `instance_audit`) | append-only: no update, delete or truncate |
//!
//! The periods come from the country pack ([`crate::countries::CountryPack::retention`]);
//! a company whose pack has no rule (unknown country, a country without a
//! pack) gets the longest period of the packs in the build, and is not
//! deleted at all when no pack has one. Audit rows alone do not keep a
//! company: every company has some from the day it is made.

pub mod repository;

use crate::countries::retention::{BOOKS, DOCUMENTS, RetentionRule};
use chrono::NaiveDate;

/// The refusal of a company delete within the period.
pub const COMPANY_KEPT: &str = "A cég a törvényes megőrzési idő végéig nem törölhető: a könyvelést és a végleges bizonylatokat meg kell őrizni";

/// What a company holds that the law keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// The company's country ("" or `None`: unknown).
    pub country: Option<String>,
    /// The last day of the latest fiscal year with a posted entry.
    pub last_books_year_end: Option<NaiveDate>,
    /// The date of the latest final invoice, credit note or purchase
    /// invoice.
    pub last_document_date: Option<NaiveDate>,
}

/// Whether the company may be deleted on a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing is kept any longer.
    Free,
    /// Kept until this day (the first day it may be deleted); `None`: no
    /// pack in the build has a period, so it is kept.
    Kept(Option<NaiveDate>),
}

/// The rule of `key` for a company of `country` on `on`: its pack's, else
/// the longest of every pack.
pub fn rule(country: &str, key: &str, on: NaiveDate) -> Option<RetentionRule> {
    let own = crate::countries::pack(country)
        .retention(on)
        .into_iter()
        .find(|r| r.key == key)
        .map(|r| r.value.clone());
    own.or_else(|| {
        crate::countries::packs()
            .into_iter()
            .flat_map(|p| p.retention(on))
            .filter(|r| r.key == key)
            .map(|r| r.value.clone())
            .max_by_key(|r| r.years)
    })
}

/// Whether a company with these facts may be deleted on `today`.
pub fn verdict(facts: &Facts, today: NaiveDate) -> Verdict {
    let country = facts.country.as_deref().unwrap_or_default();
    let mut until: Option<NaiveDate> = None;
    for (key, date) in [
        (BOOKS, facts.last_books_year_end),
        (DOCUMENTS, facts.last_document_date),
    ] {
        let Some(date) = date else { continue };
        let Some(end) = rule(country, key, today).and_then(|r| r.kept_until(date)) else {
            return Verdict::Kept(None);
        };
        until = until.max(Some(end));
    }
    match until {
        Some(end) if today < end => Verdict::Kept(Some(end)),
        _ => Verdict::Free,
    }
}

/// The verdict on a company delete today, from its database.
pub async fn check_company_delete(
    repo: &(dyn repository::RetentionRepository + Send + Sync),
    today: NaiveDate,
) -> crate::common::error::RepositoryResult<Verdict> {
    Ok(verdict(&repo.facts().await?, today))
}

/// The outcome of the break-glass delete of a company without database.
#[derive(Debug, PartialEq, Eq)]
pub enum MissingDatabaseDelete {
    /// Marked deleted and logged in the instance audit.
    Deleted,
    /// No such company, or already deleted.
    NotFound,
    /// Its database exists: the ordinary delete applies, with the
    /// retention check (an unreachable database is no reason to skip it).
    DatabaseExists,
    /// A company on its own database server: whether the database exists
    /// cannot be seen from here.
    SelfHosted,
}

/// The way out for the systeembeheerder when a company cannot be deleted
/// because its database was never made (a failed creation): the ordinary
/// delete refuses, since it cannot read what the company keeps. Allowed
/// only when its database (`tenants.db_name`) does not exist on the
/// server of the main database; the company is marked deleted (nothing is dropped) and the
/// instance audit records it with the operator. The command line:
/// `obvia_cli access delete-company-without-database --tenant <id>`.
pub async fn delete_company_without_database(
    main: &sqlx::PgPool,
    tenant_id: uuid::Uuid,
    operator: Option<&str>,
) -> crate::common::error::RepositoryResult<MissingDatabaseDelete> {
    let mut tx = main.begin().await?;
    let tenant: Option<(bool, String)> = sqlx::query_as(
        "SELECT is_self_hosted, db_name FROM tenants
         WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((self_hosted, name)) = tenant else {
        return Ok(MissingDatabaseDelete::NotFound);
    };
    if self_hosted {
        return Ok(MissingDatabaseDelete::SelfHosted);
    }
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)")
            .bind(&name)
            .fetch_one(&mut *tx)
            .await?;
    if exists {
        return Ok(MissingDatabaseDelete::DatabaseExists);
    }
    sqlx::query("UPDATE tenants SET deleted_at = now() WHERE id = $1")
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO instance_audit (actor_kind, event, tenant_id, detail)
         VALUES ('cli', 'company_deleted_no_database', $1, $2)",
    )
    .bind(tenant_id)
    .bind(serde_json::json!({"operator": operator, "database": name}))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(MissingDatabaseDelete::Deleted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn on(d: &str) -> NaiveDate {
        d.parse().unwrap()
    }

    fn facts(country: &str, books: Option<&str>, document: Option<&str>) -> Facts {
        Facts {
            country: Some(country.to_string()),
            last_books_year_end: books.map(on),
            last_document_date: document.map(on),
        }
    }

    #[test]
    fn a_company_without_kept_data_may_go() {
        assert_eq!(
            verdict(&facts("BE", None, None), on("2026-12-26")),
            Verdict::Free
        );
        assert_eq!(verdict(&Facts::default(), on("2026-12-26")), Verdict::Free);
    }

    #[cfg(feature = "be")]
    #[test]
    fn belgium_keeps_ten_years_from_the_first_of_january_after() {
        let today = on("2026-12-26");
        assert_eq!(
            verdict(&facts("BE", Some("2025-12-31"), Some("2026-03-01")), today),
            Verdict::Kept(Some(on("2037-01-01")))
        );
        // The latest of books and documents counts.
        assert_eq!(
            verdict(&facts("BE", Some("2014-12-31"), Some("2016-06-30")), today),
            Verdict::Kept(Some(on("2027-01-01")))
        );
        assert_eq!(
            verdict(&facts("BE", Some("2014-12-31"), Some("2015-06-30")), today),
            Verdict::Free
        );
        // The last day of the period still keeps; the first day after frees.
        let year = facts("BE", Some("2016-12-31"), None);
        assert_eq!(
            verdict(&year, on("2026-12-31")),
            Verdict::Kept(Some(on("2027-01-01")))
        );
        assert_eq!(verdict(&year, on("2027-01-01")), Verdict::Free);
    }

    #[cfg(feature = "hu")]
    #[test]
    fn hungary_keeps_eight_years() {
        assert_eq!(
            verdict(&facts("HU", Some("2020-12-31"), None), on("2026-12-26")),
            Verdict::Kept(Some(on("2029-01-01")))
        );
        assert_eq!(
            verdict(&facts("HU", Some("2017-12-31"), None), on("2026-12-26")),
            Verdict::Free
        );
    }

    /// A company of a country without a rule (or of no known country)
    /// gets the longest period of the packs.
    #[cfg(all(feature = "be", feature = "hu"))]
    #[test]
    fn without_a_rule_the_longest_period_applies() {
        for country in ["", "FR", "ZZ"] {
            assert_eq!(
                verdict(&facts(country, Some("2020-12-31"), None), on("2026-12-26")),
                Verdict::Kept(Some(on("2031-01-01"))),
                "{country}"
            );
        }
    }
}

#[cfg(test)]
mod db_tests;
