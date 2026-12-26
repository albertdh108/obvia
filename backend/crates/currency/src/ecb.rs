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

//! The euro foreign exchange reference rates of the European Central Bank
//! (`eurofxref`): the daily file and the file of the last 90 days. Rates
//! are units of a currency for one euro; for a company in another currency
//! (HUF) they are crossed through the euro.
//!
//! The address is fixed (no user URL, so no SSRF): https only, no
//! redirects, no proxy, a timeout and a size cap, three attempts.

use bigdecimal::{BigDecimal, RoundingMode, Zero};
use chrono::NaiveDate;
use std::collections::BTreeMap;
use std::str::FromStr;
use std::time::Duration;

pub const DAILY_URL: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";
pub const LAST_90_DAYS_URL: &str =
    "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist-90d.xml";

/// The 90-day file is about 50 kB; anything far larger is not the ECB's.
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
const ATTEMPTS: u32 = 3;
/// Decimals kept of a crossed rate.
pub const CROSS_DECIMALS: i64 = 12;

/// The rates of one day: currency code to units for one euro.
#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub date: NaiveDate,
    pub rates: BTreeMap<String, BigDecimal>,
}

/// Reads an `eurofxref` file: every `Cube` with a `time` and its
/// `Cube currency= rate=` children, newest first as in the file.
pub fn parse(xml: &str) -> Result<Vec<Day>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let mut days = Vec::new();
    for node in doc.descendants().filter(|n| n.has_tag_name("Cube")) {
        let Some(time) = node.attribute("time") else {
            continue;
        };
        let date =
            NaiveDate::parse_from_str(time, "%Y-%m-%d").map_err(|_| format!("bad date {time}"))?;
        let mut rates = BTreeMap::new();
        for child in node.children().filter(|n| n.has_tag_name("Cube")) {
            let (Some(code), Some(rate)) = (child.attribute("currency"), child.attribute("rate"))
            else {
                continue;
            };
            if code.len() != 3 || !code.chars().all(|c| c.is_ascii_uppercase()) {
                return Err(format!("bad currency {code}"));
            }
            let rate = BigDecimal::from_str(rate).map_err(|_| format!("bad rate {rate}"))?;
            if rate <= BigDecimal::zero() {
                return Err(format!("bad rate for {code}"));
            }
            rates.insert(code.to_string(), rate);
        }
        if rates.is_empty() {
            return Err(format!("no rates on {date}"));
        }
        days.push(Day { date, rates });
    }
    if days.is_empty() {
        return Err("no rates in the file".into());
    }
    Ok(days)
}

/// The rates of `day` for a company in `company` currency, for the
/// currencies `wanted`: units of each for one unit of the company
/// currency. The euro itself is 1 / rate of the company currency. None
/// when the ECB has no rate for the company currency.
pub fn cross(day: &Day, company: &str, wanted: &[String]) -> Option<BTreeMap<String, BigDecimal>> {
    let base = if company == "EUR" {
        BigDecimal::from(1)
    } else {
        day.rates.get(company)?.clone()
    };
    let mut out = BTreeMap::new();
    for code in wanted {
        if code == company {
            continue;
        }
        let per_euro = if code == "EUR" {
            Some(BigDecimal::from(1))
        } else {
            day.rates.get(code).cloned()
        };
        let Some(per_euro) = per_euro else {
            continue;
        };
        let rate = if company == "EUR" {
            per_euro
        } else {
            (per_euro / &base).with_scale_round(CROSS_DECIMALS, RoundingMode::HalfUp)
        };
        out.insert(code.clone(), rate.normalized());
    }
    Some(out)
}

/// Downloads `url` (one of the two constants above).
pub async fn fetch(url: &'static str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .https_only(true)
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(10))
        .user_agent("Obvia-ERP rates")
        .build()
        .map_err(|e| e.to_string())?;
    let mut last = String::new();
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(2u64.pow(attempt))).await;
        }
        match once(&client, url).await {
            Ok(text) => return Ok(text),
            Err(e) => last = e,
        }
    }
    Err(last)
}

async fn once(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let mut response = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err("the answer is too large".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    #[test]
    fn the_daily_file_is_read() {
        let days = parse(include_str!("../tests/fixtures/eurofxref-daily.xml")).unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].date, NaiveDate::from_ymd_opt(2027, 1, 4).unwrap());
        assert_eq!(days[0].rates["USD"], d("1.0850"));
        assert_eq!(days[0].rates["JPY"], d("162.35"));
        assert_eq!(days[0].rates.len(), 5);
    }

    #[test]
    fn the_history_file_has_every_day() {
        let days = parse(include_str!("../tests/fixtures/eurofxref-hist.xml")).unwrap();
        let dates: Vec<_> = days.iter().map(|d| d.date.to_string()).collect();
        assert_eq!(dates, ["2027-01-05", "2027-01-04"]);
        assert_eq!(days[1].rates["GBP"], d("0.83125"));
    }

    #[test]
    fn broken_files_are_refused() {
        assert!(parse("<html>maintenance</html>").is_err());
        assert!(parse("not xml").is_err());
        let negative =
            "<Cube><Cube time='2027-01-04'><Cube currency='USD' rate='-1'/></Cube></Cube>";
        assert!(parse(negative).is_err());
        let bad_code =
            "<Cube><Cube time='2027-01-04'><Cube currency='usd' rate='1'/></Cube></Cube>";
        assert!(parse(bad_code).is_err());
    }

    #[test]
    fn a_euro_company_takes_the_rates_as_they_are() {
        let days = parse(include_str!("../tests/fixtures/eurofxref-daily.xml")).unwrap();
        let wanted = vec!["USD".to_string(), "GBP".to_string(), "XXX".to_string()];
        let rates = cross(&days[0], "EUR", &wanted).unwrap();
        assert_eq!(rates.len(), 2);
        assert_eq!(rates["USD"], d("1.085"));
    }

    #[test]
    fn a_forint_company_crosses_through_the_euro() {
        let days = parse(include_str!("../tests/fixtures/eurofxref-daily.xml")).unwrap();
        let wanted = vec!["EUR".to_string(), "USD".to_string(), "HUF".to_string()];
        let rates = cross(&days[0], "HUF", &wanted).unwrap();
        // 1 HUF = 1 / 405.20 EUR = 1.0850 / 405.20 USD.
        assert_eq!(rates["EUR"], d("0.002467917078"));
        assert_eq!(rates["USD"], d("0.002677690030"));
        assert!(!rates.contains_key("HUF"));
        assert!(cross(&days[0], "ISK", &wanted).is_none());
    }
}
