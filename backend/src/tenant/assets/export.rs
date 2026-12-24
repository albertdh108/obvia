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

//! The asset register (Odoo: Depreciation Schedule) as CSV and PDF: per
//! asset the gross value at the start, additions, disposals, the gross
//! value at the end, the depreciation at the start, of the period, taken
//! out, at the end, and the book value; then the total.

use crate::common::i18n::{current, tr};
use crate::common::report_table::{ReportTable, TableRow};
use crate::tenant::assets::model::{Register, RegisterAmounts};
use crate::tenant::sales::print::{format_date, format_number};
use crate::tenant::stock_valuation::export::plain;
use bigdecimal::BigDecimal;

pub const TITLE: &str = "Tárgyieszköz-nyilvántartás";
pub const PERIOD: &str = "Időszak";
pub const ASSET: &str = "Eszköz";
pub const MODEL: &str = "Eszközmodell";
pub const ACQUIRED: &str = "Beszerzés dátuma";
pub const GROSS_START: &str = "Bruttó érték kezdete";
pub const ADDITIONS: &str = "Növekedés";
pub const DISPOSALS: &str = "Csökkenés";
pub const GROSS_END: &str = "Bruttó érték vége";
pub const DEPR_START: &str = "Értékcsökkenés kezdete";
pub const DEPR_YEAR: &str = "Értékcsökkenés az időszakban";
pub const DEPR_REMOVED: &str = "Kivezetett értékcsökkenés";
pub const DEPR_END: &str = "Értékcsökkenés vége";
pub const BOOK_END: &str = "Nettó könyv szerinti érték";
pub const TOTAL: &str = "Összesen";

pub fn table(register: &Register, for_csv: bool) -> ReportTable {
    let lang = current();
    let num = |v: &BigDecimal| {
        if for_csv {
            plain(v, 2, lang)
        } else {
            format_number(v, 2, lang)
        }
    };
    let amounts = |a: &RegisterAmounts| {
        vec![
            num(&a.gross_start),
            num(&a.additions),
            num(&a.disposals),
            num(&a.gross_end),
            num(&a.depreciation_start),
            num(&a.depreciation_year),
            num(&a.depreciation_removed),
            num(&a.depreciation_end),
            num(&a.book_end),
        ]
    };
    let mut rows: Vec<TableRow> = register
        .rows
        .iter()
        .map(|r| {
            let mut cells = vec![
                r.name.clone(),
                r.model_name.clone(),
                format_date(r.acquisition_date, lang),
            ];
            cells.extend(amounts(&r.amounts));
            TableRow {
                cells,
                strong: false,
            }
        })
        .collect();
    let mut cells = vec![tr(TOTAL), String::new(), String::new()];
    cells.extend(amounts(&register.total));
    rows.push(TableRow {
        cells,
        strong: true,
    });
    ReportTable {
        title: tr(TITLE),
        subtitle: format!(
            "{}: {} - {}",
            tr(PERIOD),
            format_date(register.date_from, lang),
            format_date(register.date_to, lang)
        ),
        header: [
            ASSET,
            MODEL,
            ACQUIRED,
            GROSS_START,
            ADDITIONS,
            DISPOSALS,
            GROSS_END,
            DEPR_START,
            DEPR_YEAR,
            DEPR_REMOVED,
            DEPR_END,
            BOOK_END,
        ]
        .iter()
        .map(|h| tr(h))
        .collect(),
        rows,
        numeric_from: 3,
        notes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::i18n::Lang;
    use crate::tenant::assets::model::RegisterRow;
    use uuid::Uuid;

    #[tokio::test]
    async fn the_register_csv_has_a_row_and_the_total() {
        let a = RegisterAmounts {
            additions: "1000".parse().unwrap(),
            gross_end: "1000".parse().unwrap(),
            depreciation_year: "250".parse().unwrap(),
            depreciation_end: "250".parse().unwrap(),
            book_end: "750".parse().unwrap(),
            ..Default::default()
        };
        let register = Register {
            date_from: "2026-01-01".parse().unwrap(),
            date_to: "2026-12-31".parse().unwrap(),
            rows: vec![RegisterRow {
                asset_id: Uuid::nil(),
                name: "Laptop".into(),
                model_name: "Computers".into(),
                acquisition_date: "2026-01-01".parse().unwrap(),
                status: "open".into(),
                amounts: a.clone(),
            }],
            total: a,
        };
        let csv =
            crate::common::i18n::scope(Lang::En, async { table(&register, true).csv() }).await;
        assert!(csv.contains("Laptop;Computers;"), "{csv}");
        assert!(
            csv.contains(";0.00;1000.00;0.00;1000.00;0.00;250.00;0.00;250.00;750.00"),
            "{csv}"
        );
        assert!(csv.contains("Total;;;0.00;1000.00"));
    }
}
