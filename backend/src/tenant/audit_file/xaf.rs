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

//! The XML Auditfile Financieel (XAF) 4.0 of the Dutch tax authority
//! (version 4.0.3, ODB, package of 10 April 2025): the books of one fiscal
//! year, or a period of it, for an auditor or the Belastingdienst.
//! See docs/country-nl.md, "XAF audit file".
//!
//! The file follows `XmlAuditfileFinancieel4.0.xsd` element by element, in
//! UTF-8, amounts with two decimals and a point, no thousands separator;
//! dates as YYYY-MM-DD. Texts longer than the schema allows are cut.

use crate::tenant::vat_return::xml::escape;
use bigdecimal::{BigDecimal, RoundingMode, Zero};
use chrono::NaiveDate;
use std::fmt::Write;

/// The namespace of the schema (its targetNamespace; the explanation names
/// another, the test file of the ODB uses this one).
pub const NAMESPACE: &str =
    "http://www.odb.belastingdienst.nl/Belastingdienst/BCPP/1.1/structures/XmlauditfileXAF_4.0";
pub const SOFTWARE: &str = "Obvia";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Address {
    pub street: Option<String>,
    pub number: Option<String>,
    pub number_extension: Option<String>,
    pub city: Option<String>,
    pub postal_code: Option<String>,
    pub country: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Company {
    /// The KvK number.
    pub commerce_nr: Option<String>,
    pub name: String,
    pub tax_country: String,
    /// The VAT identification number.
    pub tax_id: String,
    pub address: Option<Address>,
}

/// A customer or supplier with its balance (debit positive) at the start
/// and the end of the export.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Party {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub commerce_nr: Option<String>,
    pub tax_country: Option<String>,
    pub tax_id: Option<String>,
    /// B both, C customer, S supplier.
    pub kind: &'static str,
    pub opening: BigDecimal,
    pub closing: BigDecimal,
    pub address: Option<Address>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Account {
    pub id: String,
    pub name: String,
    /// A balance sheet account (B), else profit and loss (P).
    pub balance: bool,
    pub rgs: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VatCode {
    pub id: String,
    pub name: String,
    pub to_pay: Option<String>,
    pub to_claim: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Period {
    pub number: u32,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vat {
    pub id: String,
    pub percent: BigDecimal,
    /// Debit positive.
    pub amount: BigDecimal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub nr: String,
    pub account: String,
    pub doc_ref: String,
    pub eff_date: NaiveDate,
    pub description: String,
    /// Debit positive, credit negative.
    pub amount: BigDecimal,
    pub party: Option<String>,
    pub invoice: Option<String>,
    pub vat: Vec<Vat>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transaction {
    pub nr: String,
    pub description: String,
    pub period: u32,
    pub date: NaiveDate,
    pub user: Option<String>,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Journal {
    pub id: String,
    pub name: String,
    /// B bank, M memorial, P purchases, S sales.
    pub kind: Option<&'static str>,
    pub offset_account: Option<String>,
    pub transactions: Vec<Transaction>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AuditFile {
    pub fiscal_year: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub currency: String,
    pub created: NaiveDate,
    pub software_version: String,
    pub rgs_version: Option<String>,
    pub company: Company,
    pub parties: Vec<Party>,
    pub accounts: Vec<Account>,
    pub vat_codes: Vec<VatCode>,
    pub periods: Vec<Period>,
    /// Balance per account (debit positive) at the start of the export.
    pub opening: Vec<(String, BigDecimal)>,
    pub journals: Vec<Journal>,
}

/// `2027`, or `2026-2027` for a year over two calendar years.
pub fn fiscal_year_label(start: NaiveDate, end: NaiveDate) -> String {
    use chrono::Datelike;
    if start.year() == end.year() {
        start.year().to_string()
    } else {
        format!("{}-{}", start.year(), end.year())
    }
}

/// One period per calendar month of the year, the first and last cut to
/// the year (at most 24: a fiscal year is shorter than two years).
pub fn months(start: NaiveDate, end: NaiveDate) -> Vec<Period> {
    use chrono::{Datelike, Months};
    let mut periods = Vec::new();
    let mut from = start;
    while from <= end {
        let first = from.with_day(1).unwrap_or(from);
        let next = first + Months::new(1);
        let to = (next - chrono::Days::new(1)).min(end);
        periods.push(Period {
            number: periods.len() as u32 + 1,
            start: from,
            end: to,
        });
        from = next;
    }
    periods
}

/// The number of the period a date falls in (the last when after it).
pub fn period_of(periods: &[Period], date: NaiveDate) -> u32 {
    periods
        .iter()
        .find(|p| p.start <= date && date <= p.end)
        .or(periods.last())
        .map_or(1, |p| p.number)
}

/// At most `max` characters.
fn cut(text: &str, max: usize) -> String {
    let text: String = text.trim().chars().take(max).collect();
    text.trim_end().to_string()
}

/// An e-mail address as an `xsd:token` (no spaces inside).
fn token(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join("")
}

/// Two letters, else nothing (the schema: length 2, no digits).
fn country(code: Option<&str>) -> Option<String> {
    code.map(|c| c.trim().to_uppercase())
        .filter(|c| c.chars().count() == 2 && c.chars().all(|ch| ch.is_alphabetic()))
}

/// Always two decimals, a point, no sign (the side goes in its own element).
fn money(amount: &BigDecimal) -> String {
    let rounded = amount.abs().with_scale_round(2, RoundingMode::HalfUp);
    if rounded.is_zero() {
        "0.00".to_string()
    } else {
        rounded.with_scale(2).to_string()
    }
}

fn side(amount: &BigDecimal) -> &'static str {
    if amount < &BigDecimal::zero() {
        "C"
    } else {
        "D"
    }
}

struct Out {
    text: String,
    depth: usize,
}

impl Out {
    fn open(&mut self, tag: &str) {
        let _ = writeln!(self.text, "{}<{tag}>", "  ".repeat(self.depth));
        self.depth += 1;
    }
    fn close(&mut self, tag: &str) {
        self.depth -= 1;
        let _ = writeln!(self.text, "{}</{tag}>", "  ".repeat(self.depth));
    }
    fn leaf(&mut self, tag: &str, value: &str) {
        let _ = writeln!(
            self.text,
            "{}<{tag}>{}</{tag}>",
            "  ".repeat(self.depth),
            escape(value)
        );
    }
    fn maybe(&mut self, tag: &str, value: Option<&str>) {
        if let Some(value) = value.filter(|v| !v.trim().is_empty()) {
            self.leaf(tag, value);
        }
    }
    fn address(&mut self, address: &Address) {
        self.open("streetAddress");
        self.maybe(
            "streetname",
            address.street.as_deref().map(|s| cut(s, 100)).as_deref(),
        );
        self.maybe(
            "number",
            address.number.as_deref().map(|s| cut(s, 15)).as_deref(),
        );
        self.maybe(
            "numberExtension",
            address
                .number_extension
                .as_deref()
                .map(|s| cut(s, 999))
                .as_deref(),
        );
        self.maybe(
            "city",
            address.city.as_deref().map(|s| cut(s, 50)).as_deref(),
        );
        self.maybe(
            "postalCode",
            address
                .postal_code
                .as_deref()
                .map(|s| cut(s, 10))
                .as_deref(),
        );
        self.maybe("country", country(address.country.as_deref()).as_deref());
        self.close("streetAddress");
    }
}

/// Debit and credit totals and the number of lines.
fn totals<'a>(amounts: impl Iterator<Item = &'a BigDecimal>) -> (usize, BigDecimal, BigDecimal) {
    let mut count = 0;
    let mut debit = BigDecimal::zero();
    let mut credit = BigDecimal::zero();
    for amount in amounts {
        count += 1;
        if amount < &BigDecimal::zero() {
            credit -= amount;
        } else {
            debit += amount;
        }
    }
    (count, debit, credit)
}

/// The audit file as XML text.
pub fn write(file: &AuditFile) -> String {
    let mut out = Out {
        text: String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"),
        depth: 0,
    };
    let _ = writeln!(out.text, "<auditfile xmlns=\"{NAMESPACE}\">");
    out.depth = 1;
    out.open("header");
    out.leaf("fiscalYear", &file.fiscal_year);
    out.leaf("startDate", &file.start.to_string());
    out.leaf("endDate", &file.end.to_string());
    out.leaf("curCode", &file.currency);
    out.leaf("dateCreated", &file.created.to_string());
    out.leaf("softwareDesc", SOFTWARE);
    out.leaf("softwareVersion", &cut(&file.software_version, 20));
    out.maybe(
        "RGSVersion",
        file.rgs_version.as_deref().map(|v| cut(v, 20)).as_deref(),
    );
    out.close("header");

    let c = &file.company;
    out.open("company");
    out.maybe(
        "Commercenr",
        c.commerce_nr.as_deref().map(|v| cut(v, 100)).as_deref(),
    );
    out.leaf("companyName", &cut(&c.name, 255));
    out.leaf(
        "taxRegistrationCountry",
        &country(Some(&c.tax_country)).unwrap_or_else(|| "NL".into()),
    );
    out.leaf("taxRegIdent", &cut(&c.tax_id, 30));
    if let Some(address) = &c.address {
        out.address(address);
    }

    out.open("customersSuppliers");
    for p in &file.parties {
        out.open("customerSupplier");
        out.leaf("custSupID", &cut(&p.id, 35));
        out.maybe("custSupName", Some(&cut(&p.name, 50)));
        out.maybe("eMail", p.email.as_deref().map(token).as_deref());
        out.maybe(
            "commerceNr",
            p.commerce_nr.as_deref().map(|v| cut(v, 100)).as_deref(),
        );
        out.maybe(
            "taxRegistrationCountry",
            country(p.tax_country.as_deref()).as_deref(),
        );
        out.maybe(
            "taxRegIdent",
            p.tax_id.as_deref().map(|v| cut(v, 30)).as_deref(),
        );
        out.leaf("custSupTp", p.kind);
        out.leaf("opBalDesc", &money(&p.opening));
        out.leaf("opBalTp", side(&p.opening));
        out.leaf("clBalDesc", &money(&p.closing));
        out.leaf("clBalTp", side(&p.closing));
        if let Some(address) = &p.address {
            out.address(address);
        }
        out.close("customerSupplier");
    }
    out.close("customersSuppliers");

    if !file.accounts.is_empty() {
        out.open("generalLedger");
        for a in &file.accounts {
            out.open("ledgerAccount");
            out.leaf("accID", &cut(&a.id, 35));
            out.leaf("accDesc", &cut(&a.name, 255));
            out.leaf("accTp", if a.balance { "B" } else { "P" });
            out.maybe("RGScode", a.rgs.as_deref().map(|v| cut(v, 255)).as_deref());
            out.close("ledgerAccount");
        }
        out.close("generalLedger");
    }

    out.open("vatCodes");
    for v in &file.vat_codes {
        out.open("vatCode");
        out.leaf("vatID", &cut(&v.id, 35));
        out.leaf("vatDesc", &cut(&v.name, 100));
        out.maybe("vatToPayAccID", v.to_pay.as_deref());
        out.maybe("vatToClaimAccID", v.to_claim.as_deref());
        out.close("vatCode");
    }
    out.close("vatCodes");

    out.open("periods");
    for p in &file.periods {
        out.open("period");
        out.leaf("periodNumber", &p.number.to_string());
        out.leaf("startDatePeriod", &p.start.to_string());
        out.leaf("endDatePeriod", &p.end.to_string());
        out.close("period");
    }
    out.close("periods");

    let opening: Vec<&(String, BigDecimal)> =
        file.opening.iter().filter(|(_, a)| !a.is_zero()).collect();
    let (count, debit, credit) = totals(opening.iter().map(|(_, a)| a));
    out.open("openingBalance");
    out.leaf("linesCount", &count.to_string());
    out.leaf("totalDebit", &money(&debit));
    out.leaf("totalCredit", &money(&credit));
    for (index, (account, amount)) in opening.iter().enumerate() {
        out.open("obLine");
        out.leaf("nr", &(index + 1).to_string());
        out.leaf("accID", account);
        out.leaf("amnt", &money(amount));
        out.leaf("amntTp", side(amount));
        out.close("obLine");
    }
    out.close("openingBalance");

    let all = file
        .journals
        .iter()
        .flat_map(|j| j.transactions.iter())
        .flat_map(|t| t.lines.iter())
        .map(|l| &l.amount);
    let (count, debit, credit) = totals(all);
    out.open("transactions");
    out.leaf("linesCount", &count.to_string());
    out.leaf("totalDebit", &money(&debit));
    out.leaf("totalCredit", &money(&credit));
    for j in &file.journals {
        out.open("journal");
        out.leaf("jrnID", &cut(&j.id, 35));
        out.leaf("desc", &j.name);
        out.maybe("jrnTp", j.kind);
        out.maybe("offsetAccID", j.offset_account.as_deref());
        for t in &j.transactions {
            out.open("transaction");
            out.leaf("nr", &cut(&t.nr, 35));
            out.maybe("desc", Some(&t.description));
            out.leaf("periodNumber", &t.period.to_string());
            out.leaf("trDt", &t.date.to_string());
            out.leaf("Source", SOFTWARE);
            out.maybe("User", t.user.as_deref().map(|u| cut(u, 999)).as_deref());
            for l in &t.lines {
                out.open("trLine");
                out.leaf("nr", &cut(&l.nr, 35));
                out.leaf("accID", &cut(&l.account, 35));
                out.leaf("docRef", &cut(&l.doc_ref, 255));
                out.leaf("effDate", &l.eff_date.to_string());
                out.maybe("desc", Some(&l.description));
                out.leaf("amnt", &money(&l.amount));
                out.leaf("amntTp", side(&l.amount));
                out.maybe(
                    "custSupID",
                    l.party.as_deref().map(|p| cut(p, 35)).as_deref(),
                );
                out.maybe(
                    "invRef",
                    l.invoice.as_deref().map(|i| cut(i, 255)).as_deref(),
                );
                for v in l.vat.iter().take(99) {
                    out.open("vat");
                    out.leaf("vatID", &cut(&v.id, 35));
                    out.leaf(
                        "vatPerc",
                        &v.percent
                            .abs()
                            .with_scale_round(3, RoundingMode::HalfUp)
                            .normalized()
                            .to_string(),
                    );
                    out.leaf("vatAmnt", &money(&v.amount));
                    out.leaf("vatAmntTp", side(&v.amount));
                    out.close("vat");
                }
                out.close("trLine");
            }
            out.close("transaction");
        }
        out.close("journal");
    }
    out.close("transactions");
    out.close("company");
    out.text.push_str("</auditfile>\n");
    out.text
}

/// Validates `xml` against the official schema when OBVIA_XAF_XSD names
/// the file XmlAuditfileFinancieel4.0.xsd (from the ODB package
/// "XML Auditfile Financieel XAF 4.0.3"; not kept in git: its licence does
/// not say it may be redistributed). Needs `java` (javax.xml.validation)
/// or `xmllint`. `None` when the variable is not set.
#[cfg(test)]
pub(crate) fn validates_against_the_xsd(name: &str, xml: &str) -> Option<bool> {
    use std::path::Path;
    use std::process::Command;
    let Ok(xsd) = std::env::var("OBVIA_XAF_XSD") else {
        eprintln!("OBVIA_XAF_XSD not set: XSD validation skipped");
        return None;
    };
    let validator = Path::new(env!("CARGO_MANIFEST_DIR")).join("testing/xsd/XsdValidate.java");
    let out_dir = std::env::temp_dir().join(format!("obvia-xaf-{}", std::process::id()));
    std::fs::create_dir_all(&out_dir).unwrap();
    let file = out_dir.join(name);
    std::fs::write(&file, xml).unwrap();
    let status = Command::new("java")
        .arg(&validator)
        .arg(&xsd)
        .arg(&file)
        .status()
        .or_else(|_| {
            Command::new("xmllint")
                .arg("--noout")
                .arg("--schema")
                .arg(&xsd)
                .arg(&file)
                .status()
        })
        .expect("java or xmllint");
    let _ = std::fs::remove_file(&file);
    Some(status.success())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::str::FromStr;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    fn day(y: i32, m: u32, dd: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, dd).unwrap()
    }

    pub fn sample() -> AuditFile {
        let start = day(2027, 1, 1);
        let end = day(2027, 12, 31);
        let periods = months(start, end);
        AuditFile {
            fiscal_year: fiscal_year_label(start, end),
            start,
            end,
            currency: "EUR".into(),
            created: day(2028, 2, 1),
            software_version: "0.1.0".into(),
            rgs_version: Some("3.9".into()),
            company: Company {
                commerce_nr: Some("12345678".into()),
                name: "Voorbeeld & Zonen B.V.".into(),
                tax_country: "NL".into(),
                tax_id: "NL001234567B01".into(),
                address: Some(Address {
                    street: Some("Dorpsstraat".into()),
                    number: Some("12".into()),
                    number_extension: Some("A".into()),
                    city: Some("Utrecht".into()),
                    postal_code: Some("3511 AB".into()),
                    country: Some("NL".into()),
                }),
            },
            parties: vec![Party {
                id: "c1".into(),
                name: "Klant met een naam die veel langer is dan vijftig tekens".into(),
                email: Some("info@klant.example".into()),
                tax_country: Some("NL".into()),
                tax_id: Some("NL009876543B01".into()),
                kind: "C",
                opening: d("0"),
                closing: d("121"),
                ..Default::default()
            }],
            accounts: vec![
                Account {
                    id: "1300".into(),
                    name: "Debiteuren".into(),
                    balance: true,
                    rgs: Some("BVorDebHad".into()),
                },
                Account {
                    id: "1500".into(),
                    name: "Af te dragen btw".into(),
                    balance: true,
                    rgs: Some("BSchBepBtwAfo".into()),
                },
                Account {
                    id: "0500".into(),
                    name: "Eigen vermogen".into(),
                    balance: true,
                    rgs: None,
                },
                Account {
                    id: "8000".into(),
                    name: "Omzet".into(),
                    balance: false,
                    rgs: Some("WOmzNopOlh".into()),
                },
            ],
            vat_codes: vec![VatCode {
                id: "S21".into(),
                name: "Btw hoog 21%".into(),
                to_pay: Some("1500".into()),
                to_claim: None,
            }],
            periods: periods.clone(),
            opening: vec![
                ("1300".into(), d("50")),
                ("0500".into(), d("-50")),
                ("8000".into(), d("0")),
            ],
            journals: vec![Journal {
                id: "VK".into(),
                name: "Verkoop".into(),
                kind: Some("S"),
                offset_account: None,
                transactions: vec![Transaction {
                    nr: "1".into(),
                    description: "Factuur 2027/00001".into(),
                    period: period_of(&periods, day(2027, 3, 4)),
                    date: day(2027, 3, 4),
                    user: Some("Jan".into()),
                    lines: vec![
                        Line {
                            nr: "1".into(),
                            account: "1300".into(),
                            doc_ref: "2027/00001".into(),
                            eff_date: day(2027, 3, 4),
                            description: "Klant".into(),
                            amount: d("121"),
                            party: Some("c1".into()),
                            invoice: Some("2027/00001".into()),
                            vat: vec![Vat {
                                id: "S21".into(),
                                percent: d("21.00"),
                                amount: d("-21"),
                            }],
                        },
                        Line {
                            nr: "2".into(),
                            account: "8000".into(),
                            doc_ref: "2027/00001".into(),
                            eff_date: day(2027, 3, 4),
                            description: "Omzet".into(),
                            amount: d("-100"),
                            party: None,
                            invoice: None,
                            vat: vec![],
                        },
                        Line {
                            nr: "3".into(),
                            account: "1500".into(),
                            doc_ref: "2027/00001".into(),
                            eff_date: day(2027, 3, 4),
                            description: "Btw".into(),
                            amount: d("-21"),
                            party: None,
                            invoice: None,
                            vat: vec![],
                        },
                    ],
                }],
            }],
        }
    }

    #[test]
    fn test_fiscal_year_and_months() {
        assert_eq!(
            fiscal_year_label(day(2027, 1, 1), day(2027, 12, 31)),
            "2027"
        );
        assert_eq!(
            fiscal_year_label(day(2026, 7, 1), day(2027, 6, 30)),
            "2026-2027"
        );
        let periods = months(day(2026, 7, 15), day(2027, 6, 30));
        assert_eq!(periods.len(), 12);
        assert_eq!(periods[0].start, day(2026, 7, 15));
        assert_eq!(periods[0].end, day(2026, 7, 31));
        assert_eq!(periods[7].end, day(2027, 2, 28));
        assert_eq!(periods[11].number, 12);
        assert_eq!(period_of(&periods, day(2027, 3, 1)), 9);
    }

    #[test]
    fn test_header_company_and_totals() {
        let xml = write(&sample());
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<auditfile xmlns=\""));
        assert!(xml.contains("<fiscalYear>2027</fiscalYear>"));
        assert!(xml.contains("<RGSVersion>3.9</RGSVersion>"));
        assert!(xml.contains("<companyName>Voorbeeld &amp; Zonen B.V.</companyName>"));
        assert!(xml.contains("<numberExtension>A</numberExtension>"));
        assert!(xml.contains(
            "<custSupName>Klant met een naam die veel langer is dan vijftig</custSupName>"
        ));
        assert!(xml.contains("<clBalDesc>121.00</clBalDesc>"));
        assert!(xml.contains("<RGScode>BVorDebHad</RGScode>"));
        // Opening: lines with a balance only, totals equal.
        assert!(xml.contains(
            "<openingBalance>\n      <linesCount>2</linesCount>\n      <totalDebit>50.00</totalDebit>\n      <totalCredit>50.00</totalCredit>"
        ));
        assert!(xml.contains(
            "<transactions>\n      <linesCount>3</linesCount>\n      <totalDebit>121.00</totalDebit>\n      <totalCredit>121.00</totalCredit>"
        ));
        assert!(xml.contains("<periodNumber>3</periodNumber>"));
        assert!(xml.contains("<vatPerc>21</vatPerc>"));
        let flat: String = xml.split_whitespace().collect();
        assert!(flat.contains("<vatAmnt>21.00</vatAmnt><vatAmntTp>C</vatAmntTp>"));
        assert!(flat.contains("<amnt>100.00</amnt><amntTp>C</amntTp>"));
        assert!(xml.ends_with("  </company>\n</auditfile>\n"));
    }

    #[test]
    fn test_money() {
        assert_eq!(money(&d("0")), "0.00");
        assert_eq!(money(&d("-0.004")), "0.00");
        assert_eq!(money(&d("-1234567.5")), "1234567.50");
        assert_eq!(money(&d("0.125")), "0.13");
        assert_eq!(side(&d("0")), "D");
    }

    #[test]
    fn test_country_codes_are_two_letters() {
        assert_eq!(country(Some("nl")).as_deref(), Some("NL"));
        assert_eq!(country(Some("NLD")), None);
        assert_eq!(country(Some("1A")), None);
        assert_eq!(token(" a b@c "), "ab@c");
    }

    /// See [`validates_against_the_xsd`]: set OBVIA_XAF_XSD to run it.
    #[test]
    fn test_xaf_validates_against_the_official_xsd() {
        let mut empty = sample();
        empty.parties.clear();
        empty.vat_codes.clear();
        empty.opening.clear();
        empty.journals.clear();
        empty.company.address = None;
        for (name, file) in [("sample.xaf", sample()), ("empty.xaf", empty)] {
            if let Some(valid) = validates_against_the_xsd(name, &write(&file)) {
                assert!(valid, "{name} does not validate against the XAF 4.0 XSD");
            }
        }
    }
}
