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

//! CSV and PDF of the partner reports, in the language of the request.
//! The CSV is for a spreadsheet: `;` between the fields, a decimal comma
//! (point in English), no thousands separator, a byte order mark.

use crate::common::i18n::{Lang, current, tr};
use crate::common::pdf::{PdfGenError, PdfGenerator, PdfTemplates};
use crate::tenant::partner_reports::aging::BUCKETS;
use crate::tenant::partner_reports::model::*;
use crate::tenant::sales::print::{format_date, format_number};
use bigdecimal::{BigDecimal, RoundingMode};
use serde::Serialize;

pub const AGED_RECEIVABLE: &str = "Vevők korosítása";
pub const AGED_PAYABLE: &str = "Szállítók korosítása";
pub const PARTNER_LEDGER: &str = "Partnerkarton";
pub const AS_OF: &str = "Fordulónap";
pub const PERIOD: &str = "Időszak";
pub const PARTNER: &str = "Partner";
pub const NUMBER: &str = "Szám";
pub const DATE: &str = "Dátum";
pub const DUE_DATE: &str = "Fizetési határidő";
pub const DAYS: &str = "Napok";
pub const TOTAL: &str = "Összesen";
pub const ENTRY: &str = "Könyvelési tétel";
pub const ACCOUNT: &str = "Főkönyvi számla";
pub const DESCRIPTION: &str = "Leírás";
pub const DEBIT: &str = "Tartozik";
pub const CREDIT: &str = "Követel";
pub const BALANCE: &str = "Egyenleg";
pub const OPENING: &str = "Nyitó egyenleg";
pub const KIND_OPENING_ITEM: &str = "Nyitó tétel";
pub const KIND_PAYMENT: &str = "Banki tétel";
pub const KIND_OTHER: &str = "Egyéb könyvelés";

/// The title of an aged balance.
pub fn aged_title(side: Side) -> String {
    tr(match side {
        Side::Receivable => AGED_RECEIVABLE,
        Side::Payable => AGED_PAYABLE,
    })
}

/// The number shown for an item: its own, or what it is.
pub fn item_label(item: &AgedItem) -> String {
    match item.kind.as_str() {
        "opening_item" if item.number.is_empty() => tr(KIND_OPENING_ITEM),
        "payment" => tr(KIND_PAYMENT),
        "other" => tr(KIND_OTHER),
        _ => item.number.clone(),
    }
}

fn plain(value: &BigDecimal, lang: Lang) -> String {
    let text = format!("{:.2}", value.with_scale_round(2, RoundingMode::HalfUp));
    match lang {
        Lang::En => text,
        _ => text.replace('.', ","),
    }
}

fn field(text: &str) -> String {
    if text.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// A CSV document: a byte order mark, then the rows.
pub fn csv(rows: &[Vec<String>]) -> String {
    let mut out = String::from("\u{feff}");
    for row in rows {
        let fields: Vec<String> = row.iter().map(|f| field(f)).collect();
        out.push_str(&fields.join(";"));
        out.push_str("\r\n");
    }
    out
}

fn bucket_headers() -> Vec<String> {
    BUCKETS.iter().map(|b| tr(b)).collect()
}

/// The aged balance as CSV: one row per item, its amount in its bucket,
/// then the total per partner and the grand total.
pub fn aged_csv(report: &AgedReport) -> String {
    let lang = current();
    let mut header = vec![tr(PARTNER), tr(NUMBER), tr(DATE), tr(DUE_DATE), tr(DAYS)];
    header.extend(bucket_headers());
    header.push(tr(TOTAL));
    let mut rows = vec![header];
    let amounts = |buckets: &[BigDecimal; 6], total: &BigDecimal| {
        let mut out: Vec<String> = buckets.iter().map(|b| plain(b, lang)).collect();
        out.push(plain(total, lang));
        out
    };
    for p in &report.partners {
        for item in &p.items {
            let mut row = vec![
                p.name.clone(),
                item_label(item),
                item.date.to_string(),
                item.due_date.to_string(),
                item.days.max(0).to_string(),
            ];
            let mut buckets: [BigDecimal; 6] = Default::default();
            buckets[item.bucket] = item.amount.clone();
            row.extend(amounts(&buckets, &item.amount));
            rows.push(row);
        }
        let mut row = vec![
            p.name.clone(),
            tr(TOTAL),
            String::new(),
            String::new(),
            String::new(),
        ];
        row.extend(amounts(&p.buckets, &p.total));
        rows.push(row);
    }
    let mut row = vec![
        tr(TOTAL),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    ];
    row.extend(amounts(&report.buckets, &report.total));
    rows.push(row);
    csv(&rows)
}

/// The partner ledger as CSV: per partner its opening balance, the lines
/// with the running balance.
pub fn ledger_csv(ledger: &PartnerLedger) -> String {
    let lang = current();
    let mut rows = vec![vec![
        tr(PARTNER),
        tr(DATE),
        tr(ENTRY),
        tr(ACCOUNT),
        tr(DESCRIPTION),
        tr(DEBIT),
        tr(CREDIT),
        tr(BALANCE),
    ]];
    for p in &ledger.partners {
        rows.push(vec![
            p.name.clone(),
            ledger.date_from.to_string(),
            String::new(),
            String::new(),
            tr(OPENING),
            String::new(),
            String::new(),
            plain(&p.opening, lang),
        ]);
        for l in &p.lines {
            rows.push(vec![
                p.name.clone(),
                l.date.to_string(),
                l.display_number.clone(),
                l.account_code.clone(),
                l.description.clone(),
                plain(&l.debit, lang),
                plain(&l.credit, lang),
                plain(&l.balance, lang),
            ]);
        }
    }
    rows.push(vec![
        tr(TOTAL),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        plain(&ledger.debit, lang),
        plain(&ledger.credit, lang),
        plain(&ledger.closing, lang),
    ]);
    csv(&rows)
}

/// What the PDF templates print: every text ready.
#[derive(Serialize)]
pub struct PrintTable {
    pub title: String,
    pub subtitle: String,
    pub header: Vec<String>,
    /// Rows; `strong` rows are totals.
    pub rows: Vec<PrintRow>,
}

#[derive(Serialize)]
pub struct PrintRow {
    pub cells: Vec<String>,
    pub strong: bool,
}

pub fn aged_print(report: &AgedReport) -> PrintTable {
    let lang = current();
    let money = |v: &BigDecimal| format_number(v, 2, lang);
    let mut header = vec![tr(PARTNER), tr(DUE_DATE)];
    header.extend(bucket_headers());
    header.push(tr(TOTAL));
    let mut rows = Vec::new();
    for p in &report.partners {
        let mut cells = vec![p.name.clone(), String::new()];
        cells.extend(p.buckets.iter().map(money));
        cells.push(money(&p.total));
        rows.push(PrintRow {
            cells,
            strong: true,
        });
        for item in &p.items {
            let mut cells = vec![
                format!("  {}", item_label(item)),
                format_date(item.due_date, lang),
            ];
            cells.extend((0..6).map(|b| {
                if b == item.bucket {
                    money(&item.amount)
                } else {
                    String::new()
                }
            }));
            cells.push(money(&item.amount));
            rows.push(PrintRow {
                cells,
                strong: false,
            });
        }
    }
    let mut cells = vec![tr(TOTAL), String::new()];
    cells.extend(report.buckets.iter().map(money));
    cells.push(money(&report.total));
    rows.push(PrintRow {
        cells,
        strong: true,
    });
    PrintTable {
        title: aged_title(report.side),
        subtitle: format!("{}: {}", tr(AS_OF), format_date(report.as_of, lang)),
        header,
        rows,
    }
}

pub fn ledger_print(ledger: &PartnerLedger) -> PrintTable {
    let lang = current();
    let money = |v: &BigDecimal| format_number(v, 2, lang);
    let header = vec![
        tr(DATE),
        tr(ENTRY),
        tr(DESCRIPTION),
        tr(DEBIT),
        tr(CREDIT),
        tr(BALANCE),
    ];
    let mut rows = Vec::new();
    for p in &ledger.partners {
        rows.push(PrintRow {
            cells: vec![
                p.name.clone(),
                String::new(),
                tr(OPENING),
                String::new(),
                String::new(),
                money(&p.opening),
            ],
            strong: true,
        });
        for l in &p.lines {
            rows.push(PrintRow {
                cells: vec![
                    format_date(l.date, lang),
                    l.display_number.clone(),
                    l.description.clone(),
                    money(&l.debit),
                    money(&l.credit),
                    money(&l.balance),
                ],
                strong: false,
            });
        }
    }
    rows.push(PrintRow {
        cells: vec![
            tr(TOTAL),
            String::new(),
            String::new(),
            money(&ledger.debit),
            money(&ledger.credit),
            money(&ledger.closing),
        ],
        strong: true,
    });
    PrintTable {
        title: tr(PARTNER_LEDGER),
        subtitle: format!(
            "{}: {} - {}",
            tr(PERIOD),
            format_date(ledger.date_from, lang),
            format_date(ledger.date_to, lang)
        ),
        header,
        rows,
    }
}

pub fn aged_pdf(report: &AgedReport) -> Result<Vec<u8>, PdfGenError> {
    PdfGenerator::gen_pdf_temporary(&PdfTemplates::AgedBalanceView, aged_print(report))
}

pub fn ledger_pdf(ledger: &PartnerLedger) -> Result<Vec<u8>, PdfGenError> {
    PdfGenerator::gen_pdf_temporary(&PdfTemplates::PartnerLedgerView, ledger_print(ledger))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::i18n::scope;
    use crate::tenant::partner_reports::aging::{PartnerBalance, RawItem, build};
    use chrono::NaiveDate;
    use std::collections::BTreeMap;
    use uuid::Uuid;

    fn report() -> AgedReport {
        let a = Uuid::now_v7();
        let d = |s: &str| s.parse::<NaiveDate>().unwrap();
        build(
            Side::Receivable,
            d("2026-12-23"),
            vec![RawItem {
                customer_id: Some(a),
                kind: "invoice".to_string(),
                id: None,
                number: "2026/00001".to_string(),
                date: d("2026-10-01"),
                due_date: d("2026-10-31"),
                amount: "1055.25".parse().unwrap(),
            }],
            vec![PartnerBalance {
                customer_id: Some(a),
                name: "Klant; BV".to_string(),
                balance: "1055.25".parse().unwrap(),
                other_date: None,
            }],
            &BTreeMap::new(),
        )
    }

    #[tokio::test]
    async fn the_csv_is_for_a_spreadsheet() {
        let text = scope(Lang::Nl, async { aged_csv(&report()) }).await;
        assert!(text.starts_with('\u{feff}'));
        let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(
            lines[1],
            "\"Klant; BV\";2026/00001;2026-10-01;2026-10-31;53;0,00;0,00;1055,25;0,00;0,00;0,00;1055,25"
        );
        assert!(lines[3].ends_with(";1055,25"));
        let english = scope(Lang::En, async { aged_csv(&report()) }).await;
        assert!(english.contains(";1055.25"));
    }

    #[tokio::test]
    async fn the_pdf_prints() {
        let pdf = scope(Lang::Fr, async { aged_pdf(&report()) })
            .await
            .unwrap();
        assert!(pdf.starts_with(b"%PDF"));
    }
}
