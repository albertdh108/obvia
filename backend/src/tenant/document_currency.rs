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

//! Foreign currencies, the part every build has (docs/currency.md): the
//! company currency, the currency and rate of a document, and the
//! conversion of a document into company currency for its entry. The
//! rates themselves, the ECB feed, the exchange difference accounts and
//! their screens are the crate `obvia-currency`, reached through the hook
//! `modules::hooks::CurrencyRates`; without it every document is in
//! company currency, as before.
//!
//! A rate is the number of units of the document currency for one unit of
//! the company currency (Odoo's `rate`, the way the ECB quotes the euro:
//! 1 EUR = 1.0850 USD). An amount in company currency is the document
//! amount divided by the rate, rounded half away from zero to the
//! decimals of the company currency.

use crate::common::error::RepositoryResult;
use crate::tenant::journal_entries::dto::user_input::{JournalEntryLineInput, LineCurrency};
use bigdecimal::{BigDecimal, RoundingMode, Signed, Zero};
use chrono::NaiveDate;
use sqlx::PgConnection;
use uuid::Uuid;

/// The module id of foreign currencies (`company_modules`).
pub const MODULE: &str = "currency";

pub const CURRENCY_INACTIVE: &str = "Idegen pénznem csak a pénznemek moduljával használható";
pub const CURRENCY_NOT_ACTIVE: &str = "Ez a pénznem nincs bekapcsolva a vállalkozásnál";
pub const CURRENCY_UNKNOWN: &str = "Ismeretlen pénznem";
pub const NO_RATE: &str = "Nincs árfolyam erre a napra vagy korábbra";
pub const RATE_INVALID: &str = "Az árfolyamnak nullánál nagyobbnak kell lennie";
pub const DECIMALS_UNSUPPORTED: &str = "Bizonylat csak két tizedesjegyű pénznemben állítható ki";

/// The company currency (`company_currency`; euro without a row).
pub async fn company_currency(conn: &mut PgConnection) -> RepositoryResult<String> {
    Ok(sqlx::query_scalar("SELECT company_currency_code()::text")
        .fetch_one(&mut *conn)
        .await?)
}

/// The decimals of a currency (ISO 4217); None when the code is unknown.
pub async fn decimals(conn: &mut PgConnection, code: &str) -> RepositoryResult<Option<i16>> {
    Ok(
        sqlx::query_scalar("SELECT decimals FROM currencies WHERE code = $1")
            .bind(code)
            .fetch_optional(&mut *conn)
            .await?,
    )
}

/// `amount` of the document currency in company currency.
pub fn convert(amount: &BigDecimal, rate: &BigDecimal, decimals: i64) -> BigDecimal {
    if rate == &BigDecimal::from(1) {
        return amount.with_scale_round(decimals, RoundingMode::HalfUp);
    }
    (amount / rate).with_scale_round(decimals, RoundingMode::HalfUp)
}

/// `amount` of the company currency in the document currency.
pub fn to_document(amount: &BigDecimal, rate: &BigDecimal, decimals: i64) -> BigDecimal {
    (amount * rate).with_scale_round(decimals, RoundingMode::HalfUp)
}

/// The rate of a document as typed: a decimal above zero, at most 12
/// digits before and 12 after the point. Empty: none.
pub fn parse_rate(text: &str) -> Result<Option<BigDecimal>, &'static str> {
    match crate::tenant::sales::calc::parse_decimal(text, 12, 12) {
        Ok(Some(rate)) if rate.is_positive() => Ok(Some(rate)),
        Ok(Some(_)) => Err(RATE_INVALID),
        Ok(None) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The currency of a document and its rate.
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentCurrency {
    pub code: String,
    pub rate: BigDecimal,
    /// The date of the rate (the last one known on or before the document
    /// date); None for a typed rate or the company currency.
    pub rate_date: Option<NaiveDate>,
    /// Typed (agreed between the parties), not from the rate table.
    pub manual: bool,
}

impl DocumentCurrency {
    pub fn company(code: &str) -> Self {
        DocumentCurrency {
            code: code.to_string(),
            rate: BigDecimal::from(1),
            rate_date: None,
            manual: false,
        }
    }
}

/// What the currency of a document comes to when it becomes final.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolved {
    /// The company currency: rate 1.
    Company(DocumentCurrency),
    /// A foreign currency with its rate.
    Foreign(DocumentCurrency),
    /// A refusal, with its message.
    Refused(&'static str),
}

/// The rate of `code` for a document dated `on`: the typed one, else the
/// last one of the rate table on or before that day. A foreign currency
/// needs the module (`obvia-currency`, active) and a currency of two
/// decimals (the document amounts are cents, docs/currency.md).
pub async fn resolve(
    conn: &mut PgConnection,
    code: &str,
    manual_rate: Option<&BigDecimal>,
    on: NaiveDate,
) -> RepositoryResult<Resolved> {
    let company = company_currency(conn).await?;
    if code == company {
        return Ok(Resolved::Company(DocumentCurrency::company(&company)));
    }
    let Some(hook) = crate::modules::hooks::currency_rates() else {
        return Ok(Resolved::Refused(CURRENCY_INACTIVE));
    };
    if !hook.active(conn).await? {
        return Ok(Resolved::Refused(CURRENCY_INACTIVE));
    }
    match decimals(conn, code).await? {
        None => return Ok(Resolved::Refused(CURRENCY_UNKNOWN)),
        Some(2) => {}
        Some(_) => return Ok(Resolved::Refused(DECIMALS_UNSUPPORTED)),
    }
    if let Some(rate) = manual_rate {
        return Ok(Resolved::Foreign(DocumentCurrency {
            code: code.to_string(),
            rate: rate.clone(),
            rate_date: None,
            manual: true,
        }));
    }
    Ok(match hook.rate_on(conn, code, on).await? {
        Some((rate, date)) => Resolved::Foreign(DocumentCurrency {
            code: code.to_string(),
            rate,
            rate_date: Some(date),
            manual: false,
        }),
        None => Resolved::Refused(NO_RATE),
    })
}

/// Whether a draft may be saved in `code`: the company currency always; a
/// foreign one with the module active, the currency active for the company
/// and two decimals. The message when not.
pub async fn check_draft_currency(
    conn: &mut PgConnection,
    code: &str,
) -> RepositoryResult<Option<&'static str>> {
    if code == company_currency(conn).await? {
        return Ok(None);
    }
    let Some(hook) = crate::modules::hooks::currency_rates() else {
        return Ok(Some(CURRENCY_INACTIVE));
    };
    if !hook.active(conn).await? {
        return Ok(Some(CURRENCY_INACTIVE));
    }
    match decimals(conn, code).await? {
        None => return Ok(Some(CURRENCY_UNKNOWN)),
        Some(2) => {}
        Some(_) => return Ok(Some(DECIMALS_UNSUPPORTED)),
    }
    if !hook.currency_active(conn, code).await? {
        return Ok(Some(CURRENCY_NOT_ACTIVE));
    }
    Ok(None)
}

/// The rate a draft shows: the typed one, else the one of the rate table
/// for its date (None when there is none or no module).
pub async fn indicative_rate(
    conn: &mut PgConnection,
    code: &str,
    on: NaiveDate,
) -> RepositoryResult<Option<(BigDecimal, NaiveDate)>> {
    if code == company_currency(conn).await? {
        return Ok(None);
    }
    match crate::modules::hooks::currency_rates() {
        Some(hook) if hook.active(conn).await? => hook.rate_on(conn, code, on).await,
        _ => Ok(None),
    }
}

/// The documents that carry a currency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentTable {
    Quotes,
    SalesOrders,
    Invoices,
    PurchaseInvoices,
    PurchaseOrders,
}

impl DocumentTable {
    pub const fn table(self) -> &'static str {
        match self {
            DocumentTable::Quotes => "quotes",
            DocumentTable::SalesOrders => "sales_orders",
            DocumentTable::Invoices => "invoices",
            DocumentTable::PurchaseInvoices => "purchase_invoices",
            DocumentTable::PurchaseOrders => "purchase_orders",
        }
    }
}

/// The currency fields of a draft as the client sends them: empty is
/// "unchanged" for the code (a client that does not know currencies keeps
/// what is stored) and "from the rate table" for the rate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CurrencyInput {
    pub code: Option<String>,
    pub rate: Option<BigDecimal>,
}

/// Reads `currency_code` and `currency_rate` of a document input; the
/// errors by field name.
pub fn parse_currency_input(
    code: &str,
    rate: &str,
    fields: &mut serde_json::Map<String, serde_json::Value>,
) -> CurrencyInput {
    let code = code.trim().to_ascii_uppercase();
    let code = if code.is_empty() {
        None
    } else if code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase()) {
        Some(code)
    } else {
        fields.insert("currency_code".into(), CURRENCY_UNKNOWN.into());
        None
    };
    let rate = parse_rate(rate)
        .map_err(|e| fields.insert("currency_rate".into(), e.into()))
        .ok()
        .flatten();
    CurrencyInput { code, rate }
}

/// Stores the currency of draft `id` dated `on`: the company currency at
/// rate 1, a typed rate as agreed, else the rate of the table for the
/// date (none yet: rate 1 without a date, and finalizing refuses until a
/// rate is there). Refuses a currency the company cannot use.
pub async fn store_draft(
    conn: &mut PgConnection,
    table: DocumentTable,
    id: Uuid,
    on: NaiveDate,
    input: &CurrencyInput,
) -> RepositoryResult<()> {
    let (current, manual): (String, bool) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT currency_code::text, currency_rate_manual FROM {} WHERE id = $1",
        table.table()
    )))
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let code = input.code.clone().unwrap_or(current.clone());
    if let Some(message) = check_draft_currency(conn, &code).await? {
        // A stored currency that is no longer usable may stay on a draft
        // that does not change it; finalizing checks again.
        if input.code.is_some() && code != current {
            return Err(crate::common::error::RepositoryError::VatRule(message));
        }
    }
    let company = company_currency(conn).await?;
    let (rate, date, manual): (BigDecimal, Option<NaiveDate>, bool) = if code == company {
        (BigDecimal::from(1), None, false)
    } else if let Some(rate) = &input.rate {
        (rate.clone(), None, true)
    } else if input.code.is_none() && manual {
        return Ok(());
    } else {
        match indicative_rate(conn, &code, on).await? {
            Some((rate, date)) => (rate, Some(date), false),
            None => (BigDecimal::from(1), None, false),
        }
    };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {} SET currency_code = $2, currency_rate = $3, currency_rate_date = $4,
             currency_rate_manual = $5
         WHERE id = $1",
        table.table()
    )))
    .bind(id)
    .bind(&code)
    .bind(&rate)
    .bind(date)
    .bind(manual)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Copies the currency of one document to another made from it (a quote
/// to its order or invoice, an order to its invoice). `freeze`: the rate
/// is kept as it is (a credit note takes the rate of the invoice it
/// credits, so the two net to zero in company currency).
pub async fn copy_currency(
    conn: &mut PgConnection,
    from: DocumentTable,
    from_id: Uuid,
    to: DocumentTable,
    to_id: Uuid,
    freeze: bool,
) -> RepositoryResult<()> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {to} t SET currency_code = f.currency_code, currency_rate = f.currency_rate,
             currency_rate_date = f.currency_rate_date,
             currency_rate_manual = f.currency_rate_manual OR $3
         FROM {from} f WHERE t.id = $1 AND f.id = $2",
        to = to.table(),
        from = from.table()
    )))
    .bind(to_id)
    .bind(from_id)
    .bind(freeze)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The stored currency of a document.
pub async fn of_document(
    conn: &mut PgConnection,
    table: DocumentTable,
    id: Uuid,
) -> RepositoryResult<DocumentCurrency> {
    let (code, rate, rate_date, manual): (String, BigDecimal, Option<NaiveDate>, bool) =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT currency_code::text, currency_rate, currency_rate_date, currency_rate_manual
             FROM {} WHERE id = $1",
            table.table()
        )))
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
    Ok(DocumentCurrency {
        code,
        rate,
        rate_date,
        manual,
    })
}

/// The currency of a draft as it becomes final on `on`: the company
/// currency, or the foreign one with the typed rate or the rate of the
/// table for that day, stored on the document. A credit note keeps the
/// rate of the invoice (`freeze` was set when it was made).
pub async fn finalize_currency(
    conn: &mut PgConnection,
    table: DocumentTable,
    id: Uuid,
    on: NaiveDate,
) -> RepositoryResult<Resolved> {
    let stored = of_document(conn, table, id).await?;
    let manual = stored.manual.then_some(&stored.rate);
    let resolved = resolve(conn, &stored.code, manual, on).await?;
    let (rate, date, manual) = match &resolved {
        Resolved::Refused(_) => return Ok(resolved),
        Resolved::Company(c) => (c.rate.clone(), None, false),
        Resolved::Foreign(c) => (
            c.rate.clone(),
            if c.manual {
                stored.rate_date
            } else {
                c.rate_date
            },
            c.manual,
        ),
    };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {} SET currency_rate = $2, currency_rate_date = $3, currency_rate_manual = $4
         WHERE id = $1",
        table.table()
    )))
    .bind(id)
    .bind(&rate)
    .bind(date)
    .bind(manual)
    .execute(&mut *conn)
    .await?;
    Ok(resolved)
}

/// The nets of the lines of a foreign document in company currency, so
/// that the base of each tax is converted once: each line is converted,
/// and the largest line of a tax takes the cent the rounding misses. The
/// VAT is then calculated on these bases, in company currency, as the
/// VAT Directive (art. 91) and WBTW art. 27 §2 ask: the taxable amount is
/// converted, the VAT follows from it.
pub fn company_nets(lines: &[(Uuid, BigDecimal)], rate: &BigDecimal) -> Vec<BigDecimal> {
    let mut nets: Vec<BigDecimal> = lines.iter().map(|(_, n)| convert(n, rate, 2)).collect();
    let mut taxes: Vec<Uuid> = lines.iter().map(|(t, _)| *t).collect();
    taxes.sort();
    taxes.dedup();
    for tax in taxes {
        let of_tax: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].0 == tax).collect();
        let base: BigDecimal = of_tax.iter().map(|i| &lines[*i].1).sum();
        let target = convert(&base, rate, 2);
        let sum: BigDecimal = of_tax.iter().map(|i| &nets[*i]).sum();
        let missing = &target - &sum;
        if missing.is_zero() {
            continue;
        }
        let largest = of_tax
            .iter()
            .copied()
            .max_by(|a, b| lines[*a].1.abs().cmp(&lines[*b].1.abs()).then(b.cmp(a)))
            .unwrap_or(of_tax[0]);
        nets[largest] = (&nets[largest] + missing).with_scale(2);
    }
    nets
}

/// Adds the amounts in the document currency to the lines of an entry
/// built in company currency, from the same entry built in the document
/// currency: by account and contact, in order. A line in company currency
/// whose document amount is not found gets 0.
pub fn with_amount_currency(
    company: &mut [JournalEntryLineInput],
    document: &[JournalEntryLineInput],
    code: &str,
) {
    let signed = |l: &JournalEntryLineInput| &l.debit - &l.credit;
    let mut taken = vec![false; document.len()];
    for line in company.iter_mut() {
        let found = document.iter().enumerate().position(|(i, d)| {
            !taken[i] && d.account_id == line.account_id && d.customer_id == line.customer_id
        });
        let amount = match found {
            Some(i) => {
                taken[i] = true;
                signed(&document[i])
            }
            None => BigDecimal::zero(),
        };
        line.amount_currency = Some(LineCurrency {
            code: code.to_string(),
            amount: amount.with_scale(2),
        });
    }
}

/// What a bank allocation settles of a foreign document.
#[derive(Clone, Debug, PartialEq)]
pub struct Settlement {
    /// In the document currency, without sign.
    pub amount_currency: BigDecimal,
    /// The carrying value of that part in company currency, without sign:
    /// what the receivable or payable line is credited or debited.
    pub carrying: BigDecimal,
    /// Bank minus carrying in the direction of the money: positive is a
    /// gain (more received, or less paid), in company currency.
    pub exchange_difference: BigDecimal,
}

/// The part of a document settled by `settled` (document currency) with
/// `bank` (company currency, without sign) when `open_currency` and
/// `open_company` are open: the carrying value is the open value in
/// proportion, and all of it when the rest is settled (so nothing stays
/// open in company currency). `incoming`: money received.
pub fn settle(
    bank: &BigDecimal,
    settled: &BigDecimal,
    open_currency: &BigDecimal,
    open_company: &BigDecimal,
    incoming: bool,
) -> Settlement {
    let carrying = if settled >= open_currency || open_currency.is_zero() {
        open_company.with_scale(2)
    } else {
        (open_company * settled / open_currency).with_scale_round(2, RoundingMode::HalfUp)
    };
    let difference = if incoming {
        bank - &carrying
    } else {
        &carrying - bank
    };
    Settlement {
        amount_currency: settled.with_scale(2),
        carrying,
        exchange_difference: difference.with_scale(2),
    }
}

/// What a company-currency payment of `bank` settles of a document in
/// another currency at `rate` on the payment day: `bank × rate`, at most
/// the open amount; a rest of one cent or less is settled too (it would
/// otherwise stay open for ever).
pub fn settled_by(bank: &BigDecimal, rate: &BigDecimal, open_currency: &BigDecimal) -> BigDecimal {
    let converted = to_document(bank, rate, 2);
    let cent = BigDecimal::new(1.into(), 2);
    if converted >= *open_currency || open_currency - &converted <= cent {
        open_currency.with_scale(2)
    } else {
        converted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(text: &str) -> BigDecimal {
        text.parse().unwrap()
    }

    #[test]
    fn conversion_divides_by_the_rate_and_rounds_half_away_from_zero() {
        assert_eq!(convert(&d("1000.00"), &d("1.1"), 2), d("909.09"));
        assert_eq!(convert(&d("-1000.00"), &d("1.1"), 2), d("-909.09"));
        assert_eq!(convert(&d("0.005"), &d("1"), 2), d("0.01"));
        // 1 EUR = 390.12 HUF, a forint company: the rate is HUF -> EUR.
        assert_eq!(
            convert(&d("100.00"), &(d("1") / d("390.12")), 2),
            d("39012.00")
        );
        assert_eq!(to_document(&d("952.38"), &d("1.05"), 2), d("1000.00"));
    }

    #[test]
    fn a_typed_rate_is_a_positive_decimal() {
        assert_eq!(parse_rate("1,0850").unwrap(), Some(d("1.0850")));
        assert_eq!(parse_rate("").unwrap(), None);
        assert_eq!(parse_rate("0").unwrap_err(), RATE_INVALID);
        assert!(parse_rate("1e5").is_err());
        assert!(parse_rate("-1").is_err());
    }

    #[test]
    fn the_base_of_a_tax_is_converted_once() {
        let a = Uuid::now_v7();
        let b = Uuid::now_v7();
        let lines = vec![
            (a, d("0.10")),
            (a, d("0.10")),
            (a, d("0.10")),
            (b, d("100.00")),
        ];
        let nets = company_nets(&lines, &d("1.5"));
        // 0.30 / 1.5 = 0.20; each line alone 0.07: the largest takes the
        // missing cent (the first on a tie).
        assert_eq!(&nets[0] + &nets[1] + &nets[2], d("0.20"));
        assert_eq!(nets[3], d("66.67"));
    }

    #[test]
    fn the_last_payment_takes_the_rest_of_the_carrying_value() {
        // USD 1000 invoiced at 1.10 (909.09 EUR), paid 600 USD at 1.20
        // (500.00 EUR), then 400 USD at 1.00 (400.00 EUR).
        let first = settle(
            &d("500.00"),
            &d("600.00"),
            &d("1000.00"),
            &d("909.09"),
            true,
        );
        assert_eq!(first.carrying, d("545.45"));
        assert_eq!(first.exchange_difference, d("-45.45"));
        let second = settle(&d("400.00"), &d("400.00"), &d("400.00"), &d("363.64"), true);
        assert_eq!(second.carrying, d("363.64"));
        assert_eq!(second.exchange_difference, d("36.36"));
        assert_eq!(&first.carrying + &second.carrying, d("909.09"));
        // A payment out: paying more is a loss.
        let out = settle(
            &d("952.38"),
            &d("1000.00"),
            &d("1000.00"),
            &d("909.09"),
            false,
        );
        assert_eq!(out.exchange_difference, d("-43.29"));
    }

    #[test]
    fn a_payment_settles_at_most_the_open_amount() {
        assert_eq!(
            settled_by(&d("952.38"), &d("1.05"), &d("1000.00")),
            d("1000.00")
        );
        assert_eq!(
            settled_by(&d("952.37"), &d("1.05"), &d("1000.00")),
            d("1000.00")
        );
        assert_eq!(
            settled_by(&d("500.00"), &d("1.05"), &d("1000.00")),
            d("525.00")
        );
        assert_eq!(
            settled_by(&d("2000.00"), &d("1.05"), &d("1000.00")),
            d("1000.00")
        );
    }

    #[test]
    fn the_foreign_amounts_follow_the_accounts() {
        let receivable = Uuid::now_v7();
        let revenue = Uuid::now_v7();
        let customer = Some(Uuid::now_v7());
        let line = |account, debit: &str, credit: &str, customer_id| JournalEntryLineInput {
            account_id: account,
            debit: d(debit),
            credit: d(credit),
            customer_id,
            ..Default::default()
        };
        let document = vec![
            line(receivable, "1000.00", "0", customer),
            line(revenue, "0", "1000.00", None),
        ];
        let mut company = vec![
            line(receivable, "909.09", "0", customer),
            line(revenue, "0", "909.09", None),
        ];
        with_amount_currency(&mut company, &document, "USD");
        assert_eq!(
            company[0].amount_currency.as_ref().unwrap().amount,
            d("1000.00")
        );
        assert_eq!(
            company[1].amount_currency.as_ref().unwrap().amount,
            d("-1000.00")
        );
        assert_eq!(company[1].amount_currency.as_ref().unwrap().code, "USD");
    }
}

#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    fn cents(v: i64) -> BigDecimal {
        BigDecimal::new(v.into(), 2)
    }

    proptest! {
        /// Converted per tax, the bases are each the converted base of the
        /// document, whatever the lines: the totals in company currency
        /// add up and the entry balances (net + VAT on the bases).
        #[test]
        fn converted_bases_are_the_converted_base_of_each_tax(
            nets in prop::collection::vec((0usize..3, -100_000i64..10_000_000), 1..12),
            rate_milli in 1i64..5_000_000,
        ) {
            let taxes = [Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)];
            let rate = BigDecimal::new(rate_milli.into(), 4);
            let lines: Vec<(Uuid, BigDecimal)> =
                nets.iter().map(|(t, n)| (taxes[*t], cents(*n))).collect();
            let converted = company_nets(&lines, &rate);
            for tax in taxes {
                let base: BigDecimal = lines.iter().filter(|l| l.0 == tax).map(|l| &l.1).sum();
                let sum: BigDecimal = lines
                    .iter()
                    .zip(&converted)
                    .filter(|(l, _)| l.0 == tax)
                    .map(|(_, c)| c)
                    .sum();
                prop_assert_eq!(sum, convert(&base, &rate, 2));
            }
            for (line, c) in lines.iter().zip(&converted) {
                prop_assert_eq!(c.fractional_digit_count(), 2);
                // Never more than a cent per line away from its own value.
                let alone = convert(&line.1, &rate, 2);
                prop_assert!((c - alone).abs() <= cents(lines.len() as i64));
            }
        }

        /// Partial payments never settle more than the document in either
        /// currency, and once the whole is settled nothing is left in
        /// company currency: carrying values add up to the booked value.
        #[test]
        fn partial_payments_add_up_to_the_booked_value(
            total in 1i64..100_000_000,
            parts in prop::collection::vec(1i64..100_000_000, 1..6),
            rate_milli in 1000i64..30_000,
            pay_rates in prop::collection::vec(1000i64..30_000, 6),
        ) {
            let rate = BigDecimal::new(rate_milli.into(), 4);
            let total = cents(total);
            let booked = convert(&total, &rate, 2);
            let (mut open, mut open_company) = (total.clone(), booked.clone());
            let mut carrying = BigDecimal::zero();
            let mut differences = BigDecimal::zero();
            let mut bank_total = BigDecimal::zero();
            for (i, part) in parts.iter().enumerate() {
                if open.is_zero() { break; }
                let pay_rate = BigDecimal::new(pay_rates[i].into(), 4);
                let bank = convert(&cents(*part).min(open.clone()), &pay_rate, 2);
                if bank.is_zero() { continue; }
                let settled = settled_by(&bank, &pay_rate, &open);
                let s = settle(&bank, &settled, &open, &open_company, true);
                prop_assert!(s.amount_currency <= open);
                prop_assert!(s.carrying <= open_company);
                // The allocation entry balances: bank = carrying + gain.
                prop_assert_eq!(&s.carrying + &s.exchange_difference, bank.clone());
                open -= &s.amount_currency;
                open_company -= &s.carrying;
                carrying += &s.carrying;
                differences += &s.exchange_difference;
                bank_total += &bank;
                if open.is_zero() {
                    prop_assert!(open_company.is_zero());
                }
            }
            prop_assert_eq!(&carrying + &open_company, booked);
            prop_assert_eq!(&carrying + &differences, bank_total);
        }
    }
}
