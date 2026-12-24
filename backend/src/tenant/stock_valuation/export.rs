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

//! The Stock Valuation report as CSV and PDF, in the language of the
//! request: per product its category, method, quantity, unit value and
//! value, under it the warehouses; the totals per category; the stock
//! accounts against the books and the warnings as notes.

use crate::common::i18n::{Lang, current, tr};
use crate::common::report_table::{ReportTable, TableRow};
use crate::tenant::sales::print::{format_date, format_number};
use crate::tenant::stock_valuation::model::ValuationReport;
use bigdecimal::{BigDecimal, RoundingMode, Zero};

pub const TITLE: &str = "Készletértékelés";
pub const AS_OF: &str = "Fordulónap";
pub const PRODUCT: &str = "Termék";
pub const CATEGORY: &str = "Kategória";
pub const METHOD: &str = "Költségszámítás";
pub const QUANTITY: &str = "Mennyiség";
pub const UNIT_VALUE: &str = "Egységérték";
pub const VALUE: &str = "Érték";
pub const TOTAL: &str = "Összesen";
pub const ACCOUNT_LINE: &str = "Főkönyv {0}";
pub const BOOKS: &str = "könyvelés";
pub const DIFFERENCE: &str = "különbözet";
pub const MANUAL: &str = "manuális értékelés: a számla csak a zárótételnél egyezik";
pub const METHOD_FIFO: &str = "FIFO";
pub const METHOD_AVERAGE: &str = "Átlagár (AVCO)";
pub const METHOD_STANDARD: &str = "Standard ár";
pub const WARN_NOT_STARTED: &str = "A készletértékelés nincs elindítva";
pub const WARN_PENDING: &str = "Vannak még nem értékelt készletmozgások";
pub const WARN_WAITING: &str = "Vannak könyvelésre váró rétegek (nincs nyitott üzleti év)";
pub const WARN_ACCOUNTS: &str = "A készletszámla egyenlege eltér az értékeléstől";
pub const WARN_QUANTITY: &str =
    "Egyes termékeknél a rétegek mennyisége eltér a készlettől (hiányzó nyitókészlet?)";

pub(crate) fn plain(value: &BigDecimal, decimals: i64, lang: Lang) -> String {
    let rounded = value.with_scale_round(decimals, RoundingMode::HalfUp);
    // A zero keeps its decimals (bigdecimal writes a bare 0).
    let text = if rounded.is_zero() && decimals > 0 {
        format!("0.{}", "0".repeat(decimals as usize))
    } else {
        rounded.to_string()
    };
    match lang {
        Lang::En => text,
        _ => text.replace('.', ","),
    }
}

pub fn method_label(method: &str) -> String {
    tr(match method {
        "average" => METHOD_AVERAGE,
        "standard" => METHOD_STANDARD,
        _ => METHOD_FIFO,
    })
}

pub fn warning_label(code: &str) -> String {
    tr(match code {
        "not_started" => WARN_NOT_STARTED,
        "pending_movements" => WARN_PENDING,
        "waiting_entries" => WARN_WAITING,
        "accounts_differ" => WARN_ACCOUNTS,
        _ => WARN_QUANTITY,
    })
}

/// The report as a table; `for_csv` writes plain numbers (no thousands
/// separator), the PDF formatted ones.
pub fn table(report: &ValuationReport, for_csv: bool) -> ReportTable {
    let lang = current();
    let num = |v: &BigDecimal, d: i64| {
        if for_csv {
            plain(v, d, lang)
        } else {
            format_number(v, d, lang)
        }
    };
    let mut rows = Vec::new();
    for r in &report.rows {
        rows.push(TableRow {
            cells: vec![
                r.product_name.clone(),
                r.category_name.clone(),
                method_label(&r.cost_method),
                num(&r.quantity, 2),
                num(&r.unit_value, 4),
                num(&r.value, 2),
            ],
            strong: false,
        });
        for l in &r.locations {
            rows.push(TableRow {
                cells: vec![
                    format!("  {}", l.warehouse_name),
                    String::new(),
                    String::new(),
                    num(&l.quantity, 2),
                    String::new(),
                    num(&l.value, 2),
                ],
                strong: false,
            });
        }
    }
    for c in &report.categories {
        rows.push(TableRow {
            cells: vec![
                format!("{} {}", tr(TOTAL), c.name),
                c.name.clone(),
                String::new(),
                String::new(),
                String::new(),
                num(&c.value, 2),
            ],
            strong: true,
        });
    }
    rows.push(TableRow {
        cells: vec![
            tr(TOTAL),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            num(&report.total, 2),
        ],
        strong: true,
    });
    let mut notes: Vec<String> = report
        .accounts
        .iter()
        .map(|a| {
            let mut text = format!(
                "{} {}: {} {}, {} {}, {} {}",
                crate::common::i18n::tr_format(ACCOUNT_LINE, &a.account_code),
                a.account_name,
                tr(VALUE).to_lowercase(),
                num(&a.valuation, 2),
                tr(BOOKS),
                num(&a.book_balance, 2),
                tr(DIFFERENCE),
                num(&a.difference, 2),
            );
            if a.periodic {
                text.push_str(&format!(" ({})", tr(MANUAL)));
            }
            text
        })
        .collect();
    notes.extend(report.warnings.iter().map(|w| warning_label(w)));
    ReportTable {
        title: tr(TITLE),
        subtitle: format!("{}: {}", tr(AS_OF), format_date(report.as_of, lang)),
        header: vec![
            tr(PRODUCT),
            tr(CATEGORY),
            tr(METHOD),
            tr(QUANTITY),
            tr(UNIT_VALUE),
            tr(VALUE),
        ],
        rows,
        numeric_from: 3,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tenant::stock_valuation::model::*;
    use uuid::Uuid;

    fn d(text: &str) -> BigDecimal {
        text.parse().unwrap()
    }

    #[tokio::test]
    async fn the_csv_has_the_rows_totals_and_warnings() {
        let report = ValuationReport {
            as_of: "2026-12-31".parse().unwrap(),
            start_date: None,
            rows: vec![ReportRow {
                product_id: Uuid::nil(),
                product_name: "=cmd".into(),
                category_name: "Alles".into(),
                cost_method: "fifo".into(),
                valuation: "perpetual".into(),
                quantity: d("5"),
                value: d("35"),
                unit_value: d("7"),
                stock_quantity: d("5"),
                locations: vec![LocationValue {
                    warehouse_name: "Gent".into(),
                    quantity: d("5"),
                    value: d("35"),
                }],
            }],
            categories: vec![CategoryTotal {
                name: "Alles".into(),
                valuation: "perpetual".into(),
                value: d("35"),
            }],
            total: d("35"),
            accounts: vec![],
            warnings: vec!["accounts_differ".into()],
            pending_movements: 0,
            waiting_entries: 0,
            failures: Vec::new(),
        };
        let csv = crate::common::i18n::scope(Lang::En, async { table(&report, true).csv() }).await;
        assert!(csv.contains("'=cmd;Alles;FIFO;5.00;7.0000;35.00"));
        assert!(csv.contains("  Gent;;;5.00;;35.00"));
        assert!(csv.contains("The stock account balance differs from the valuation"));
    }
}
