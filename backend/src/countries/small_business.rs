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

//! The small business exemption (VAT directive 2006/112/EC art. 284; the
//! Dutch KOR, Wet OB art. 25a): a pack gives the yearly limit and the
//! mention on the invoice; the company switches it on from a date. While it
//! is on, a sales invoice or credit note carries no VAT (every line exempt,
//! category E) and the pack's mention, and an invoice that would bring the
//! year's domestic turnover over the limit is refused: the supply that
//! crosses it is taxed (Wet OB art. 25a lid 9).

use crate::common::error::RepositoryResult;
use crate::countries::dated::Dated;
use bigdecimal::{BigDecimal, Zero};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use std::collections::BTreeMap;
use std::str::FromStr;

/// The exemption of a pack (`countries/<cc>/small_business.json`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SmallBusinessExemption {
    /// The yearly domestic turnover limit, in the pack's currency.
    pub limit: String,
    /// The mention on the invoice per language (nl, fr, en, hu).
    pub mention: BTreeMap<String, String>,
}

impl SmallBusinessExemption {
    pub fn limit(&self) -> BigDecimal {
        BigDecimal::from_str(&self.limit).unwrap_or_default()
    }

    /// The mention in `language`, else in the first language there is.
    pub fn mention_in(&self, language: &str) -> String {
        self.mention
            .get(language)
            .or_else(|| self.mention.values().next())
            .cloned()
            .unwrap_or_default()
    }
}

/// The company's setting.
#[derive(
    Clone, Debug, Default, PartialEq, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema,
)]
pub struct Setting {
    pub enabled: bool,
    /// The first day the exemption applies.
    pub start_date: Option<NaiveDate>,
}

impl Setting {
    /// Whether the exemption applies to a document of `date`.
    pub fn applies_on(&self, date: NaiveDate) -> bool {
        self.enabled && self.start_date.is_some_and(|start| start <= date)
    }
}

/// What finalizing a sales document under the exemption gives.
#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    /// The exemption does not apply (no scheme in the pack, off, or before
    /// its start).
    NotApplicable,
    /// It applies: print this mention.
    Exempt(String),
    /// A line is not exempt (category other than E) or there is VAT.
    VatOnDocument,
    /// The invoice brings the year's turnover over the limit.
    LimitCrossed,
}

/// The facts of a sales document for [`check`].
pub struct DocumentFacts<'a> {
    pub date: NaiveDate,
    pub language: &'a str,
    pub credit_note: bool,
    /// The VAT categories of its lines.
    pub categories: &'a [String],
    pub total_vat: &'a BigDecimal,
    pub net: &'a BigDecimal,
    /// The domestic turnover of the year before this document.
    pub turnover_before: &'a BigDecimal,
}

/// Whether a document may be finalized under the exemption, and its mention.
pub fn check(
    scheme: Option<&Dated<SmallBusinessExemption>>,
    setting: &Setting,
    facts: &DocumentFacts,
) -> Check {
    let Some(scheme) = scheme else {
        return Check::NotApplicable;
    };
    if !setting.applies_on(facts.date) {
        return Check::NotApplicable;
    }
    if !facts.total_vat.is_zero() || facts.categories.iter().any(|c| c != "E") {
        return Check::VatOnDocument;
    }
    if !facts.credit_note && facts.turnover_before + facts.net > scheme.value.limit() {
        return Check::LimitCrossed;
    }
    Check::Exempt(scheme.value.mention_in(facts.language))
}

/// Whether the company is under the exemption on `on`: its pack has the
/// scheme and the setting applies. A company under the Dutch KOR files no
/// VAT return.
pub async fn applies(
    conn: &mut PgConnection,
    pack: &dyn crate::countries::CountryPack,
    on: NaiveDate,
) -> RepositoryResult<bool> {
    if pack.small_business_exemption(on).is_none() {
        return Ok(false);
    }
    Ok(setting_on(conn).await?.applies_on(on))
}

/// A VAT return is refused under the exemption.
pub const NO_VAT_RETURN: &str =
    "Kisvállalkozói mentesség (KOR) alatt nincs áfabevallás: kapcsolja ki a mentességet";

/// The draft sales document `id` at finalize, for the company's `pack`:
/// its lines' VAT categories, the setting and the year's domestic turnover
/// before it, then [`check`].
pub async fn check_document(
    conn: &mut PgConnection,
    pack: &dyn crate::countries::CountryPack,
    id: uuid::Uuid,
    totals: DocumentTotals<'_>,
) -> RepositoryResult<Check> {
    let Some(scheme) = pack.small_business_exemption(totals.date) else {
        return Ok(Check::NotApplicable);
    };
    let setting = setting_on(&mut *conn).await?;
    if !setting.applies_on(totals.date) {
        return Ok(Check::NotApplicable);
    }
    let categories: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT t.tax_category FROM invoice_lines l JOIN taxes t ON t.id = l.tax_id
         WHERE l.invoice_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let turnover_before =
        turnover_on(&mut *conn, year_of(totals.date), pack.country(), Some(id)).await?;
    Ok(check(
        Some(scheme),
        &setting,
        &DocumentFacts {
            date: totals.date,
            language: totals.language,
            credit_note: totals.credit_note,
            categories: &categories,
            total_vat: totals.total_vat,
            net: totals.net,
            turnover_before: &turnover_before,
        },
    ))
}

/// What [`check_document`] needs of the document itself.
pub struct DocumentTotals<'a> {
    pub date: NaiveDate,
    pub language: &'a str,
    pub credit_note: bool,
    pub total_vat: &'a BigDecimal,
    pub net: &'a BigDecimal,
}

pub const VAT_UNDER_EXEMPTION: &str =
    "Kisvállalkozói mentesség (KOR): a számla minden sora áfamentes (E kategória) kell legyen";
pub const LIMIT_CROSSED: &str = "Ez a számla átlépi a kisvállalkozói mentesség (KOR) éves határát: kapcsolja ki a mentességet, és állítsa ki a számlát áfával";
pub const START_DATE_REQUIRED: &str = "Adja meg a mentesség kezdőnapját";
pub const NO_EXEMPTION_IN_PACK: &str = "A cég országában nincs kisvállalkozói mentesség";

/// The company's setting (off when never set).
pub async fn setting_on(conn: &mut PgConnection) -> RepositoryResult<Setting> {
    Ok(sqlx::query_as::<_, Setting>(
        "SELECT enabled, start_date FROM small_business_exemption WHERE id",
    )
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or_default())
}

pub async fn save_setting(conn: &mut PgConnection, setting: &Setting) -> RepositoryResult<()> {
    sqlx::query(
        "INSERT INTO small_business_exemption (id, enabled, start_date) VALUES (true, $1, $2)
         ON CONFLICT (id) DO UPDATE SET enabled = $1, start_date = $2, updated_at = now()",
    )
    .bind(setting.enabled)
    .bind(setting.start_date)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The domestic turnover of a calendar year: the net of the final invoices
/// minus the final credit notes whose customer is in `country` (or has no
/// country), leaving out the document `except`.
pub async fn turnover_on(
    conn: &mut PgConnection,
    year: i32,
    country: &str,
    except: Option<uuid::Uuid>,
) -> RepositoryResult<BigDecimal> {
    let sum: Option<BigDecimal> = sqlx::query_scalar(
        "SELECT sum(CASE WHEN kind = 'credit_note' THEN -total_net ELSE total_net END)
         FROM invoices
         WHERE status = 'final' AND extract(year FROM invoice_date) = $1
           AND coalesce(nullif(customer #>> '{address_parts,country_code}', ''), $2) = $2
           AND ($3::uuid IS NULL OR id <> $3)",
    )
    .bind(year)
    .bind(country)
    .bind(except)
    .fetch_one(&mut *conn)
    .await?;
    Ok(sum.unwrap_or_default().with_scale(2))
}

/// What the screen shows: the setting, the limit and the year's turnover.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Status {
    /// Whether the company's pack has the exemption.
    pub available: bool,
    #[serde(flatten)]
    pub setting: Setting,
    pub year: i32,
    /// The limit; `null` without exemption.
    pub limit: Option<String>,
    pub turnover: String,
    /// The limit minus the turnover (negative: crossed).
    pub remaining: Option<String>,
    /// The turnover reached the limit.
    pub limit_reached: bool,
}

pub fn status(
    scheme: Option<&Dated<SmallBusinessExemption>>,
    setting: Setting,
    year: i32,
    turnover: BigDecimal,
) -> Status {
    let limit = scheme.map(|s| s.value.limit().with_scale(2));
    let remaining = limit.as_ref().map(|l| (l - &turnover).with_scale(2));
    Status {
        available: scheme.is_some(),
        setting,
        year,
        limit_reached: limit.as_ref().is_some_and(|l| &turnover >= l),
        limit: limit.map(|l| l.to_plain_string()),
        remaining: remaining.map(|r| r.to_plain_string()),
        turnover: turnover.with_scale(2).to_plain_string(),
    }
}

/// The year of a document date.
pub fn year_of(date: NaiveDate) -> i32 {
    date.year()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::countries::dated::Source;
    use pretty_assertions::assert_eq;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn scheme() -> Dated<SmallBusinessExemption> {
        Dated {
            key: "kor".into(),
            valid_from: date("2020-01-01"),
            valid_to: None,
            source: Source {
                law: "test".into(),
                url: None,
                note: None,
            },
            value: SmallBusinessExemption {
                limit: "20000".into(),
                mention: [("nl".to_string(), "KOR".to_string())].into(),
            },
        }
    }

    fn on() -> Setting {
        Setting {
            enabled: true,
            start_date: Some(date("2027-01-01")),
        }
    }

    #[test]
    fn the_exemption_follows_the_setting_and_the_rules() {
        let exempt = vec!["E".to_string()];
        let taxed = vec!["S".to_string()];
        let zero = d("0");
        let facts = |categories, vat, net, before, credit_note, when| DocumentFacts {
            date: date(when),
            language: "nl",
            credit_note,
            categories,
            total_vat: vat,
            net,
            turnover_before: before,
        };
        let s = scheme();
        let hundred = d("100");
        let before = d("19900");
        let more = d("19900.01");
        let vat = d("21");
        let one = d("1");
        let check_with = |setting: &Setting, f: &DocumentFacts| check(Some(&s), setting, f);
        // Off, before the start, or no scheme: not applicable.
        let f = facts(&taxed, &vat, &hundred, &zero, false, "2027-03-01");
        assert_eq!(check_with(&Setting::default(), &f), Check::NotApplicable);
        let f = facts(&taxed, &vat, &hundred, &zero, false, "2026-12-31");
        assert_eq!(check_with(&on(), &f), Check::NotApplicable);
        assert_eq!(check(None, &on(), &f), Check::NotApplicable);
        // On: no VAT, every line exempt.
        let f = facts(&taxed, &zero, &hundred, &zero, false, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::VatOnDocument);
        let f = facts(&exempt, &one, &hundred, &zero, false, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::VatOnDocument);
        let f = facts(&exempt, &zero, &hundred, &before, false, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::Exempt("KOR".into()));
        // The invoice that crosses the limit is refused; a credit note is not.
        let f = facts(&exempt, &zero, &hundred, &more, false, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::LimitCrossed);
        let f = facts(&exempt, &zero, &hundred, &more, true, "2027-03-01");
        assert_eq!(check_with(&on(), &f), Check::Exempt("KOR".into()));
    }

    #[test]
    fn the_status_warns_at_the_limit() {
        let s = scheme();
        let below = status(Some(&s), on(), 2027, d("19999.99"));
        assert!(!below.limit_reached);
        assert_eq!(below.remaining.as_deref(), Some("0.01"));
        assert_eq!(below.limit.as_deref(), Some("20000.00"));
        let at = status(Some(&s), on(), 2027, d("20000"));
        assert!(at.limit_reached);
        let none = status(None, Setting::default(), 2027, d("5"));
        assert!(!none.available && !none.limit_reached);
        assert_eq!(none.limit, None);
        assert_eq!(none.turnover, "5.00");
    }

    #[test]
    fn the_mention_falls_back_to_a_language_there_is() {
        let s = scheme();
        assert_eq!(s.value.mention_in("nl"), "KOR");
        assert_eq!(s.value.mention_in("fr"), "KOR");
    }

    /// The setting, the turnover and the check at finalize, with the Dutch
    /// pack, on a scratch database with all tenant migrations (it commits;
    /// recreate the database before running it again):
    ///
    ///   OBVIA_TEST_DATABASE_URL=postgres://.../obvia_scratch \
    ///     cargo test small_business_on_a_database -- --ignored
    #[tokio::test]
    #[ignore]
    async fn small_business_on_a_database() {
        use crate::tenant::invoices::repository::FinalizeOutcome;
        use crate::tenant::vat_returns::tests::{SEED, TAX_21, finalize_sale, sales_draft};
        let Ok(url) = std::env::var("OBVIA_TEST_DATABASE_URL") else {
            return;
        };
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        sqlx::raw_sql(SEED).execute(&pool).await.unwrap();
        let tax_e = "00000000-0000-0000-0000-0000000000e0";
        sqlx::query(
            "INSERT INTO taxes (id, rate, description, country_code, tax_category, created_by_id)
             VALUES ($1::uuid, 0, 'Vrijgesteld', 'NL', 'E', '00000000-0000-0000-0000-000000000001')",
        )
        .bind(tax_e)
        .execute(&pool)
        .await
        .unwrap();
        let mut conn = pool.acquire().await.unwrap();

        // Off until saved; on needs a start date (the table checks it too).
        assert_eq!(setting_on(&mut conn).await.unwrap(), Setting::default());
        let no_start = Setting {
            enabled: true,
            start_date: None,
        };
        assert!(save_setting(&mut conn, &no_start).await.is_err());
        save_setting(&mut conn, &on()).await.unwrap();
        assert_eq!(setting_on(&mut conn).await.unwrap(), on());

        // A final invoice of 19,900 (its customer has no address: domestic).
        let first = sales_draft(&pool, 901, 1, "2027-02-01", tax_e, "19900.00").await;
        assert_eq!(
            finalize_sale(&pool, first).await.unwrap(),
            FinalizeOutcome::Finalized
        );
        assert_eq!(
            turnover_on(&mut conn, 2027, "NL", None).await.unwrap(),
            d("19900.00")
        );
        assert_eq!(
            turnover_on(&mut conn, 2027, "NL", Some(first))
                .await
                .unwrap(),
            d("0.00")
        );
        assert_eq!(
            turnover_on(&mut conn, 2026, "NL", None).await.unwrap(),
            d("0.00")
        );

        let nl = &crate::countries::nl::Netherlands;
        let totals = |vat, net| DocumentTotals {
            date: date("2027-03-01"),
            language: "nl",
            credit_note: false,
            total_vat: vat,
            net,
        };
        let zero = d("0");
        let hundred = d("100");
        let more = d("100.01");
        let exempt = sales_draft(&pool, 902, 1, "2027-03-01", tax_e, "100.00").await;
        let check = check_document(&mut conn, nl, exempt, totals(&zero, &hundred))
            .await
            .unwrap();
        assert!(matches!(check, Check::Exempt(m) if m.contains("kleineondernemersregeling")));
        let check = check_document(&mut conn, nl, exempt, totals(&zero, &more))
            .await
            .unwrap();
        assert_eq!(check, Check::LimitCrossed);
        let taxed = sales_draft(&pool, 903, 1, "2027-03-01", TAX_21, "100.00").await;
        let check = check_document(&mut conn, nl, taxed, totals(&zero, &hundred))
            .await
            .unwrap();
        assert_eq!(check, Check::VatOnDocument);
        // The Belgian pack has no exemption.
        let be = crate::countries::pack("BE");
        let check = check_document(&mut conn, be, taxed, totals(&zero, &hundred))
            .await
            .unwrap();
        assert_eq!(check, Check::NotApplicable);
    }
}
