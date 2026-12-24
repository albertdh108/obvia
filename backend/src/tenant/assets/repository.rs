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

//! Fixed assets on the company database: settings, asset models, assets
//! and their depreciation board, the posting of the due lines, pause and
//! resume, modify, sell or dispose, the assets from purchase invoices and
//! the asset register. Every function runs in the caller's transaction.

#![allow(clippy::type_complexity)]

use crate::common::error::RepositoryError;
use crate::common::i18n::{tr, tr_format};
use crate::tenant::accounting_error::AccountingServiceError as E;
use crate::tenant::assets::board::{self, Method, Params, Prorata};
use crate::tenant::assets::dto::*;
use crate::tenant::assets::model::*;
use crate::tenant::journal_entries::dto::user_input::JournalEntryLineInput;
use crate::tenant::journal_entries::repository::{GeneratedEntry, post_generated_entry};
use crate::tenant::stock_valuation::engine::money;
use bigdecimal::{BigDecimal, Zero};
use chrono::{Datelike, NaiveDate};
use sqlx::PgConnection;
use uuid::Uuid;

pub type R<T> = Result<T, E>;

/// The entry kind of depreciation, Modify and Sell or Dispose entries: no
/// VAT, so the VAT lock lets them through (they keep their date).
pub const ASSET_KIND: &str = "asset";

fn not_future(date: NaiveDate, today: NaiveDate) -> R<()> {
    if date > today {
        return Err(E::Rule(FUTURE_DATE));
    }
    Ok(())
}

pub const NAME_REQUIRED: &str = "Adja meg a nevet";
pub const DUPLICATE_MODEL: &str = "Ilyen nevű eszközmodell már létezik";
pub const INVALID_METHOD: &str = "Ismeretlen értékcsökkenési módszer vagy időarányosítás";
pub const INVALID_NUMBER: &str = "Érvénytelen szám";
pub const INVALID_DURATION: &str = "Az időtartam legalább egy időszak (havi vagy éves)";
pub const INVALID_VALUES: &str =
    "A maradványérték és a korábbi értékcsökkenés együtt nem haladhatja meg a bekerülési értéket";
pub const DEGRESSIVE_FACTOR: &str = "Adja meg a degresszív kulcsot (0 és 1 között)";
pub const MODEL_IN_USE: &str = "Az eszközmodellt eszközök használják";
pub const NOT_DRAFT: &str = "Csak tervezet módosítható";
pub const NOT_RUNNING: &str = "Csak futó eszközzel lehetséges";
pub const NOT_PAUSED: &str = "Az eszköz nincs felfüggesztve";
pub const JOURNAL_REQUIRED: &str = "Válasszon naplót az értékcsökkenési tételekhez";
pub const PERIOD_CLOSED: &str = "Erre a dátumra nem lehet könyvelni: nincs nyitott üzleti év";
pub const FUTURE_DATE: &str = "A dátum nem lehet a mai napnál későbbi";
pub const DEPRECIATED_UNTIL: &str =
    "Adja meg, meddig tart a korábbi értékcsökkenés (a beszerzés és a leírás vége között)";
pub const NOTHING_LEFT: &str = "A korábbi értékcsökkenés után nem marad leírási időszak";
pub const ALREADY_DISPOSED: &str = "Az eszközt már kivezették";
pub const BEFORE_POSTED: &str = "A dátum nem lehet korábbi a legutóbb könyvelt értékcsökkenésnél";
pub const SALE_ACCOUNT: &str = "Az eladáshoz adja meg az eladási összeget és a számlát";
pub const GAIN_LOSS_ACCOUNTS: &str = "Adja meg a beállításokban a nyereség- és veszteségszámlát";
pub const COUNTER_ACCOUNT: &str = "Az érték növeléséhez adja meg az ellenszámlát";
pub const RULE_DEGRESSIVE: &str =
    "A degresszív értékcsökkenés ennél a beszerzési dátumnál nem megengedett (országcsomag)";
pub const RULE_PRORATA: &str =
    "Ennél a beszerzési dátumnál az első évben időarányos értékcsökkenés kötelező (országcsomag)";
pub const RULE_FACTOR: &str = "A degresszív kulcs magasabb a megengedettnél (országcsomag)";
pub const ALREADY_AN_ASSET: &str = "Ebből a számlasorból már van eszköz";
pub const NO_MODEL_FOR_LINE: &str = "A számlasor főkönyvi számlájához nem tartozik eszközmodell";
pub const DESC_DEPRECIATION: &str = "Értékcsökkenés: {0}";
pub const DESC_DISPOSAL: &str = "Eszköz kivezetése: {0}";
pub const DESC_MODIFY: &str = "Eszköz átértékelése: {0}";

fn db(e: sqlx::Error) -> E {
    E::Repository(RepositoryError::from(e))
}

fn amount(text: &str, field: &'static str) -> R<BigDecimal> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(BigDecimal::zero());
    }
    let value = text
        .replace(',', ".")
        .parse::<BigDecimal>()
        .map_err(|_| E::Fields(serde_json::json!({ field: INVALID_NUMBER })))?;
    if value < BigDecimal::zero() {
        return Err(E::Fields(serde_json::json!({ field: INVALID_NUMBER })));
    }
    Ok(money(&value))
}

fn line(
    account: Uuid,
    debit: BigDecimal,
    credit: BigDecimal,
    description: &str,
) -> JournalEntryLineInput {
    JournalEntryLineInput {
        account_id: account,
        description: description.to_string(),
        debit,
        credit,
        customer_id: None,
    }
}

// ------------------------------------------------------------------ settings

pub async fn settings(conn: &mut PgConnection) -> R<AssetSettings> {
    let (expense_threshold, auto_post, journal_id, gain_account_id, loss_account_id, updated_at): (
        BigDecimal,
        bool,
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
        chrono::DateTime<chrono::Utc>,
    ) = sqlx::query_as(
        "SELECT expense_threshold, auto_post, journal_id, gain_account_id, loss_account_id, updated_at
         FROM asset_settings",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let pack = crate::countries::pack_for(conn).await?;
    Ok(AssetSettings {
        expense_threshold,
        auto_post,
        journal_id,
        gain_account_id,
        loss_account_id,
        updated_at,
        templates: pack
            .asset_rules()
            .map(|r| r.models.clone())
            .unwrap_or_default(),
    })
}

pub async fn save_settings(conn: &mut PgConnection, input: &SettingsInput) -> R<AssetSettings> {
    let threshold = amount(&input.expense_threshold, "expense_threshold")?;
    let pack = crate::countries::pack_for(conn).await?;
    let mut gain = input.gain_account_id;
    let mut loss = input.loss_account_id;
    if let Some(rules) = pack.asset_rules() {
        if gain.is_none() {
            gain = crate::tenant::stock_valuation::repository::account_by_code(
                conn,
                &rules.accounts.gain,
            )
            .await?;
        }
        if loss.is_none() {
            loss = crate::tenant::stock_valuation::repository::account_by_code(
                conn,
                &rules.accounts.loss,
            )
            .await?;
        }
    }
    sqlx::query(
        "UPDATE asset_settings SET expense_threshold = $1, auto_post = $2, journal_id = $3,
             gain_account_id = $4, loss_account_id = $5, updated_at = now()",
    )
    .bind(threshold)
    .bind(input.auto_post)
    .bind(input.journal_id)
    .bind(gain)
    .bind(loss)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    settings(conn).await
}

// -------------------------------------------------------------------- models

const MODEL_COLUMNS: &str = "m.id, m.name, m.method, m.method_number, m.method_period,
    m.degressive_factor, m.prorata, m.asset_account_id, m.depreciation_account_id,
    m.expense_account_id, m.journal_id, m.auto_create, m.active,
    (SELECT count(*) FROM assets a WHERE a.model_id = m.id) AS asset_count, m.updated_at";

pub async fn models(conn: &mut PgConnection) -> R<Vec<AssetModel>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {MODEL_COLUMNS} FROM asset_models m ORDER BY m.active DESC, lower(m.name)"
    )))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

fn check_method(
    method: &str,
    prorata: &str,
    number: i32,
    period: i32,
    factor: &BigDecimal,
) -> R<()> {
    let method = Method::parse(method).ok_or(E::Rule(INVALID_METHOD))?;
    Prorata::parse(prorata).ok_or(E::Rule(INVALID_METHOD))?;
    if number < 1 || !matches!(period, 1 | 12) {
        return Err(E::Rule(INVALID_DURATION));
    }
    if method != Method::Linear && (*factor <= BigDecimal::zero() || *factor >= 1) {
        return Err(E::Rule(DEGRESSIVE_FACTOR));
    }
    Ok(())
}

fn factor(text: &str) -> R<BigDecimal> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(BigDecimal::zero());
    }
    text.replace(',', ".")
        .parse::<BigDecimal>()
        .map(|f| f.with_scale_round(4, bigdecimal::RoundingMode::HalfUp))
        .map_err(|_| E::Fields(serde_json::json!({ "degressive_factor": INVALID_NUMBER })))
}

pub async fn save_model(conn: &mut PgConnection, input: &ModelInput, sub: Uuid) -> R<AssetModel> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(E::Fields(serde_json::json!({ "name": NAME_REQUIRED })));
    }
    let f = factor(&input.degressive_factor)?;
    check_method(
        &input.method,
        &input.prorata,
        input.method_number,
        input.method_period,
        &f,
    )?;
    let duplicate =
        |e: sqlx::Error| E::duplicate_or(DUPLICATE_MODEL, "name")(RepositoryError::from(e));
    let id: Uuid = match input.id {
        Some(id) => sqlx::query_scalar(
            "UPDATE asset_models SET name = $2, method = $3, method_number = $4, method_period = $5,
                 degressive_factor = $6, prorata = $7, asset_account_id = $8,
                 depreciation_account_id = $9, expense_account_id = $10, journal_id = $11,
                 auto_create = $12, active = $13
             WHERE id = $1 RETURNING id",
        )
        .bind(id),
        None => sqlx::query_scalar(
            "INSERT INTO asset_models (name, method, method_number, method_period, degressive_factor,
                 prorata, asset_account_id, depreciation_account_id, expense_account_id, journal_id,
                 auto_create, active, created_by_id)
             VALUES ($2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $1) RETURNING id",
        )
        .bind(sub),
    }
    .bind(name)
    .bind(&input.method)
    .bind(input.method_number)
    .bind(input.method_period)
    .bind(&f)
    .bind(&input.prorata)
    .bind(input.asset_account_id)
    .bind(input.depreciation_account_id)
    .bind(input.expense_account_id)
    .bind(input.journal_id)
    .bind(input.auto_create)
    .bind(input.active)
    .fetch_one(&mut *conn)
    .await
    .map_err(duplicate)?;
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {MODEL_COLUMNS} FROM asset_models m WHERE m.id = $1"
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

/// A model from the country pack's suggestion, with the accounts of the
/// chart (linear, prorata per day).
pub async fn model_from_template(conn: &mut PgConnection, key: &str, sub: Uuid) -> R<AssetModel> {
    let pack = crate::countries::pack_for(conn).await?;
    let template = pack
        .asset_rules()
        .and_then(|r| r.models.iter().find(|m| m.key == key))
        .ok_or(E::Repository(RepositoryError::from(
            sqlx::Error::RowNotFound,
        )))?
        .clone();
    let find = async |conn: &mut PgConnection, code: &str| -> R<Uuid> {
        crate::tenant::stock_valuation::repository::account_by_code(conn, code)
            .await?
            .ok_or(E::Messages(vec![tr_format(ACCOUNT_MISSING, code)]))
    };
    let asset = find(conn, &template.asset).await?;
    let depreciation = find(conn, &template.depreciation).await?;
    let expense = find(conn, &template.expense).await?;
    let lang = crate::common::i18n::current();
    let name = if lang == crate::common::i18n::Lang::Fr {
        template.name_fr.clone()
    } else {
        template.name_nl.clone()
    };
    save_model(
        conn,
        &ModelInput {
            id: None,
            name,
            method: "linear".into(),
            method_number: template.years as i32,
            method_period: 12,
            degressive_factor: "0".into(),
            prorata: "daily".into(),
            asset_account_id: asset,
            depreciation_account_id: depreciation,
            expense_account_id: expense,
            journal_id: None,
            auto_create: false,
            active: true,
        },
        sub,
    )
    .await
}

pub const ACCOUNT_MISSING: &str = "A(z) {0} számla nincs a számlatükörben";

pub async fn delete_model(conn: &mut PgConnection, id: Uuid) -> R<()> {
    let used: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM assets WHERE model_id = $1)")
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if used {
        return Err(E::Rule(MODEL_IN_USE));
    }
    sqlx::query("DELETE FROM asset_models WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(())
}

// -------------------------------------------------------------------- assets

const HEAD: &str = "SELECT id, name, model_id, status, disposal, acquisition_date, prorata_date,
    end_date, original_value, salvage_value, already_depreciated, depreciated_until, method,
    method_number, method_period, degressive_factor, prorata, asset_account_id,
    depreciation_account_id, expense_account_id, journal_id, purchase_invoice_id,
    purchase_invoice_line_id, paused_on, resumed_on, paused_days, disposal_date, sale_amount, sale_account_id, sale_invoice_id, disposal_entry_id,
    note, updated_at FROM assets";

async fn head(conn: &mut PgConnection, id: Uuid, lock: bool) -> R<AssetHead> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{HEAD} WHERE id = $1{}",
        if lock { " FOR UPDATE" } else { "" }
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

pub async fn list(conn: &mut PgConnection, status: Option<&str>) -> R<Vec<AssetRow>> {
    sqlx::query_as(
        "SELECT a.id, a.name, m.name AS model_name, a.status, a.disposal, a.acquisition_date,
                a.original_value,
                a.already_depreciated + coalesce(p.posted, 0) AS depreciated,
                a.original_value - a.already_depreciated - coalesce(p.posted, 0) AS book_value,
                n.line_date AS next_date, n.amount AS next_amount, a.updated_at
         FROM assets a
         LEFT JOIN asset_models m ON m.id = a.model_id
         LEFT JOIN LATERAL (SELECT sum(amount) AS posted FROM asset_depreciation_lines
                            WHERE asset_id = a.id AND entry_id IS NOT NULL) p ON true
         LEFT JOIN LATERAL (SELECT line_date, amount FROM asset_depreciation_lines
                            WHERE asset_id = a.id AND entry_id IS NULL ORDER BY line_no LIMIT 1) n ON true
         WHERE $1::text IS NULL OR a.status = $1
         ORDER BY a.acquisition_date DESC, a.name",
    )
    .bind(status)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Month and day of the end of the fiscal year: from the latest fiscal
/// year, else 31 December.
async fn year_end(conn: &mut PgConnection) -> R<(u32, u32)> {
    let end: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT end_date FROM accounting_fiscal_years ORDER BY end_date DESC LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(end.map(|e| (e.month(), e.day())).unwrap_or((12, 31)))
}

fn params(h: &AssetHead, year_end: (u32, u32), linear_annual: BigDecimal) -> Params {
    Params {
        method: Method::parse(&h.method).unwrap_or(Method::Linear),
        period_months: h.method_period as u32,
        factor: h.degressive_factor.clone(),
        prorata: Prorata::parse(&h.prorata).unwrap_or(Prorata::Daily),
        year_end,
        linear_annual,
    }
}

/// The base over the number of years (OCA: the linear amount of a year,
/// on the depreciation base: the value less the salvage value).
fn linear_annual(h: &AssetHead) -> BigDecimal {
    let years =
        BigDecimal::from(h.method_number as i64 * h.method_period as i64) / BigDecimal::from(12);
    let base = &h.original_value - &h.salvage_value;
    if years.is_zero() { base } else { base / years }
}

struct Posted {
    sum: BigDecimal,
    last_date: Option<NaiveDate>,
    last_no: i32,
}

async fn posted(conn: &mut PgConnection, asset: Uuid) -> R<Posted> {
    let (sum, last_date, last_no): (BigDecimal, Option<NaiveDate>, Option<i32>) = sqlx::query_as(
        "SELECT coalesce(sum(amount), 0), max(line_date), max(line_no)
         FROM asset_depreciation_lines WHERE asset_id = $1 AND entry_id IS NOT NULL",
    )
    .bind(asset)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Posted {
        sum,
        last_date,
        last_no: last_no.unwrap_or(0),
    })
}

/// The last day of depreciation: the duration from the prorata date,
/// moved by the days of the pauses.
fn end_of(h: &AssetHead, method_number: i32, year_end: (u32, u32)) -> NaiveDate {
    let p = params(h, year_end, BigDecimal::zero());
    board::end_date(h.prorata_date, method_number as u32, &p)
        + chrono::Duration::days(h.paused_days as i64)
}

/// The lines not posted yet: from the day after the last posted line (or
/// after the depreciation taken over, or the first day of depreciation,
/// or the day of resuming) to the end, on the residual value. Linear: the
/// residual over the duration left (the duration less what posted lines
/// and the depreciation taken over cover). Degressive: the first year on
/// its residual at the start of the year.
async fn plan(
    conn: &mut PgConnection,
    h: &AssetHead,
    done: &Posted,
    year_end: (u32, u32),
    end: NaiveDate,
) -> R<Vec<board::Line>> {
    let p = params(h, year_end, linear_annual(h));
    let first = board::first_day(h.prorata_date, &p);
    let mut from = match done.last_date {
        Some(d) => d.succ_opt().unwrap(),
        None => first,
    };
    let mut start_of_board = first;
    if let Some(until) = h.depreciated_until
        && until >= from
    {
        from = until.succ_opt().unwrap();
        start_of_board = from;
    }
    if let Some(resumed) = h.resumed_on
        && resumed > from
    {
        from = resumed;
    }
    let residual = &h.original_value - &h.salvage_value - &h.already_depreciated - &done.sum;
    let mut consumed = match h.depreciated_until {
        Some(until) if until >= first => board::units(first, until, &p),
        _ => BigDecimal::zero(),
    };
    let lines: Vec<(NaiveDate, NaiveDate, BigDecimal)> = sqlx::query_as(
        "SELECT period_start, line_date, amount FROM asset_depreciation_lines
         WHERE asset_id = $1 AND entry_id IS NOT NULL AND kind = 'depreciation'",
    )
    .bind(h.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let year_start = board::fiscal_year_start(from, year_end);
    let mut done_in_year = BigDecimal::zero();
    for (start, date, amount) in &lines {
        consumed += board::units(*start, *date, &p);
        if *date >= year_start && *date < from {
            done_in_year += amount;
        }
    }
    let units = BigDecimal::from(h.method_number) - consumed;
    let year = board::YearStart {
        residual: &residual + &done_in_year,
        done: done_in_year,
        first: start_of_board.max(year_start),
    };
    Ok(board::board(from, end, &residual, &units, &year, &p))
}

/// Computes the lines not posted again.
async fn recompute(conn: &mut PgConnection, id: Uuid) -> R<()> {
    let h = head(conn, id, true).await?;
    sqlx::query("DELETE FROM asset_depreciation_lines WHERE asset_id = $1 AND entry_id IS NULL")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let Some(end) = h.end_date else {
        return Ok(());
    };
    let done = posted(conn, id).await?;
    let ye = year_end(conn).await?;
    for (i, l) in plan(conn, &h, &done, ye, end)
        .await?
        .into_iter()
        .enumerate()
    {
        if l.amount.is_zero() {
            continue;
        }
        sqlx::query(
            "INSERT INTO asset_depreciation_lines (asset_id, line_no, period_start, line_date, amount)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(done.last_no + 1 + i as i32)
        .bind(l.start)
        .bind(l.date)
        .bind(&l.amount)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// The rules of the country pack for this asset (companies only).
async fn rule_problems(conn: &mut PgConnection, h: &AssetHead) -> R<Vec<&'static str>> {
    let pack = crate::countries::pack_for(conn).await?;
    let Some(rules) = pack.asset_rules() else {
        return Ok(Vec::new());
    };
    let kind: Option<String> =
        sqlx::query_scalar("SELECT owner_profile_type FROM owner_profile ORDER BY id LIMIT 1")
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .flatten();
    if kind.as_deref() != Some("company") {
        return Ok(Vec::new());
    }
    let Some(rule) = rules.company_rule(h.acquisition_date) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    if h.method != "linear" {
        if !rule.degressive_allowed {
            out.push(RULE_DEGRESSIVE);
        } else if rule
            .degressive_max_factor
            .parse::<BigDecimal>()
            .is_ok_and(|max| h.degressive_factor > max)
        {
            out.push(RULE_FACTOR);
        }
    }
    if rule.prorata_required && h.prorata != "daily" {
        out.push(RULE_PRORATA);
    }
    // Degressive: at most a multiple of the linear rate (Belgium: twice
    // 1 / years), besides the pack's maximum.
    if h.method != "linear"
        && rule.degressive_allowed
        && let Some(multiple) = rule
            .degressive_max_linear_multiple
            .as_deref()
            .and_then(|m| m.parse::<BigDecimal>().ok())
    {
        let years = BigDecimal::from(h.method_number.max(1) as i64 * h.method_period as i64)
            / BigDecimal::from(12);
        if h.degressive_factor > multiple / years && !out.contains(&RULE_FACTOR) {
            out.push(RULE_FACTOR);
        }
    }
    Ok(out)
}

pub async fn get(conn: &mut PgConnection, id: Uuid) -> R<Asset> {
    let h = head(conn, id, false).await?;
    let mut lines: Vec<BoardLine> = sqlx::query_as(
        "SELECT l.line_no, l.period_start, l.line_date, l.amount,
                0::numeric AS cumulative, 0::numeric AS book_value, l.entry_id,
                CASE WHEN e.id IS NOT NULL THEN j.code || '/' || fy.name || '/' || lpad(e.number::text, 5, '0') END AS entry_number
         FROM asset_depreciation_lines l
         LEFT JOIN accounting_entries e ON e.id = l.entry_id
         LEFT JOIN accounting_journals j ON j.id = e.journal_id
         LEFT JOIN accounting_fiscal_years fy ON fy.id = e.fiscal_year_id
         WHERE l.asset_id = $1 ORDER BY l.line_no",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if h.status == "draft" {
        let ye = year_end(conn).await?;
        let end = end_of(&h, h.method_number, ye);
        let none = Posted {
            sum: BigDecimal::zero(),
            last_date: None,
            last_no: 0,
        };
        lines = plan(conn, &h, &none, ye, end)
            .await?
            .into_iter()
            .enumerate()
            .map(|(i, l)| BoardLine {
                line_no: i as i32 + 1,
                period_start: l.start,
                line_date: l.date,
                amount: l.amount,
                cumulative: BigDecimal::zero(),
                book_value: BigDecimal::zero(),
                entry_id: None,
                entry_number: None,
            })
            .collect();
    }
    let mut cumulative = h.already_depreciated.clone();
    for l in lines.iter_mut() {
        cumulative += &l.amount;
        l.cumulative = cumulative.clone();
        l.book_value = &h.original_value - &cumulative;
    }
    let done = posted(conn, id).await?;
    let depreciated = &h.already_depreciated + &done.sum;
    let modifications: Vec<Modification> = sqlx::query_as(
        "SELECT modify_date, kind, old_value, new_value, old_end_date, new_end_date, entry_id, note
         FROM asset_modifications WHERE asset_id = $1 ORDER BY created_at",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let rule_problems = rule_problems(conn, &h).await?.into_iter().map(tr).collect();
    Ok(Asset {
        book_value: &h.original_value - &depreciated,
        depreciated,
        head: h,
        lines,
        modifications,
        rule_problems,
    })
}

pub async fn save(conn: &mut PgConnection, input: &AssetInput, sub: Uuid) -> R<Asset> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(E::Fields(serde_json::json!({ "name": NAME_REQUIRED })));
    }
    let original = amount(&input.original_value, "original_value")?;
    let salvage = amount(&input.salvage_value, "salvage_value")?;
    let already = amount(&input.already_depreciated, "already_depreciated")?;
    if original <= BigDecimal::zero() {
        return Err(E::Fields(
            serde_json::json!({ "original_value": INVALID_NUMBER }),
        ));
    }
    if &salvage + &already > original {
        return Err(E::Rule(INVALID_VALUES));
    }
    let depreciated_until = if already > BigDecimal::zero() {
        match input.depreciated_until {
            Some(d) if d >= input.acquisition_date => Some(d),
            _ => {
                return Err(E::Fields(
                    serde_json::json!({ "depreciated_until": DEPRECIATED_UNTIL }),
                ));
            }
        }
    } else {
        None
    };
    let f = factor(&input.degressive_factor)?;
    check_method(
        &input.method,
        &input.prorata,
        input.method_number,
        input.method_period,
        &f,
    )?;
    let prorata_date = input.prorata_date.unwrap_or(input.acquisition_date);
    let id: Uuid = match input.id {
        Some(id) => {
            let h = head(conn, id, true).await?;
            if h.status != "draft" {
                return Err(E::Rule(NOT_DRAFT));
            }
            sqlx::query_scalar(
                "UPDATE assets SET name = $2, model_id = $3, acquisition_date = $4, prorata_date = $5,
                     original_value = $6, salvage_value = $7, already_depreciated = $8, method = $9,
                     method_number = $10, method_period = $11, degressive_factor = $12, prorata = $13,
                     asset_account_id = $14, depreciation_account_id = $15, expense_account_id = $16,
                     journal_id = $17, note = $18, depreciated_until = $19
                 WHERE id = $1 RETURNING id",
            )
            .bind(id)
        }
        None => sqlx::query_scalar(
            "INSERT INTO assets (created_by_id, name, model_id, acquisition_date, prorata_date,
                 original_value, salvage_value, already_depreciated, method, method_number,
                 method_period, degressive_factor, prorata, asset_account_id,
                 depreciation_account_id, expense_account_id, journal_id, note, depreciated_until)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)
             RETURNING id",
        )
        .bind(sub),
    }
    .bind(name)
    .bind(input.model_id)
    .bind(input.acquisition_date)
    .bind(prorata_date)
    .bind(&original)
    .bind(&salvage)
    .bind(&already)
    .bind(&input.method)
    .bind(input.method_number)
    .bind(input.method_period)
    .bind(&f)
    .bind(&input.prorata)
    .bind(input.asset_account_id)
    .bind(input.depreciation_account_id)
    .bind(input.expense_account_id)
    .bind(input.journal_id)
    .bind(input.note.trim())
    .bind(depreciated_until)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    get(conn, id).await
}

pub async fn delete(conn: &mut PgConnection, id: Uuid, sub: Uuid) -> R<()> {
    let h = head(conn, id, true).await?;
    if h.status != "draft" {
        return Err(E::Rule(NOT_DRAFT));
    }
    sqlx::query("DELETE FROM assets WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    // The purchase line is not made into an asset again by itself.
    if let Some(line) = h.purchase_invoice_line_id {
        dismiss_line(conn, line, sub).await?;
    }
    Ok(())
}

/// A purchase line that is not to become an asset (Odoo: the line is no
/// asset); also for the line of a deleted draft.
async fn dismiss_line(conn: &mut PgConnection, line: Uuid, sub: Uuid) -> R<()> {
    sqlx::query(
        "INSERT INTO asset_purchase_dismissals (purchase_invoice_line_id, dismissed_by_id)
         VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(line)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

pub async fn dismiss_purchase_line(conn: &mut PgConnection, line: Uuid, sub: Uuid) -> R<()> {
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM assets WHERE purchase_invoice_line_id = $1)",
    )
    .bind(line)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if taken {
        return Err(E::Rule(ALREADY_AN_ASSET));
    }
    dismiss_line(conn, line, sub).await
}

async fn journal_of(conn: &mut PgConnection, h: &AssetHead) -> R<Uuid> {
    if let Some(j) = h.journal_id {
        return Ok(j);
    }
    let model: Option<Uuid> = match h.model_id {
        Some(m) => sqlx::query_scalar("SELECT journal_id FROM asset_models WHERE id = $1")
            .bind(m)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?,
        None => None,
    };
    if let Some(j) = model {
        return Ok(j);
    }
    let settings: Option<Uuid> = sqlx::query_scalar("SELECT journal_id FROM asset_settings")
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    settings.ok_or(E::Rule(JOURNAL_REQUIRED))
}

/// Confirm (Odoo: Confirm, Draft to Running): the board is computed and
/// stored; nothing is posted until its lines are due.
pub async fn confirm(conn: &mut PgConnection, id: Uuid) -> R<Asset> {
    let h = head(conn, id, true).await?;
    if h.status != "draft" {
        return Err(E::Rule(NOT_DRAFT));
    }
    if let Some(problem) = rule_problems(conn, &h).await?.first() {
        return Err(E::Rule(problem));
    }
    journal_of(conn, &h).await?;
    let ye = year_end(conn).await?;
    let end = end_of(&h, h.method_number, ye);
    let fully = &h.salvage_value + &h.already_depreciated >= h.original_value;
    if !fully && h.depreciated_until.is_some_and(|d| d >= end) {
        return Err(E::Rule(NOTHING_LEFT));
    }
    sqlx::query("UPDATE assets SET status = $2, end_date = $3 WHERE id = $1")
        .bind(id)
        .bind(if fully { "close" } else { "open" })
        .bind(end)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    recompute(conn, id).await?;
    get(conn, id).await
}

/// Posts one line's entry; false when the date cannot be posted on.
async fn post_line(
    conn: &mut PgConnection,
    h: &AssetHead,
    line_id: Uuid,
    date: NaiveDate,
    amount: &BigDecimal,
    sub: Uuid,
) -> R<bool> {
    let journal = journal_of(conn, h).await?;
    let description = tr_format(DESC_DEPRECIATION, &h.name);
    let lines = vec![
        line(
            h.expense_account_id,
            amount.clone(),
            BigDecimal::zero(),
            &description,
        ),
        line(
            h.depreciation_account_id,
            BigDecimal::zero(),
            amount.clone(),
            &description,
        ),
    ];
    match post_generated_entry(
        conn,
        journal,
        date,
        &description,
        lines,
        Some(ASSET_KIND),
        false,
        sub,
    )
    .await?
    {
        GeneratedEntry::Posted(entry, _) => {
            sqlx::query(
                "UPDATE asset_depreciation_lines SET entry_id = $2, posted_at = now() WHERE id = $1",
            )
            .bind(line_id)
            .bind(entry)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            Ok(true)
        }
        GeneratedEntry::Locked | GeneratedEntry::NoFiscalYear => Ok(false),
    }
}

/// Posts the lines of a running asset dated up to `until`, in order; stops
/// at the first that cannot be posted (no open fiscal year). Returns how
/// many were posted and whether it stopped.
async fn post_asset(
    conn: &mut PgConnection,
    id: Uuid,
    until: NaiveDate,
    sub: Uuid,
) -> R<(usize, bool)> {
    let h = head(conn, id, true).await?;
    if h.status != "open" {
        return Ok((0, false));
    }
    let due: Vec<(Uuid, NaiveDate, BigDecimal)> = sqlx::query_as(
        "SELECT id, line_date, amount FROM asset_depreciation_lines
         WHERE asset_id = $1 AND entry_id IS NULL AND line_date <= $2 ORDER BY line_no",
    )
    .bind(id)
    .bind(until)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut count = 0;
    for (line_id, date, value) in due {
        if !post_line(conn, &h, line_id, date, &value, sub).await? {
            return Ok((count, true));
        }
        count += 1;
    }
    // Fully depreciated: closed.
    let left: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM asset_depreciation_lines WHERE asset_id = $1 AND entry_id IS NULL)",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if !left && h.end_date.is_some_and(|e| e <= until) {
        sqlx::query("UPDATE assets SET status = 'close' WHERE id = $1")
            .bind(id)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    Ok((count, false))
}

/// "Post depreciation up to date" (and the job): every running asset, or
/// one. Safe to repeat: a posted line is never posted again.
pub async fn post_until(
    conn: &mut PgConnection,
    id: Option<Uuid>,
    until: NaiveDate,
    today: NaiveDate,
    sub: Uuid,
) -> R<PostResult> {
    not_future(until, today)?;
    let ids: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, name FROM assets WHERE status = 'open' AND ($1::uuid IS NULL OR id = $1) ORDER BY acquisition_date, id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut result = PostResult {
        posted: 0,
        blocked: Vec::new(),
    };
    for (asset, name) in ids {
        let (count, stopped) = post_asset(conn, asset, until, sub).await?;
        result.posted += count;
        if stopped {
            result.blocked.push(name);
        }
    }
    Ok(result)
}

/// Posts the depreciation up to and including `date`: the due lines, and
/// of the line holding `date` the part up to it (per day), as a line of its
/// own. The lines after it are removed (computed again by the caller).
async fn post_through(conn: &mut PgConnection, id: Uuid, date: NaiveDate, sub: Uuid) -> R<()> {
    let done = posted(conn, id).await?;
    if done.last_date.is_some_and(|d| date < d) {
        return Err(E::Rule(BEFORE_POSTED));
    }
    let (_, stopped) = post_asset(conn, id, date, sub).await?;
    if stopped {
        return Err(E::Rule(PERIOD_CLOSED));
    }
    let h = head(conn, id, true).await?;
    let next: Option<(NaiveDate, NaiveDate, BigDecimal)> = sqlx::query_as(
        "SELECT period_start, line_date, amount FROM asset_depreciation_lines
         WHERE asset_id = $1 AND entry_id IS NULL ORDER BY line_no LIMIT 1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query("DELETE FROM asset_depreciation_lines WHERE asset_id = $1 AND entry_id IS NULL")
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    if let Some((start, end, value)) = next {
        let part = board::partial(
            &board::Line {
                start,
                date: end,
                amount: value,
            },
            date,
        );
        if part > BigDecimal::zero() && start <= date {
            let done = posted(conn, id).await?;
            let line_id: Uuid = sqlx::query_scalar(
                "INSERT INTO asset_depreciation_lines (asset_id, line_no, period_start, line_date, amount)
                 VALUES ($1, $2, $3, $4, $5) RETURNING id",
            )
            .bind(id)
            .bind(done.last_no + 1)
            .bind(start)
            .bind(date)
            .bind(&part)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            if !post_line(conn, &h, line_id, date, &part, sub).await? {
                return Err(E::Rule(PERIOD_CLOSED));
            }
        }
    }
    Ok(())
}

/// Pause (Odoo: Pause, Running to Paused): the depreciation up to the day
/// is posted, nothing after it until resumed.
pub async fn pause(
    conn: &mut PgConnection,
    id: Uuid,
    date: NaiveDate,
    today: NaiveDate,
    sub: Uuid,
) -> R<Asset> {
    not_future(date, today)?;
    let h = head(conn, id, true).await?;
    if h.status != "open" {
        return Err(E::Rule(NOT_RUNNING));
    }
    post_through(conn, id, date, sub).await?;
    sqlx::query("UPDATE assets SET status = 'paused', paused_on = $2 WHERE id = $1")
        .bind(id)
        .bind(date)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    sqlx::query(
        "INSERT INTO asset_modifications (asset_id, modify_date, kind, old_end_date, created_by_id)
         VALUES ($1, $2, 'pause', $3, $4)",
    )
    .bind(id)
    .bind(date)
    .bind(h.end_date)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    get(conn, id).await
}

/// Resume: depreciation goes on from the day, the end moves by the days
/// of the pause.
pub async fn resume(conn: &mut PgConnection, id: Uuid, date: NaiveDate, sub: Uuid) -> R<Asset> {
    let h = head(conn, id, true).await?;
    let (Some(paused), Some(end)) = (h.paused_on, h.end_date) else {
        return Err(E::Rule(NOT_PAUSED));
    };
    if h.status != "paused" {
        return Err(E::Rule(NOT_PAUSED));
    }
    if date <= paused {
        return Err(E::Rule(BEFORE_POSTED));
    }
    let gap = ((date - paused).num_days() - 1).max(0);
    let new_end = end + chrono::Duration::days(gap);
    sqlx::query(
        "UPDATE assets SET status = 'open', paused_on = NULL, resumed_on = $2, end_date = $3,
             paused_days = paused_days + $4
         WHERE id = $1",
    )
    .bind(id)
    .bind(date)
    .bind(new_end)
    .bind(gap as i32)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query(
        "INSERT INTO asset_modifications (asset_id, modify_date, kind, old_end_date, new_end_date, created_by_id)
         VALUES ($1, $2, 'resume', $3, $4, $5)",
    )
    .bind(id)
    .bind(date)
    .bind(end)
    .bind(new_end)
    .bind(sub)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    recompute(conn, id).await?;
    get(conn, id).await
}

/// Modify (Odoo: Modify depreciation, a re-evaluation): from the day on a
/// new book value and duration. A decrease is posted as depreciation on
/// the day; an increase raises the gross value against the counter
/// account; the rest of the board is computed again.
pub async fn modify(
    conn: &mut PgConnection,
    input: &ModifyInput,
    today: NaiveDate,
    sub: Uuid,
) -> R<Asset> {
    not_future(input.date, today)?;
    let h = head(conn, input.id, true).await?;
    if h.status != "open" {
        return Err(E::Rule(NOT_RUNNING));
    }
    if input.method_number < 1 {
        return Err(E::Rule(INVALID_DURATION));
    }
    let new_value = amount(&input.new_value, "new_value")?;
    post_through(conn, input.id, input.date, sub).await?;
    let done = posted(conn, input.id).await?;
    let book = &h.original_value - &h.already_depreciated - &done.sum;
    let diff = &new_value - &book;
    let journal = journal_of(conn, &h).await?;
    let description = tr_format(DESC_MODIFY, &h.name);
    let mut entry = None;
    if diff < BigDecimal::zero() {
        let down = -diff.clone();
        let line_id: Uuid = sqlx::query_scalar(
            "INSERT INTO asset_depreciation_lines (asset_id, line_no, period_start, line_date, amount, kind)
             VALUES ($1, $2, $3, $3, $4, 'decrease') RETURNING id",
        )
        .bind(input.id)
        .bind(done.last_no + 1)
        .bind(input.date)
        .bind(&down)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !post_line(conn, &h, line_id, input.date, &down, sub).await? {
            return Err(E::Rule(PERIOD_CLOSED));
        }
        entry = sqlx::query_scalar("SELECT entry_id FROM asset_depreciation_lines WHERE id = $1")
            .bind(line_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    } else if diff > BigDecimal::zero() {
        let counter = input.counter_account_id.ok_or(E::Rule(COUNTER_ACCOUNT))?;
        let lines = vec![
            line(
                h.asset_account_id,
                diff.clone(),
                BigDecimal::zero(),
                &description,
            ),
            line(counter, BigDecimal::zero(), diff.clone(), &description),
        ];
        match post_generated_entry(
            conn,
            journal,
            input.date,
            &description,
            lines,
            Some(ASSET_KIND),
            false,
            sub,
        )
        .await?
        {
            GeneratedEntry::Posted(id, _) => entry = Some(id),
            _ => return Err(E::Rule(PERIOD_CLOSED)),
        }
        sqlx::query("UPDATE assets SET original_value = original_value + $2 WHERE id = $1")
            .bind(input.id)
            .bind(&diff)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    let ye = year_end(conn).await?;
    // The pauses keep moving the end (paused_days).
    let new_end = end_of(&h, input.method_number, ye).max(input.date);
    sqlx::query("UPDATE assets SET method_number = $2, end_date = $3 WHERE id = $1")
        .bind(input.id)
        .bind(input.method_number)
        .bind(new_end)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    sqlx::query(
        "INSERT INTO asset_modifications (asset_id, modify_date, kind, old_value, new_value,
             old_end_date, new_end_date, entry_id, note, created_by_id, gross_increase)
         VALUES ($1, $2, 'modify', $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(input.id)
    .bind(input.date)
    .bind(&book)
    .bind(&new_value)
    .bind(h.end_date)
    .bind(new_end)
    .bind(entry)
    .bind(input.note.trim())
    .bind(sub)
    .bind(if diff > BigDecimal::zero() {
        diff.clone()
    } else {
        BigDecimal::zero()
    })
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    recompute(conn, input.id).await?;
    get(conn, input.id).await
}

/// Sell or dispose (Odoo: Sell or Dispose): the depreciation up to the day
/// (per day), then the asset leaves the books: the accumulated
/// depreciation and the sale (on the account its sales invoice credited)
/// against the gross value, the difference a gain (7630) or a loss (6630).
pub async fn dispose(
    conn: &mut PgConnection,
    input: &DisposeInput,
    today: NaiveDate,
    sub: Uuid,
) -> R<Asset> {
    not_future(input.date, today)?;
    let h = head(conn, input.id, true).await?;
    if h.disposal.is_some() {
        return Err(E::Rule(ALREADY_DISPOSED));
    }
    // Running, paused, or closed because fully depreciated (Odoo: a fully
    // depreciated asset can still be sold or disposed).
    if !matches!(h.status.as_str(), "open" | "paused" | "close") {
        return Err(E::Rule(NOT_RUNNING));
    }
    let sold = match input.kind.as_str() {
        "sold" => true,
        "disposed" => false,
        _ => return Err(E::Rule(INVALID_METHOD)),
    };
    let sale = if sold {
        amount(&input.sale_amount, "sale_amount")?
    } else {
        BigDecimal::zero()
    };
    if sold && sale <= BigDecimal::zero() {
        return Err(E::Rule(SALE_ACCOUNT));
    }
    if h.status == "open" {
        post_through(conn, input.id, input.date, sub).await?;
    } else {
        // Paused or closed: not before what is posted.
        let last = posted(conn, input.id).await?.last_date;
        if h.paused_on.or(last).is_some_and(|p| input.date < p) {
            return Err(E::Rule(BEFORE_POSTED));
        }
    }
    sqlx::query("DELETE FROM asset_depreciation_lines WHERE asset_id = $1 AND entry_id IS NULL")
        .bind(input.id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let done = posted(conn, input.id).await?;
    let depreciated = &h.already_depreciated + &done.sum;
    let book = &h.original_value - &depreciated;
    let result = &sale - &book;
    let (gain, loss): (Option<Uuid>, Option<Uuid>) =
        sqlx::query_as("SELECT gain_account_id, loss_account_id FROM asset_settings")
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let description = tr_format(DESC_DISPOSAL, &h.name);
    let zero = BigDecimal::zero();
    let mut lines = Vec::new();
    if depreciated > zero {
        lines.push(line(
            h.depreciation_account_id,
            depreciated.clone(),
            zero.clone(),
            &description,
        ));
    }
    let sale_account = input.sale_account_id.unwrap_or(h.asset_account_id);
    if sale > zero {
        lines.push(line(sale_account, sale.clone(), zero.clone(), &description));
    }
    lines.push(line(
        h.asset_account_id,
        zero.clone(),
        h.original_value.clone(),
        &description,
    ));
    if result > zero {
        let gain = gain.ok_or(E::Rule(GAIN_LOSS_ACCOUNTS))?;
        lines.push(line(gain, zero.clone(), result.clone(), &description));
    } else if result < zero {
        let loss = loss.ok_or(E::Rule(GAIN_LOSS_ACCOUNTS))?;
        lines.push(line(loss, -result.clone(), zero.clone(), &description));
    }
    // The same account on both sides (a sale booked on the asset account):
    // net it.
    let mut net: std::collections::BTreeMap<Uuid, BigDecimal> = Default::default();
    for l in &lines {
        *net.entry(l.account_id).or_insert_with(BigDecimal::zero) += &l.debit - &l.credit;
    }
    let lines: Vec<JournalEntryLineInput> = net
        .into_iter()
        .filter(|(_, v)| !v.is_zero())
        .map(|(account, v)| {
            if v > zero {
                line(account, v, zero.clone(), &description)
            } else {
                line(account, zero.clone(), -v, &description)
            }
        })
        .collect();
    let journal = journal_of(conn, &h).await?;
    let entry = if lines.len() >= 2 {
        match post_generated_entry(
            conn,
            journal,
            input.date,
            &description,
            lines,
            Some(ASSET_KIND),
            false,
            sub,
        )
        .await?
        {
            GeneratedEntry::Posted(id, _) => Some(id),
            _ => return Err(E::Rule(PERIOD_CLOSED)),
        }
    } else {
        None
    };
    sqlx::query(
        "UPDATE assets SET status = 'close', disposal = $2, disposal_date = $3, sale_amount = $4,
             sale_account_id = $5, sale_invoice_id = $6, disposal_entry_id = $7, paused_on = NULL
         WHERE id = $1",
    )
    .bind(input.id)
    .bind(&input.kind)
    .bind(input.date)
    .bind(if sold { Some(sale) } else { None })
    .bind(if sold { Some(sale_account) } else { None })
    .bind(input.sale_invoice_id)
    .bind(entry)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    get(conn, input.id).await
}

// ----------------------------------------------------------- from purchases

/// Lines of final purchase invoices booked on the asset account of a
/// model, without an asset (Odoo: an asset made from the vendor bill).
/// Its value is the net plus the VAT that is not deductible.
pub async fn purchase_candidates(conn: &mut PgConnection) -> R<Vec<PurchaseCandidate>> {
    sqlx::query_as(
        "SELECT DISTINCT ON (l.id) l.id AS line_id, pi.id AS purchase_invoice_id, pi.supplier_number,
                c.name AS supplier_name, pi.invoice_date, l.description,
                l.net + round(l.net * coalesce(l.vat_rate, 0) * (100 - l.deductible_percent) / 10000, 2) AS value,
                a.code AS account_code, m.id AS model_id, m.name AS model_name,
                l.net < s.expense_threshold AS below_threshold
         FROM purchase_invoice_lines l
         JOIN purchase_invoices pi ON pi.id = l.purchase_invoice_id
         JOIN customers c ON c.id = pi.supplier_id
         JOIN accounting_accounts a ON a.id = l.expense_account_id
         JOIN asset_models m ON m.asset_account_id = l.expense_account_id AND m.active
         CROSS JOIN asset_settings s
         WHERE pi.status = 'final' AND pi.kind = 'invoice'
           AND NOT EXISTS (SELECT 1 FROM assets x WHERE x.purchase_invoice_line_id = l.id)
           AND NOT EXISTS (SELECT 1 FROM asset_purchase_dismissals d WHERE d.purchase_invoice_line_id = l.id)
         ORDER BY l.id, m.auto_create DESC, m.name",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// A draft asset from a purchase invoice line, with the model of its
/// account (or the one given).
pub async fn from_purchase(
    conn: &mut PgConnection,
    input: &FromPurchaseInput,
    sub: Uuid,
) -> R<Asset> {
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM assets WHERE purchase_invoice_line_id = $1)",
    )
    .bind(input.line_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if taken {
        return Err(E::Rule(ALREADY_AN_ASSET));
    }
    let candidate = purchase_candidates(conn)
        .await?
        .into_iter()
        .find(|c| c.line_id == input.line_id)
        .ok_or(E::Rule(NO_MODEL_FOR_LINE))?;
    let model_id = input.model_id.unwrap_or(candidate.model_id);
    let m: AssetModel = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {MODEL_COLUMNS} FROM asset_models m WHERE m.id = $1"
    )))
    .bind(model_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let asset = save(
        conn,
        &AssetInput {
            id: None,
            name: candidate.description.chars().take(255).collect(),
            model_id: Some(m.id),
            acquisition_date: candidate.invoice_date,
            prorata_date: None,
            original_value: candidate.value.to_string(),
            salvage_value: String::new(),
            already_depreciated: String::new(),
            depreciated_until: None,
            method: m.method.clone(),
            method_number: m.method_number,
            method_period: m.method_period,
            degressive_factor: m.degressive_factor.to_string(),
            prorata: m.prorata.clone(),
            asset_account_id: m.asset_account_id,
            depreciation_account_id: m.depreciation_account_id,
            expense_account_id: m.expense_account_id,
            journal_id: m.journal_id,
            note: String::new(),
        },
        sub,
    )
    .await?;
    sqlx::query(
        "UPDATE assets SET purchase_invoice_id = $2, purchase_invoice_line_id = $3 WHERE id = $1",
    )
    .bind(asset.head.id)
    .bind(candidate.purchase_invoice_id)
    .bind(input.line_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    get(conn, asset.head.id).await
}

/// The automatic part (Odoo: models that create assets from bills): draft
/// assets for the lines on the asset account of an `auto_create` model,
/// from the threshold up. Returns how many were made.
pub async fn auto_create(conn: &mut PgConnection, sub: Uuid) -> R<usize> {
    let candidates = purchase_candidates(conn).await?;
    let auto: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM asset_models WHERE auto_create AND active")
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
    let mut made = 0;
    for c in candidates {
        if c.below_threshold || !auto.contains(&c.model_id) {
            continue;
        }
        // Each in a savepoint: a line that cannot become an asset is
        // logged and skipped, the others go on.
        let mut savepoint = sqlx::Connection::begin(&mut *conn).await.map_err(db)?;
        let result = from_purchase(
            &mut savepoint,
            &FromPurchaseInput {
                line_id: c.line_id,
                model_id: Some(c.model_id),
            },
            sub,
        )
        .await;
        match result {
            Ok(_) => {
                savepoint.commit().await.map_err(db)?;
                made += 1;
            }
            Err(e) => {
                savepoint.rollback().await.map_err(db)?;
                tracing::warn!("Assets: purchase line {} skipped: {e:?}", c.line_id);
            }
        }
    }
    Ok(made)
}

// ------------------------------------------------------------------ register

/// The asset register (depreciation table) of a period: per asset the
/// gross value at the start, additions, disposals, the gross value at the
/// end; the depreciation at the start, of the period, taken out by
/// disposals, at the end; the book value at the end.
pub async fn register(conn: &mut PgConnection, from: NaiveDate, to: NaiveDate) -> R<Register> {
    let rows: Vec<(
        Uuid,
        String,
        Option<String>,
        NaiveDate,
        String,
        BigDecimal,
        BigDecimal,
        Option<NaiveDate>,
        BigDecimal,
        BigDecimal,
        BigDecimal,
        BigDecimal,
    )> = sqlx::query_as(
        "SELECT a.id, a.name, m.name, a.acquisition_date, a.status, a.original_value,
                a.already_depreciated, a.disposal_date,
                coalesce((SELECT sum(amount) FROM asset_depreciation_lines l
                          WHERE l.asset_id = a.id AND l.entry_id IS NOT NULL AND l.line_date < $1), 0),
                coalesce((SELECT sum(amount) FROM asset_depreciation_lines l
                          WHERE l.asset_id = a.id AND l.entry_id IS NOT NULL AND l.line_date BETWEEN $1 AND $2), 0),
                coalesce((SELECT sum(gross_increase) FROM asset_modifications x
                          WHERE x.asset_id = a.id AND x.modify_date >= $1), 0),
                coalesce((SELECT sum(gross_increase) FROM asset_modifications x
                          WHERE x.asset_id = a.id AND x.modify_date > $2), 0)
         FROM assets a LEFT JOIN asset_models m ON m.id = a.model_id
         WHERE a.status NOT IN ('draft', 'cancelled') AND a.acquisition_date <= $2
           AND (a.disposal_date IS NULL OR a.disposal_date >= $1)
         ORDER BY m.name NULLS LAST, a.acquisition_date, a.name",
    )
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut total = RegisterAmounts::default();
    let mut out = Vec::new();
    for (
        id,
        name,
        model,
        acquired,
        status,
        original,
        already,
        disposed,
        before,
        during,
        increase_from,
        increase_after,
    ) in rows
    {
        // The gross value as it was: today's less the increases (Modify)
        // made after the day.
        let gross_now = &original - &increase_after;
        let new = acquired >= from;
        let gross_start = if new {
            BigDecimal::zero()
        } else {
            &original - &increase_from
        };
        let additions = if new {
            gross_now.clone()
        } else {
            &increase_from - &increase_after
        };
        let out_in_period = disposed.is_some_and(|d| d >= from && d <= to);
        let disposals = if out_in_period {
            gross_now.clone()
        } else {
            BigDecimal::zero()
        };
        let gross_end = &gross_start + &additions - &disposals;
        let depreciation_start = if new {
            BigDecimal::zero()
        } else {
            &already + &before
        };
        let depreciation_year = if new {
            &already + &before + &during
        } else {
            during.clone()
        };
        let depreciation_removed = if out_in_period {
            &depreciation_start + &depreciation_year
        } else {
            BigDecimal::zero()
        };
        let depreciation_end = &depreciation_start + &depreciation_year - &depreciation_removed;
        let amounts = RegisterAmounts {
            book_end: &gross_end - &depreciation_end,
            gross_start,
            additions,
            disposals,
            gross_end,
            depreciation_start,
            depreciation_year,
            depreciation_removed,
            depreciation_end,
        };
        total.gross_start += &amounts.gross_start;
        total.additions += &amounts.additions;
        total.disposals += &amounts.disposals;
        total.gross_end += &amounts.gross_end;
        total.depreciation_start += &amounts.depreciation_start;
        total.depreciation_year += &amounts.depreciation_year;
        total.depreciation_removed += &amounts.depreciation_removed;
        total.depreciation_end += &amounts.depreciation_end;
        total.book_end += &amounts.book_end;
        out.push(RegisterRow {
            asset_id: id,
            name,
            model_name: model.unwrap_or_default(),
            acquisition_date: acquired,
            status,
            amounts,
        });
    }
    Ok(Register {
        date_from: from,
        date_to: to,
        rows: out,
        total,
    })
}

/// The start page: drafts to confirm, depreciation lines due, purchase
/// lines that could become assets.
pub async fn todo(conn: &mut PgConnection, today: NaiveDate) -> R<AssetTodo> {
    let (to_confirm, due_lines): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM assets WHERE status = 'draft'),
                (SELECT count(*) FROM asset_depreciation_lines l JOIN assets a ON a.id = l.asset_id
                 WHERE a.status = 'open' AND l.entry_id IS NULL AND l.line_date <= $1)",
    )
    .bind(today)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let purchase_lines = purchase_candidates(conn)
        .await?
        .iter()
        .filter(|c| !c.below_threshold)
        .count() as i64;
    Ok(AssetTodo {
        to_confirm,
        due_lines,
        purchase_lines,
    })
}
