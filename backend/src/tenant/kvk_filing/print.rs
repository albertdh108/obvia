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

//! The PDF of the KvK filing: the balance sheet to type into the KvK portal.

use crate::common::i18n::{Lang, tr};
use crate::tenant::kvk_filing::layout::{ClassReason, Kind, SizeClass};
use crate::tenant::kvk_filing::view::KvkFilingView;
use crate::tenant::sales::print::{format_date, format_number};
use bigdecimal::BigDecimal;
use serde::Serialize;
use std::str::FromStr;

pub const TITLE_MICRO: &str = "Korlátozott mérleg (mikrovállalkozás)";
pub const TITLE_SMALL: &str = "Rövidített mérleg (kisvállalkozás, C modell)";
pub const CLASS_MICRO: &str = "Mikro";
pub const CLASS_SMALL: &str = "Kicsi";
pub const CLASS_LARGER: &str = "Közepes vagy nagy: ez a képernyő nem erre készült";
pub const CLASS_UNKNOWN: &str = "Nem dönthető el: adja meg az átlagos létszámot";
pub const REASON_TWO_YEARS: &str = "Két egymást követő mérlegfordulónapon ugyanaz";
pub const REASON_FIRST_YEAR: &str =
    "Első üzleti év: az első mérlegfordulónap dönt (BW 2:398, 1. bek.)";
pub const REASON_NO_PREVIOUS: &str = "Az előző év nincs az Obviában: erősítse meg";
pub const REASON_FIRST_DATE: &str =
    "Második üzleti év: még az első mérlegfordulónap dönt (BW 2:398, 1. bek.)";
pub const REASON_DIFFER: &str = "A két év eltér: a kategória csak két egymást követő mérlegfordulónap után változik, ezért az előző évi marad; erősítse meg a korábbi évek alapján";
pub const REASON_EMPLOYEES: &str = "Adja meg az átlagos létszámot a kategóriához";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintLine {
    pub label: String,
    pub official: String,
    pub current: String,
    pub previous: String,
    pub heading: bool,
    pub total: bool,
    pub level: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrintKvk {
    pub title: String,
    pub company: String,
    pub kvk_number: String,
    pub balance_date: String,
    pub previous_date: String,
    pub provisional: bool,
    pub lines: Vec<PrintLine>,
    pub balanced: bool,
    pub difference: String,
    pub class: String,
    pub reason: String,
    pub employees: String,
    pub small: bool,
}

fn amount(text: &Option<String>, lang: Lang) -> String {
    text.as_deref()
        .map(|t| format_number(&BigDecimal::from_str(t).unwrap_or_default(), 2, lang))
        .unwrap_or_default()
}

pub fn print(view: &KvkFilingView, lang: Lang) -> PrintKvk {
    let small = view.model == "small";
    PrintKvk {
        title: tr(if small { TITLE_SMALL } else { TITLE_MICRO }),
        company: view.company.clone(),
        kvk_number: view.kvk_number.clone().unwrap_or_default(),
        balance_date: format_date(view.balance_date, lang),
        previous_date: view
            .previous_date
            .map(|d| format_date(d, lang))
            .unwrap_or_default(),
        provisional: view.provisional,
        lines: view
            .lines
            .iter()
            .map(|l| PrintLine {
                label: l.label.clone(),
                official: if lang == Lang::Nl {
                    String::new()
                } else {
                    l.official.clone()
                },
                current: amount(&l.current, lang),
                previous: amount(&l.previous, lang),
                heading: l.kind == Kind::Heading,
                total: l.kind == Kind::Total,
                level: l.level,
            })
            .collect(),
        balanced: view.balanced,
        difference: amount(&Some(view.difference.clone()), lang),
        class: tr(match view.size.class {
            Some(SizeClass::Micro) => CLASS_MICRO,
            Some(SizeClass::Small) => CLASS_SMALL,
            Some(SizeClass::Larger) => CLASS_LARGER,
            None => CLASS_UNKNOWN,
        }),
        reason: tr(match view.size.reason {
            ClassReason::TwoYears => REASON_TWO_YEARS,
            ClassReason::FirstYear => REASON_FIRST_YEAR,
            ClassReason::FirstBalanceDate => REASON_FIRST_DATE,
            ClassReason::NoPreviousYear => REASON_NO_PREVIOUS,
            ClassReason::ClassesDiffer => REASON_DIFFER,
            ClassReason::EmployeesMissing => REASON_EMPLOYEES,
        }),
        employees: view.size.years[0]
            .employees
            .map(|e| e.to_string())
            .unwrap_or_default(),
        small,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tenant::kvk_filing::view::Choices;
    use crate::tenant::kvk_filing::view::tests::{books, view};

    #[test]
    fn test_print_in_dutch_and_english() {
        let v = view(
            &books(),
            Choices {
                model: Some("small".into()),
                employees: Some(4),
                previous_employees: None,
            },
        );
        let p = print(&v, Lang::Nl);
        assert!(p.small);
        assert_eq!(p.balance_date, "31/12/2027");
        assert_eq!(p.previous_date, "31/12/2026");
        assert_eq!(p.employees, "4");
        let e = p.lines.iter().find(|l| l.label.starts_with("E.")).unwrap();
        assert!(e.total && e.official.is_empty());
        assert_eq!(e.current, "24.000,00");
        let p = print(&v, Lang::En);
        assert_eq!(p.lines[0].official, "A. Vaste activa");
        assert!(p.lines[0].heading);
    }
}
