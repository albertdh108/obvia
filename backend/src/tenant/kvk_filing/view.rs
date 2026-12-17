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

//! The view of the KvK filing from the books: lines, check, size class.

use crate::common::i18n::Lang;
use crate::countries::dated::Source;
use crate::tenant::kvk_filing::layout::{
    AccountBalance, ClassReason, Kind, Layout, SizeClass, Thresholds, Unmapped, YearFigures,
    class_of, compute, decide, meets, money,
};
use crate::tenant::kvk_filing::repository::{AccountRow, KvkBooks};
use bigdecimal::{BigDecimal, Zero};
use chrono::{Days, NaiveDate};
use serde::Serialize;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct LineView {
    pub id: String,
    pub kind: Kind,
    pub level: u8,
    /// In the language of the request.
    pub label: String,
    /// The Dutch name, as in the law and the KvK portal.
    pub official: String,
    pub current: Option<String>,
    pub previous: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct SizeYear {
    pub balance_date: NaiveDate,
    pub assets: String,
    /// `None`: the fiscal year is not in Obvia.
    pub turnover: Option<String>,
    pub employees: Option<u32>,
    pub micro: Option<bool>,
    pub small: Option<bool>,
    pub micro_limits: Thresholds,
    pub small_limits: Thresholds,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct SizeView {
    pub class: Option<SizeClass>,
    pub reason: ClassReason,
    /// The user must confirm the class (earlier years decide, or a figure
    /// is missing).
    pub confirm: bool,
    /// This year first, then the previous year when there is one.
    pub years: Vec<SizeYear>,
    pub sources: Vec<Source>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct KvkFilingView {
    pub fiscal_year_id: Uuid,
    pub fiscal_year: String,
    pub balance_date: NaiveDate,
    /// The previous balance date, when there is one (not the first year).
    pub previous_date: Option<NaiveDate>,
    /// The fiscal year is not closed: provisional figures.
    pub provisional: bool,
    pub company: String,
    pub kvk_number: Option<String>,
    /// "micro" or "small": the layout shown.
    pub model: String,
    pub law: String,
    pub source: Source,
    pub lines: Vec<LineView>,
    pub balanced: bool,
    pub difference: String,
    pub previous_balanced: Option<bool>,
    pub unmapped: Vec<Unmapped>,
    pub size: SizeView,
}

/// What the view needs besides the books.
pub struct Rules<'a> {
    pub layout: &'a Layout,
    pub source: &'a Source,
    /// Micro and small limits for this year and for the previous year.
    pub limits: (&'a Thresholds, &'a Thresholds),
    pub previous_limits: (&'a Thresholds, &'a Thresholds),
    pub sources: Vec<Source>,
}

pub struct Choices {
    pub model: Option<String>,
    pub employees: Option<u32>,
    pub previous_employees: Option<u32>,
}

fn turnover(layout: &Layout, accounts: &[AccountRow]) -> BigDecimal {
    accounts
        .iter()
        .filter(|a| layout.is_turnover(a.reference_code.as_deref()))
        .fold(BigDecimal::zero(), |sum, a| sum - &a.movement)
}

pub fn build(books: &KvkBooks, rules: &Rules, choices: &Choices, lang: Lang) -> KvkFilingView {
    let layout = rules.layout;
    let balances: Vec<AccountBalance> = books
        .accounts
        .iter()
        .map(|a| AccountBalance {
            code: a.code.clone(),
            name: a.name.clone(),
            rgs: a.reference_code.clone(),
            current: &a.before + &a.movement,
            previous: a.before.clone(),
        })
        .collect();

    // The size class: the assets by the small layout (every asset line).
    let full = compute(layout, &layout.models["small"], &balances);
    let current = YearFigures {
        assets: full.assets.0.clone(),
        turnover: Some(turnover(layout, &books.accounts)),
        employees: choices.employees,
    };
    let first_year = !books.has_history;
    let previous = (!first_year).then(|| YearFigures {
        assets: full.assets.1.clone(),
        turnover: books
            .previous_year
            .as_ref()
            .map(|_| turnover(layout, &books.previous_accounts)),
        employees: choices.previous_employees,
    });
    let this_class = class_of(rules.limits.0, rules.limits.1, &current);
    let previous_class = previous
        .as_ref()
        .map(|f| class_of(rules.previous_limits.0, rules.previous_limits.1, f));
    let (class, reason) = decide(
        this_class,
        previous_class,
        first_year,
        books.previous_is_first,
    );
    let previous_date = (!first_year).then(|| books.year.start_date - Days::new(1));
    let year_view = |date, f: &YearFigures, limits: (&Thresholds, &Thresholds)| SizeYear {
        balance_date: date,
        assets: money(&f.assets),
        turnover: f.turnover.as_ref().map(money),
        employees: f.employees,
        micro: meets(limits.0, f),
        small: meets(limits.1, f),
        micro_limits: limits.0.clone(),
        small_limits: limits.1.clone(),
    };
    let mut years = vec![year_view(books.year.end_date, &current, rules.limits)];
    if let (Some(f), Some(date)) = (&previous, previous_date) {
        years.push(year_view(date, f, rules.previous_limits));
    }

    let model_name = match choices.model.as_deref() {
        Some(m @ ("micro" | "small")) => m.to_string(),
        _ if class == Some(SizeClass::Micro) => "micro".to_string(),
        _ => "small".to_string(),
    };
    let model = &layout.models[&model_name];
    let computed = compute(layout, model, &balances);
    let lines = model
        .lines
        .iter()
        .filter_map(|line| {
            let amounts = computed.amounts.get(&line.id);
            // Besluit modellen jaarrekening art. 4 lid 3: items without an
            // amount (this year and last year) are left out.
            if line.kind == Kind::Item
                && amounts.is_none_or(|(c, p)| c.is_zero() && (first_year || p.is_zero()))
            {
                return None;
            }
            Some(LineView {
                id: line.id.clone(),
                kind: line.kind,
                level: line.level,
                label: line.label.get(lang).to_string(),
                official: line.label.nl.clone(),
                current: (line.kind != Kind::Heading)
                    .then(|| money(&amounts.map(|a| a.0.clone()).unwrap_or_default())),
                previous: (line.kind != Kind::Heading && !first_year)
                    .then(|| money(&amounts.map(|a| a.1.clone()).unwrap_or_default())),
            })
        })
        .collect();
    KvkFilingView {
        fiscal_year_id: books.year.id,
        fiscal_year: books.year.name.clone(),
        balance_date: books.year.end_date,
        previous_date,
        provisional: !books.year.closed(),
        company: books.company.clone(),
        kvk_number: books.kvk_number.clone(),
        model: model_name,
        law: model.law.clone(),
        source: rules.source.clone(),
        lines,
        balanced: computed.difference.0.is_zero() && computed.unmapped.is_empty(),
        difference: money(&computed.difference.0),
        previous_balanced: (!first_year).then(|| computed.difference.1.is_zero()),
        unmapped: computed.unmapped,
        size: SizeView {
            class,
            reason,
            confirm: !reason.confirmed(),
            years,
            sources: rules.sources.clone(),
        },
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tenant::annual_accounts::model::FiscalYearRef;
    use crate::tenant::kvk_filing::layout::tests::{d, layout};

    fn row(code: &str, rgs: Option<&str>, before: &str, movement: &str) -> AccountRow {
        AccountRow {
            code: code.into(),
            name: format!("Rekening {code}"),
            reference_code: rgs.map(str::to_string),
            before: d(before),
            movement: d(movement),
        }
    }

    fn year(name: &str, start: &str, end: &str) -> FiscalYearRef {
        FiscalYearRef {
            id: Uuid::nil(),
            name: name.into(),
            start_date: start.parse().unwrap(),
            end_date: end.parse().unwrap(),
            status: "open".into(),
        }
    }

    pub fn books() -> KvkBooks {
        KvkBooks {
            year: year("2027", "2027-01-01", "2027-12-31"),
            previous_year: Some(year("2026", "2026-01-01", "2026-12-31")),
            accounts: vec![
                row("0500", Some("BEivGokGea"), "-18000", "0"),
                row("0550", Some("BEivOreOvw"), "-2000", "0"),
                row("1010", Some("BLimBanRba"), "20000", "3000"),
                row("1300", Some("BVorDebHad"), "0", "1210"),
                row("1500", Some("BSchBepBla"), "0", "-210"),
                row("8000", Some("WOmzNopOlh"), "0", "-4000"),
            ],
            previous_accounts: vec![row("8000", Some("WOmzNopOlh"), "0", "-2000")],
            has_history: true,
            previous_is_first: false,
            company: "Test BV".into(),
            kvk_number: Some("12345678".into()),
        }
    }

    fn limits(assets: &str, turnover: &str, employees: u32) -> Thresholds {
        Thresholds {
            assets: d(assets),
            turnover: d(turnover),
            employees_below: employees,
        }
    }

    pub fn view(books: &KvkBooks, choices: Choices) -> KvkFilingView {
        let layout = layout();
        let micro = limits("450000", "900000", 10);
        let small = limits("7500000", "15000000", 50);
        let source = Source {
            law: "BMJ".into(),
            url: None,
            note: None,
        };
        let rules = Rules {
            layout: &layout,
            source: &source,
            limits: (&micro, &small),
            previous_limits: (&micro, &small),
            sources: vec![],
        };
        build(books, &rules, &choices, Lang::En)
    }

    fn none() -> Choices {
        Choices {
            model: None,
            employees: None,
            previous_employees: None,
        }
    }

    #[test]
    fn test_micro_by_default_with_last_year() {
        let v = view(&books(), none());
        assert_eq!(v.model, "micro");
        assert_eq!(v.size.class, Some(SizeClass::Micro));
        assert_eq!(v.size.reason, ClassReason::TwoYears);
        assert!(!v.size.confirm);
        assert_eq!(v.size.years[0].assets, "24210.00");
        assert_eq!(v.size.years[0].turnover.as_deref(), Some("4000.00"));
        assert_eq!(v.size.years[1].assets, "20000.00");
        assert_eq!(v.size.years[1].turnover.as_deref(), Some("2000.00"));
        let lines: Vec<(&str, &str, Option<&str>, Option<&str>)> = v
            .lines
            .iter()
            .map(|l| {
                (
                    l.id.as_str(),
                    l.label.as_str(),
                    l.current.as_deref(),
                    l.previous.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                ("VLA", "Current assets", Some("24210.00"), Some("20000.00")),
                ("TA", "Total assets", Some("24210.00"), Some("20000.00")),
                ("EV", "Equity", Some("24000.00"), Some("20000.00")),
                (
                    "S1",
                    "Debts due within one year",
                    Some("210.00"),
                    Some("0.00")
                ),
                ("S", "Debts", Some("210.00"), Some("0.00")),
                (
                    "TP",
                    "Total liabilities and equity",
                    Some("24210.00"),
                    Some("20000.00")
                ),
            ]
        );
        assert_eq!(v.lines[0].official, "Vlottende activa");
        assert!(v.balanced && v.previous_balanced == Some(true));
        assert_eq!(v.previous_date, "2026-12-31".parse().ok());
        assert!(v.provisional);
    }

    #[test]
    fn test_small_model_on_request_and_first_year() {
        let mut first = books();
        first.has_history = false;
        first.previous_year = None;
        for a in &mut first.accounts {
            a.movement = &a.movement + &a.before;
            a.before = BigDecimal::zero();
        }
        let v = view(
            &first,
            Choices {
                model: Some("small".into()),
                employees: Some(2),
                previous_employees: None,
            },
        );
        assert_eq!(v.model, "small");
        assert_eq!(v.size.reason, ClassReason::FirstYear);
        assert_eq!(v.size.years.len(), 1);
        assert_eq!(v.size.years[0].employees, Some(2));
        assert!(v.previous_date.is_none());
        assert!(v.lines.iter().all(|l| l.previous.is_none()));
        let e = v.lines.iter().find(|l| l.id == "E").unwrap();
        assert_eq!(e.current.as_deref(), Some("24000.00"));
        let h = v.lines.iter().find(|l| l.id == "H.VI").unwrap();
        assert_eq!(h.current.as_deref(), Some("6000.00"));
        assert!(
            v.lines
                .iter()
                .any(|l| l.kind == Kind::Heading && l.current.is_none())
        );
        assert!(v.balanced);
    }

    #[test]
    fn test_unbalanced_and_unknown_class() {
        let mut b = books();
        b.accounts.push(row("2999", Some("BXyz"), "0", "10"));
        b.accounts[0].movement = d("-600000");
        b.accounts[2].movement = d("600000");
        b.previous_year = None;
        let v = view(&b, none());
        assert!(!v.balanced);
        assert_eq!(v.unmapped[0].code, "2999");
        // Assets above the micro limit, turnover within it, employees not
        // known: undecided.
        assert_eq!(v.size.class, None);
        assert_eq!(v.size.reason, ClassReason::EmployeesMissing);
        assert!(v.size.confirm);
        assert_eq!(v.model, "small");
        assert_eq!(v.size.years[1].turnover, None);
    }
}
