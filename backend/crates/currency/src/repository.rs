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

//! The tables of the module: `company_currencies`, `currency_rates`,
//! `currency_settings` (migration 20270102100000).

use crate::ecb;
use crate::model::*;
use bigdecimal::BigDecimal;
use chrono::{NaiveDate, Utc};
use obvia::common::error::RepositoryError;
use obvia::tenant::accounting_error::AccountingServiceError as E;
use obvia::tenant::document_currency;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

pub type R<T> = Result<T, E>;

pub const CODE_UNKNOWN: &str = document_currency::CURRENCY_UNKNOWN;
pub const COMPANY_CURRENCY: &str =
    "A vállalkozás pénzneme mindig használható, nem kell bekapcsolni";
pub const DATE_INVALID: &str = "Érvénytelen dátum";
pub const RATE_NOT_FOUND: &str = "Az árfolyam nem található";
pub const SOURCE_INVALID: &str = "Ismeretlen árfolyamforrás";
pub const ACCOUNT_UNUSABLE: &str = "Ez a főkönyvi számla nem könyvelhető";
pub const ECB_NO_COMPANY_RATE: &str = "Az EKB nem közöl árfolyamot a vállalkozás pénznemére";
pub const ECB_FAILED: &str = "Az EKB árfolyamai nem tölthetők le: {0}";

fn db(e: sqlx::Error) -> E {
    E::Repository(RepositoryError::from(e))
}

fn field(name: &str, message: &str) -> E {
    E::Fields(json!({ name: message }))
}

/// The currency code as stored: three capitals of the ISO list.
async fn known(conn: &mut PgConnection, code: &str) -> R<String> {
    let code = code.trim().to_ascii_uppercase();
    let found: Option<String> =
        sqlx::query_scalar("SELECT code::TEXT FROM currencies WHERE code = $1")
            .bind(&code)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    found.ok_or_else(|| field("currency_code", CODE_UNKNOWN))
}

pub async fn currencies(conn: &mut PgConnection) -> R<Vec<Currency>> {
    sqlx::query_as(
        "SELECT c.code::TEXT AS code, c.name::TEXT AS name, c.decimals, c.cash_rounding,
             c.code = company_currency_code() AS company,
             (c.code = company_currency_code() OR a.currency_code IS NOT NULL) AS active,
             r.rate AS last_rate, r.rate_date AS last_rate_date
         FROM currencies c
         LEFT JOIN company_currencies a ON a.currency_code = c.code
         LEFT JOIN LATERAL (
             SELECT rate, rate_date FROM currency_rates x
             WHERE x.currency_code = c.code ORDER BY rate_date DESC LIMIT 1
         ) r ON TRUE
         ORDER BY (c.code = company_currency_code()) DESC, (a.currency_code IS NOT NULL) DESC, c.code",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

pub async fn activate(conn: &mut PgConnection, code: &str, sub: Uuid) -> R<Vec<Currency>> {
    let code = known(conn, code).await?;
    if code == document_currency::company_currency(conn).await? {
        return Err(field("currency_code", COMPANY_CURRENCY));
    }
    // Documents are kept in currencies of two decimals (docs/currency.md).
    if document_currency::decimals(conn, &code).await? != Some(2) {
        return Err(field(
            "currency_code",
            document_currency::DECIMALS_UNSUPPORTED,
        ));
    }
    sqlx::query(
        "INSERT INTO company_currencies (currency_code, created_by_id) VALUES ($1, $2)
         ON CONFLICT DO NOTHING",
    )
    .bind(&code)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    currencies(conn).await
}

/// Switches a currency off for new documents; documents and rates stay.
pub async fn deactivate(conn: &mut PgConnection, code: &str) -> R<Vec<Currency>> {
    let code = known(conn, code).await?;
    sqlx::query("DELETE FROM company_currencies WHERE currency_code = $1")
        .bind(&code)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    currencies(conn).await
}

pub async fn rates(conn: &mut PgConnection, query: &RatesQuery) -> R<Vec<Rate>> {
    let code = query
        .currency_code
        .as_deref()
        .map(|c| c.trim().to_ascii_uppercase())
        .filter(|c| !c.is_empty());
    sqlx::query_as(
        "SELECT id, currency_code::TEXT AS currency_code, rate_date, rate, source, updated_at
         FROM currency_rates WHERE ($1::TEXT IS NULL OR currency_code = $1)
         ORDER BY rate_date DESC, currency_code LIMIT $2",
    )
    .bind(code)
    .bind(query.limit.unwrap_or(100).clamp(1, 1000))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Saves a typed rate (Odoo: a line of the currency's rates); it replaces
/// a rate of the ECB of that day.
pub async fn save_rate(conn: &mut PgConnection, input: &RateInput, sub: Uuid) -> R<Rate> {
    let code = known(conn, &input.currency_code).await?;
    if code == document_currency::company_currency(conn).await? {
        return Err(field("currency_code", COMPANY_CURRENCY));
    }
    let date = NaiveDate::parse_from_str(input.rate_date.trim(), "%Y-%m-%d")
        .map_err(|_| field("rate_date", DATE_INVALID))?;
    let rate = match document_currency::parse_rate(&input.rate) {
        Ok(Some(rate)) => rate,
        Ok(None) => return Err(field("rate", document_currency::RATE_INVALID)),
        Err(message) => return Err(field("rate", message)),
    };
    upsert(conn, &code, date, &rate, "manual", Some(sub)).await?;
    sqlx::query_as(
        "SELECT id, currency_code::TEXT AS currency_code, rate_date, rate, source, updated_at
         FROM currency_rates WHERE currency_code = $1 AND rate_date = $2",
    )
    .bind(&code)
    .bind(date)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

/// Writes a rate; a rate of the ECB never replaces a typed one. Returns
/// whether a row was written or changed.
async fn upsert(
    conn: &mut PgConnection,
    code: &str,
    date: NaiveDate,
    rate: &BigDecimal,
    source: &str,
    sub: Option<Uuid>,
) -> R<bool> {
    let done = sqlx::query(
        "INSERT INTO currency_rates (currency_code, rate_date, rate, source, created_by_id)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (currency_code, rate_date) DO UPDATE
         SET rate = EXCLUDED.rate, source = EXCLUDED.source,
             created_by_id = EXCLUDED.created_by_id, updated_at = now()
         WHERE (EXCLUDED.source = 'manual' OR currency_rates.source = 'ecb')
           AND (currency_rates.rate <> EXCLUDED.rate OR currency_rates.source <> EXCLUDED.source)",
    )
    .bind(code)
    .bind(date)
    .bind(rate)
    .bind(source)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(done.rows_affected() > 0)
}

/// Deletes a rate; documents keep the rate they were made with, the
/// history keeps the deleted one.
pub async fn delete_rate(conn: &mut PgConnection, id: Uuid, sub: Uuid) -> R<()> {
    sqlx::query("SELECT set_config('obvia.user_id', $1, true)")
        .bind(sub.to_string())
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let done = sqlx::query("DELETE FROM currency_rates WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    if done.rows_affected() == 0 {
        return Err(E::Rule(RATE_NOT_FOUND));
    }
    Ok(())
}

/// The last rate on or before `on`, with its day. The company currency
/// is 1 on every day.
pub async fn rate_on(
    conn: &mut PgConnection,
    code: &str,
    on: NaiveDate,
) -> R<Option<(BigDecimal, NaiveDate)>> {
    if code == document_currency::company_currency(conn).await? {
        return Ok(Some((BigDecimal::from(1), on)));
    }
    sqlx::query_as(
        "SELECT rate, rate_date FROM currency_rates
         WHERE currency_code = $1 AND rate_date <= $2
         ORDER BY rate_date DESC LIMIT 1",
    )
    .bind(code)
    .bind(on)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

pub async fn rate_for_document(
    conn: &mut PgConnection,
    query: &RateOnQuery,
    today: NaiveDate,
) -> R<RateOn> {
    let code = known(conn, &query.currency_code).await?;
    let date = query.date.unwrap_or(today);
    let found = rate_on(conn, &code, date).await?;
    Ok(RateOn {
        decimals: document_currency::decimals(conn, &code).await?.unwrap_or(2),
        currency_code: code,
        date,
        rate_date: found.as_ref().map(|(_, d)| *d),
        rate: found.map(|(r, _)| r),
    })
}

pub async fn settings(conn: &mut PgConnection) -> R<Settings> {
    let mut settings: Settings = sqlx::query_as(
        "SELECT rate_source, auto_fetch, gain_account_id, loss_account_id, last_fetch_at,
             last_fetch_ok, last_fetch_message, last_rate_date, updated_at
         FROM currency_settings",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    settings.company_currency = document_currency::company_currency(conn).await?;
    let pack = obvia::countries::pack_for(conn).await?;
    if let Some(rules) = pack.currency_rules() {
        settings.suggested_rate_source = Some(rules.rate_source.clone());
        if let Some(accounts) = &rules.accounts {
            settings.suggested_gain_account = Some(accounts.gain.clone());
            settings.suggested_loss_account = Some(accounts.loss.clone());
        }
    }
    Ok(settings)
}

async fn usable_account(conn: &mut PgConnection, id: Option<Uuid>, name: &str) -> R<()> {
    let Some(id) = id else { return Ok(()) };
    let ok: Option<bool> = sqlx::query_scalar(
        "SELECT is_active AND allows_posting FROM accounting_accounts WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if ok != Some(true) {
        return Err(field(name, ACCOUNT_UNUSABLE));
    }
    Ok(())
}

pub async fn save_settings(conn: &mut PgConnection, input: &SettingsInput) -> R<Settings> {
    if !obvia::countries::currency::RATE_SOURCES.contains(&input.rate_source.as_str()) {
        return Err(field("rate_source", SOURCE_INVALID));
    }
    usable_account(conn, input.gain_account_id, "gain_account_id").await?;
    usable_account(conn, input.loss_account_id, "loss_account_id").await?;
    sqlx::query(
        "UPDATE currency_settings SET rate_source = $1, auto_fetch = $2, gain_account_id = $3,
             loss_account_id = $4, updated_at = now()",
    )
    .bind(&input.rate_source)
    .bind(input.auto_fetch && input.rate_source == "ecb")
    .bind(input.gain_account_id)
    .bind(input.loss_account_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    settings(conn).await
}

/// The account with this code of the chart, if it can be posted on.
pub async fn account_by_code(conn: &mut PgConnection, code: &str) -> R<Option<Uuid>> {
    sqlx::query_scalar(
        "SELECT id FROM accounting_accounts WHERE code = $1 AND is_active AND allows_posting",
    )
    .bind(code)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

/// The gain and loss accounts: those of the settings, else those of the
/// country pack when the chart has them.
pub async fn exchange_accounts(conn: &mut PgConnection) -> R<Option<(Uuid, Uuid)>> {
    let (gain, loss): (Option<Uuid>, Option<Uuid>) =
        sqlx::query_as("SELECT gain_account_id, loss_account_id FROM currency_settings")
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .unwrap_or((None, None));
    if let (Some(gain), Some(loss)) = (gain, loss) {
        return Ok(Some((gain, loss)));
    }
    let pack = obvia::countries::pack_for(conn).await?;
    let Some(codes) = pack.currency_rules().and_then(|r| r.accounts.as_ref()) else {
        return Ok(None);
    };
    let gain = match gain {
        Some(gain) => Some(gain),
        None => account_by_code(conn, &codes.gain).await?,
    };
    let loss = match loss {
        Some(loss) => Some(loss),
        None => account_by_code(conn, &codes.loss).await?,
    };
    Ok(gain.zip(loss))
}

/// Stores the rates of the ECB days for the active currencies, crossed to
/// the company currency. Returns the rates written and the newest day.
pub async fn store_ecb(conn: &mut PgConnection, days: &[ecb::Day]) -> R<FetchResult> {
    let company = document_currency::company_currency(conn).await?;
    let wanted: Vec<String> =
        sqlx::query_scalar("SELECT currency_code::TEXT FROM company_currencies ORDER BY 1")
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
    let mut written = 0;
    let mut newest = None;
    for day in days {
        let Some(rates) = ecb::cross(day, &company, &wanted) else {
            return Err(E::Rule(ECB_NO_COMPANY_RATE));
        };
        for (code, rate) in rates {
            if upsert(conn, &code, day.date, &rate, "ecb", None).await? {
                written += 1;
            }
        }
        newest = newest.max(Some(day.date));
    }
    let rate_date = newest.unwrap_or_else(|| Utc::now().date_naive());
    Ok(FetchResult { written, rate_date })
}

/// Notes the outcome of a fetch in the settings.
pub async fn note_fetch(conn: &mut PgConnection, outcome: &Result<FetchResult, String>) -> R<()> {
    let (ok, message, date) = match outcome {
        Ok(result) => (true, String::new(), Some(result.rate_date)),
        Err(e) => (false, e.chars().take(500).collect(), None),
    };
    sqlx::query(
        "UPDATE currency_settings SET last_fetch_at = now(), last_fetch_ok = $1,
             last_fetch_message = $2, last_rate_date = coalesce($3, last_rate_date)",
    )
    .bind(ok)
    .bind(message)
    .bind(date)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}
