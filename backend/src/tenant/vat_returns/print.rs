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

//! The PDF of a return with a form layout (the Netherlands): the form in
//! its order, in whole euros, to type over on the tax authority's site.

use crate::common::i18n::Lang;
use crate::tenant::sales::print::{format_date, format_number};
use crate::tenant::vat_returns::model::VatReturnView;
use bigdecimal::BigDecimal;
use serde::Serialize;
use std::collections::BTreeMap;
use std::str::FromStr;

/// A return has no printable form (Belgium: no layout).
pub const NO_PRINT: &str = "Ehhez a bevalláshoz nincs nyomtatható nyomtatvány";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintRow {
    pub code: String,
    pub label: String,
    /// "" where the line has no such column.
    pub turnover: String,
    pub vat: String,
    /// A computed line (5a, the total): printed bold.
    pub computed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintSection {
    pub title: String,
    pub rows: Vec<PrintRow>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintReturn {
    pub company: String,
    pub vat_number: String,
    pub period: String,
    pub draft: bool,
    pub sections: Vec<PrintSection>,
}

fn lang_key(lang: Lang) -> &'static str {
    match lang {
        Lang::Hu => "hu",
        Lang::En => "en",
        Lang::Nl => "nl",
        Lang::Fr => "fr",
    }
}

/// The text of `texts` in `lang`, else Dutch, else any.
fn pick(texts: &BTreeMap<String, String>, lang: Lang) -> String {
    texts
        .get(lang_key(lang))
        .or_else(|| texts.get("nl"))
        .or_else(|| texts.values().next())
        .cloned()
        .unwrap_or_default()
}

/// What the PDF shows; `None` for a return without a layout or without
/// whole euros.
pub fn print_return(
    view: &VatReturnView,
    company: &str,
    vat_number: &str,
    lang: Lang,
) -> Option<PrintReturn> {
    let whole = view.whole_euros.as_ref()?;
    if view.layout.is_empty() {
        return None;
    }
    let euros =
        |text: &str| format_number(&BigDecimal::from_str(text).unwrap_or_default(), 0, lang);
    let grid = |code: &Option<String>| match code {
        None => String::new(),
        Some(code) => euros(whole.grids.get(code).map_or("0", String::as_str)),
    };
    let sections = view
        .layout
        .iter()
        .map(|section| PrintSection {
            title: pick(&section.title, lang),
            rows: section
                .rows
                .iter()
                .map(|row| {
                    let (turnover, vat) = match row.computed.as_deref() {
                        Some("due") => (String::new(), euros(&whole.due)),
                        Some("deductible") => (String::new(), euros(&whole.deductible)),
                        Some("balance") => (String::new(), euros(&whole.balance)),
                        _ => (grid(&row.turnover), grid(&row.vat)),
                    };
                    PrintRow {
                        code: row.code.clone(),
                        label: pick(&row.label, lang),
                        turnover,
                        vat,
                        computed: row.computed.is_some(),
                    }
                })
                .collect(),
        })
        .collect();
    Some(PrintReturn {
        company: company.to_string(),
        vat_number: vat_number.to_string(),
        period: format!(
            "{} - {}",
            format_date(view.period_start, lang),
            format_date(view.period_end, lang)
        ),
        draft: view.status == "draft",
        sections,
    })
}
