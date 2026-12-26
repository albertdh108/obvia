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

//! What the currency routes answer and receive.

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use obvia::tenant::sales::model::serialize_decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

/// A currency of ISO 4217 with its state in the company.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct Currency {
    pub code: String,
    /// The name in the list of the core (Hungarian); screens show the
    /// name in the user's language from the code.
    pub name: String,
    /// Decimals of the minor unit (JPY 0, EUR 2, KWD 3).
    pub decimals: i16,
    /// Cash rounding (HUF: 5), none when cash is paid to the cent.
    #[serde(serialize_with = "obvia::common::types::amount::serialize_optional_money")]
    #[schema(value_type = Option<String>)]
    pub cash_rounding: Option<BigDecimal>,
    /// The company currency.
    pub company: bool,
    /// Switched on for documents.
    pub active: bool,
    /// The last rate known, and its day.
    #[serde(serialize_with = "serialize_optional_decimal")]
    #[schema(value_type = Option<String>)]
    pub last_rate: Option<BigDecimal>,
    pub last_rate_date: Option<NaiveDate>,
}

/// A rate of the table.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct Rate {
    pub id: Uuid,
    pub currency_code: String,
    pub rate_date: NaiveDate,
    /// Units of the currency for one unit of the company currency.
    #[serde(serialize_with = "serialize_decimal")]
    #[schema(value_type = String)]
    pub rate: BigDecimal,
    /// manual or ecb.
    pub source: String,
    pub updated_at: DateTime<Utc>,
}

/// The rate a document would get: the last one on or before the day.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct RateOn {
    pub currency_code: String,
    /// The day asked for.
    pub date: NaiveDate,
    /// None: no rate on or before that day.
    #[serde(serialize_with = "serialize_optional_decimal")]
    #[schema(value_type = Option<String>)]
    pub rate: Option<BigDecimal>,
    /// The day of the rate found (older than `date` when that day has
    /// none: the last known rate is used, with its date).
    pub rate_date: Option<NaiveDate>,
    pub decimals: i16,
}

#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct Settings {
    /// manual or ecb.
    pub rate_source: String,
    /// Fetch the ECB rates every working day.
    pub auto_fetch: bool,
    pub gain_account_id: Option<Uuid>,
    pub loss_account_id: Option<Uuid>,
    pub last_fetch_at: Option<DateTime<Utc>>,
    pub last_fetch_ok: Option<bool>,
    pub last_fetch_message: String,
    pub last_rate_date: Option<NaiveDate>,
    pub updated_at: DateTime<Utc>,
    /// The company currency.
    #[sqlx(default)]
    pub company_currency: String,
    /// What the country pack proposes (codes of the chart), none without.
    #[sqlx(default)]
    pub suggested_gain_account: Option<String>,
    #[sqlx(default)]
    pub suggested_loss_account: Option<String>,
    #[sqlx(default)]
    pub suggested_rate_source: Option<String>,
}

/// The outcome of a fetch of ECB rates.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct FetchResult {
    /// Rates written (new or changed); manual rates are never replaced.
    pub written: usize,
    /// The newest day in the file.
    pub rate_date: NaiveDate,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct CodeInput {
    pub currency_code: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct RateInput {
    pub currency_code: String,
    /// YYYY-MM-DD.
    pub rate_date: String,
    /// Units of the currency for one unit of the company currency.
    pub rate: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct IdInput {
    pub id: Uuid,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams, utoipa::ToSchema)]
pub struct RatesQuery {
    pub currency_code: Option<String>,
    /// At most this many, newest first (default 100, at most 1000).
    pub limit: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, utoipa::IntoParams, utoipa::ToSchema)]
pub struct RateOnQuery {
    pub currency_code: String,
    /// YYYY-MM-DD; default today.
    pub date: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SettingsInput {
    pub rate_source: String,
    pub auto_fetch: bool,
    pub gain_account_id: Option<Uuid>,
    pub loss_account_id: Option<Uuid>,
}

pub fn serialize_optional_decimal<S: serde::Serializer>(
    value: &Option<BigDecimal>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => serialize_decimal(value, serializer),
        None => serializer.serialize_none(),
    }
}
