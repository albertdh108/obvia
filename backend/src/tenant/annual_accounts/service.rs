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

//! The annual account of a fiscal year: figures from the books, rubrics
//! typed in, last year's figures, checks, and the PDF and XBRL files.

use crate::common::AppStateInterface;
use crate::common::i18n::{Lang, current, tr, tr_format};
use crate::common::pdf::{PdfGenerator, PdfTemplates};
use crate::common::service::BaseService;
use crate::tenant::accounting_error::{AccountingServiceError, AccountingServiceResult};
use crate::tenant::annual_accounts::dto::{
    CompanyInput, PreviousFilingInput, SaveInput, YearQuery, check_value, opening_code,
    parse_year_id,
};
use crate::tenant::annual_accounts::figures::{
    Figures, book_codes, from_books, previous_value, unmapped,
};
use crate::tenant::annual_accounts::model::{
    AnnualAccountView, CellView, Check, ColumnView, CompanySettings, Download, RowView, TableView,
    YearData,
};
use crate::tenant::annual_accounts::pack::{Cell, Labels, Model, Period, Table, taxonomy};
use crate::tenant::annual_accounts::xbrl::{
    CompanyData, Filing, LISTS, ListItem, Officer, read_previous, write,
};
use bigdecimal::{BigDecimal, Signed, Zero};
use chrono::NaiveDate;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

pub const YEAR_NOT_FOUND: &str = "Az üzleti év nem található";
pub const FILING_INVALID: &str = "A fájl nem olvasható XBRL-fájlként";
pub const FILING_EMPTY: &str = "A fájlban nincs a mintának megfelelő adat";
pub const PROVISIONAL: &str =
    "Az üzleti év nincs lezárva: ideiglenes beszámoló, az eredmény az átvitt eredményben szerepel";
pub const BALANCE_DIFFERS: &str = "Az eszközök és a források összege eltér: {0}";
pub const NEGATIVE_RUBRICS: &str = "Negatív összeg olyan rovatban, amely nem lehet negatív: {0}";
pub const UNMAPPED_ACCOUNTS: &str =
    "Egyenleggel rendelkező számlák, amelyek egyik rovatba sem kerülnek: {0}";
pub const LEGAL_FORM_MISSING: &str = "Adja meg a cég jogi formáját";
pub const ENTERPRISE_NUMBER_MISSING: &str =
    "A cég vállalkozásszáma hiányzik (Saját adatok, adószám)";
pub const ADDRESS_MISSING: &str = "A cég címe hiányos (Saját adatok)";
pub const OFFICERS_MISSING: &str = "Adja meg legalább egy vezető tisztségviselőt";
pub const LAST_DEED_MISSING: &str = "Adja meg az alapszabály vagy módosítása közzétételét említő legutóbbi irat letétbe helyezésének dátumát";
pub const DEBTS_BREAKDOWN: &str = "A 8912 és 8913 rovat összege nem egyezik a 17-es rovattal ({0})";
pub const MEETING_MISSING: &str = "Adja meg a közgyűlés dátumát";
pub const PREVIOUS_MISSING: &str =
    "Nincs előző évi adat: töltse fel a tavalyi beszámoló XBRL-fájlját, vagy írja be a számokat";
pub const PREVIOUS_FILING_YEAR: &str = "A feltöltött fájl nem az előző üzleti évről szól ({0})";
pub const PREVIOUS_DATES_MISSING: &str =
    "Adja meg az előző üzleti év kezdetét és végét (az előző év adataihoz)";
pub const FILING_VALUES_DROPPED: &str =
    "A tavalyi fájl néhány értéke nem felel meg a rovatnak, ezért kimaradt: {0}";
pub const XBRL_HAS_ERRORS: &str =
    "Az XBRL-fájl csak hibák nélkül tölthető le: javítsa az ellenőrzések hibáit";

pub trait AnnualAccountsService {
    fn company(&self) -> impl Future<Output = AccountingServiceResult<CompanySettings>> + Send;
    fn save_company(
        &self,
        input: &CompanyInput,
    ) -> impl Future<Output = AccountingServiceResult<CompanySettings>> + Send;
    fn get(
        &self,
        query: &YearQuery,
    ) -> impl Future<Output = AccountingServiceResult<AnnualAccountView>> + Send;
    fn save(
        &self,
        input: &SaveInput,
    ) -> impl Future<Output = AccountingServiceResult<AnnualAccountView>> + Send;
    fn previous_filing(
        &self,
        input: &PreviousFilingInput,
    ) -> impl Future<Output = AccountingServiceResult<AnnualAccountView>> + Send;
    fn remove_previous_filing(
        &self,
        query: &YearQuery,
    ) -> impl Future<Output = AccountingServiceResult<AnnualAccountView>> + Send;
    fn xbrl(
        &self,
        query: &YearQuery,
    ) -> impl Future<Output = AccountingServiceResult<Download>> + Send;
    fn pdf(
        &self,
        query: &YearQuery,
    ) -> impl Future<Output = AccountingServiceResult<Download>> + Send;
}

/// The language of the taxonomy labels: Dutch, French, else English.
pub fn label_lang(lang: Lang) -> &'static str {
    match lang {
        Lang::Nl => "nl",
        Lang::Fr => "fr",
        _ => "en",
    }
}

pub fn label(labels: &Labels, lang: &str) -> String {
    labels
        .get(lang)
        .or_else(|| labels.get("en"))
        .or_else(|| labels.get("nl"))
        .cloned()
        .unwrap_or_default()
}

fn list_in(items: &[ListItem], lang: &str) -> Vec<ListItem> {
    let mut out: Vec<ListItem> = items
        .iter()
        .map(|i| ListItem {
            code: i.code.clone(),
            label: [(lang.to_string(), label(&i.label, lang))].into(),
        })
        .collect();
    out.sort_by(|a, b| a.label.values().next().cmp(&b.label.values().next()));
    out
}

pub fn settings(company: CompanyData, officers: Vec<Officer>) -> CompanySettings {
    let lang = label_lang(current());
    CompanySettings {
        company,
        officers,
        legal_forms: list_in(&LISTS.legal_forms, lang),
        courts: list_in(&LISTS.courts, lang),
        functions: list_in(&LISTS.functions, lang),
    }
}

/// Where a value comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Books,
    Manual,
    Filing,
    LastYear,
}

impl Source {
    fn code(self) -> &'static str {
        match self {
            Source::Books => "books",
            Source::Manual => "manual",
            Source::Filing => "filing",
            Source::LastYear => "last_year",
        }
    }
}

/// Every value of the annual account, and what to check.
#[derive(Clone, Debug, PartialEq)]
pub struct Assembled {
    pub model: Model,
    pub values: BTreeMap<(String, Period), (String, Source)>,
    pub editable: BTreeSet<(String, Period)>,
    pub previous_source: &'static str,
    pub checks: Vec<Check>,
    pub social: BTreeSet<String>,
    /// No social balance: its tables are left out.
    pub no_employees: bool,
    /// Start and end of last year, when there are figures of last year.
    pub previous_period: Option<(NaiveDate, NaiveDate)>,
    /// Last year's amounts are identical to the published ones.
    pub previous_identical: bool,
}

fn money(amount: &BigDecimal) -> String {
    amount.with_scale(2).to_string()
}

/// The tables with the social balance (employees).
pub fn social_tables(model: Model) -> BTreeSet<(String, String)> {
    let pack = model.pack();
    pack.tables
        .iter()
        .filter(|t| {
            pack.cells.iter().any(|c| {
                c.section == t.section
                    && c.table == t.id
                    && ["1001", "1051", "2051", "5801"].contains(&c.code.as_str())
            })
        })
        .map(|t| (t.section.clone(), t.id.clone()))
        .collect()
}

fn is_social(model: Model, cell: &Cell, social: &BTreeSet<(String, String)>) -> bool {
    let _ = model;
    social.contains(&(cell.section.clone(), cell.table.clone()))
}

fn check(code: &str, level: &str, message: String) -> Check {
    Check {
        code: code.into(),
        level: level.into(),
        message,
    }
}

/// The model asked for (`/get?model=`), else the saved one, else m87-f.
pub fn model_or(data: &YearData, asked: Option<&str>) -> Model {
    asked
        .and_then(|m| Model::parse(m.trim()))
        .unwrap_or_else(|| model_of(data))
}

pub fn model_of(data: &YearData) -> Model {
    data.stored
        .as_ref()
        .and_then(|s| Model::parse(&s.model))
        .unwrap_or(Model::M87)
}

/// Puts together the values of both periods with their source.
pub fn assemble(data: &YearData, model: Model) -> Assembled {
    let pack = model.pack();
    let books = book_codes(model);
    let social_t = social_tables(model);
    let no_employees = data.stored.as_ref().map(|s| s.no_employees).unwrap_or(true);
    let empty = BTreeMap::new();
    let manual_current = data
        .stored
        .as_ref()
        .map(|s| &s.manual_current.0)
        .unwrap_or(&empty);
    let manual_previous = data
        .stored
        .as_ref()
        .map(|s| &s.manual_previous.0)
        .unwrap_or(&empty);
    let filing = data
        .stored
        .as_ref()
        .and_then(|s| s.previous_filing.as_ref())
        .map(|f| &f.0);

    let current: Figures = from_books(model, &data.books);
    let last_year: Option<Figures> = data.previous.as_ref().map(|p| from_books(model, &p.books));
    let previous_source = if data.previous.is_some() {
        "books"
    } else if filing.is_some() {
        "filing"
    } else {
        "none"
    };

    let mut values = BTreeMap::new();
    let mut editable = BTreeSet::new();
    let mut social = BTreeSet::new();
    // Values of last year's filing that do not fit their cell.
    let dropped = std::cell::RefCell::new(BTreeSet::new());
    for cell in &pack.cells {
        let key = (cell.code.clone(), cell.period);
        if is_social(model, cell, &social_t) {
            social.insert(cell.code.clone());
            if no_employees {
                continue;
            }
        }
        let book = books.contains(&cell.code);
        let found: Option<(String, Source)> = match cell.period {
            Period::Current => {
                if book {
                    current
                        .get(&cell.code)
                        .filter(|v| !v.is_zero())
                        .map(|v| (money(v), Source::Books))
                } else {
                    editable.insert(key.clone());
                    manual_current
                        .get(&cell.code)
                        .map(|v| (v.clone(), Source::Manual))
                }
            }
            Period::Previous => {
                if book && opening_code(model, &cell.code) {
                    current
                        .get(&cell.code)
                        .filter(|v| !v.is_zero())
                        .map(|v| (money(v), Source::Books))
                } else if let (true, Some(last)) = (book, &last_year) {
                    previous_value(model, &cell.code, last)
                        .filter(|v| !v.is_zero())
                        .map(|v| (money(v), Source::Books))
                } else {
                    editable.insert(key.clone());
                    let from_last = || {
                        data.previous
                            .as_ref()
                            .and_then(|p| previous_value(model, &cell.code, &p.manual))
                            .map(|v| (v.clone(), Source::LastYear))
                    };
                    let from_filing = || {
                        let v =
                            filing.and_then(|f| previous_value(model, &cell.code, &f.values))?;
                        match check_value(&cell.metric, v) {
                            Ok(Some(v)) => Some((v, Source::Filing)),
                            Ok(None) => None,
                            Err(_) => {
                                dropped.borrow_mut().insert(cell.code.clone());
                                None
                            }
                        }
                    };
                    manual_previous
                        .get(&cell.code)
                        .map(|v| (v.clone(), Source::Manual))
                        .or_else(from_last)
                        .or_else(from_filing)
                }
            }
        };
        if let Some(v) = found {
            values.insert(key, v);
        }
    }

    let mut checks = Vec::new();
    if !data.year.closed() {
        checks.push(check("provisional", "warning", tr(PROVISIONAL)));
    }
    let amount = |code: &str| {
        values
            .get(&(code.to_string(), Period::Current))
            .and_then(|(v, _)| BigDecimal::from_str(v).ok())
            .unwrap_or_else(BigDecimal::zero)
    };
    let difference = amount("20/58") - amount("10/49");
    if !difference.is_zero() {
        checks.push(check(
            "balance",
            "error",
            tr_format(BALANCE_DIFFERS, money(&difference)),
        ));
    }
    if pack.cell("8912", Period::Current).is_some() {
        let breakdown = amount("8912") + amount("8913");
        if breakdown != amount("17") {
            checks.push(check(
                "debts_breakdown",
                "error",
                tr_format(DEBTS_BREAKDOWN, money(&amount("17"))),
            ));
        }
    }
    let negative: Vec<String> = pack
        .cells
        .iter()
        .filter(|c| c.metric == "met:am1")
        .filter_map(|c| {
            let (v, _) = values.get(&(c.code.clone(), c.period))?;
            BigDecimal::from_str(v)
                .ok()
                .filter(|v| v.is_negative())
                .map(|_| c.code.clone())
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !negative.is_empty() {
        checks.push(check(
            "negative",
            "error",
            tr_format(NEGATIVE_RUBRICS, negative.join(", ")),
        ));
    }
    let missing_accounts = unmapped(model, &data.books);
    if !missing_accounts.is_empty() {
        let codes: Vec<&str> = missing_accounts.iter().map(|a| a.code.as_str()).collect();
        checks.push(check(
            "unmapped",
            "error",
            tr_format(UNMAPPED_ACCOUNTS, codes.join(", ")),
        ));
    }
    let (company, officers) = company_of(data);
    if company.legal_form.is_empty() {
        checks.push(check("legal_form", "error", tr(LEGAL_FORM_MISSING)));
    }
    if company.enterprise_number.len() != 10 {
        checks.push(check(
            "enterprise_number",
            "error",
            tr(ENTERPRISE_NUMBER_MISSING),
        ));
    }
    if company.street.is_empty() || company.postal_code.is_empty() {
        checks.push(check("address", "error", tr(ADDRESS_MISSING)));
    }
    if company.last_deed_date.is_none() {
        checks.push(check("last_deed_date", "error", tr(LAST_DEED_MISSING)));
    }
    if officers.is_empty() {
        checks.push(check("officers", "error", tr(OFFICERS_MISSING)));
    }
    if data.stored.as_ref().and_then(|s| s.meeting_date).is_none() {
        checks.push(check("meeting_date", "warning", tr(MEETING_MISSING)));
    }
    let existed_before = data.books.accounts.iter().any(|a| !a.before.is_zero());
    if previous_source == "none" && existed_before && manual_previous.is_empty() {
        checks.push(check("previous", "warning", tr(PREVIOUS_MISSING)));
    }
    if let Some(end) = filing.and_then(|f| f.end_date)
        && data.previous.is_none()
        && data.year.start_date.pred_opt() != Some(end)
    {
        checks.push(check(
            "previous_filing_year",
            "warning",
            tr_format(PREVIOUS_FILING_YEAR, end.format("%Y-%m-%d")),
        ));
    }
    let dropped = dropped.into_inner();
    if !dropped.is_empty() {
        checks.push(check(
            "previous_filing_values",
            "warning",
            tr_format(
                FILING_VALUES_DROPPED,
                dropped.into_iter().collect::<Vec<_>>().join(", "),
            ),
        ));
    }
    let stored = data.stored.as_ref();
    let has_previous = values.keys().any(|(_, p)| *p == Period::Previous);
    let previous_period = data
        .previous
        .as_ref()
        .map(|p| (p.year.start_date, p.year.end_date))
        .or_else(|| filing.and_then(|f| Some((f.start_date?, f.end_date?))))
        .or_else(|| stored.and_then(|s| Some((s.previous_start?, s.previous_end?))))
        .filter(|_| has_previous);
    if has_previous && previous_period.is_none() {
        checks.push(check("previous_dates", "error", tr(PREVIOUS_DATES_MISSING)));
    }
    let previous_identical = stored
        .and_then(|s| s.previous_identical)
        .unwrap_or(previous_source == "filing");
    Assembled {
        model,
        values,
        editable,
        previous_source,
        checks,
        social,
        no_employees,
        previous_period,
        previous_identical,
    }
}

/// The company and officers of the annual account: as copied at the last
/// save, else as they are now.
pub fn company_of(data: &YearData) -> (CompanyData, Vec<Officer>) {
    match &data.stored {
        Some(s) if !s.company.0.name.is_empty() => (s.company.0.clone(), s.officers.0.clone()),
        _ => (data.company.clone(), data.officers.clone()),
    }
}

fn kind_of(metric: &str) -> &'static str {
    match metric {
        m if m.starts_with("met:am") => "amount",
        m if m.starts_with("met:dec") => "decimal",
        m if m.starts_with("met:int") => "number",
        _ => "text",
    }
}

fn part_of(table: &Table, social: &BTreeSet<(String, String)>) -> &'static str {
    if social.contains(&(table.section.clone(), table.id.clone())) {
        return "social";
    }
    match &table.section[..4] {
        "s.03" => "balance_sheet",
        "s.04" => "income_statement",
        "s.05" => "allocation",
        _ => "notes",
    }
}

pub fn tables(a: &Assembled, lang: &str) -> Vec<TableView> {
    let pack = a.model.pack();
    let social = social_tables(a.model);
    pack.tables
        .iter()
        .filter(|t| !(a.no_employees && social.contains(&(t.section.clone(), t.id.clone()))))
        .map(|t| {
            let cells: Vec<&Cell> = pack
                .cells
                .iter()
                .filter(|c| c.section == t.section && c.table == t.id)
                .collect();
            let columns = t
                .columns
                .iter()
                .map(|c| {
                    let period = cells
                        .iter()
                        .find(|cell| cell.column == c.id)
                        .map(|cell| cell.period)
                        .unwrap_or(Period::Current);
                    ColumnView {
                        id: c.id.clone(),
                        label: label(&c.label, lang),
                        period: period_code(period).into(),
                    }
                })
                .collect();
            // A first row without code and cells is the title of the table.
            let title = t
                .rows
                .first()
                .filter(|r| r.rub.is_none() && !cells.iter().any(|c| c.row == r.id));
            let rows = t
                .rows
                .iter()
                .skip(usize::from(title.is_some()))
                .map(|r| RowView {
                    id: r.id.clone(),
                    depth: r.depth,
                    code: r.rub.clone(),
                    label: label(&r.label, lang),
                    is_abstract: r.is_abstract,
                    cells: cells
                        .iter()
                        .filter(|c| c.row == r.id)
                        .map(|c| {
                            let key = (c.code.clone(), c.period);
                            let value = a.values.get(&key);
                            CellView {
                                column: c.column.clone(),
                                code: c.code.clone(),
                                period: period_code(c.period).into(),
                                kind: kind_of(&c.metric).into(),
                                value: value.map(|(v, _)| v.clone()),
                                source: value.map(|(_, s)| s.code()).unwrap_or("none").into(),
                                editable: a.editable.contains(&key),
                            }
                        })
                        .collect(),
                })
                .collect();
            TableView {
                section: t.section.clone(),
                id: t.id.clone(),
                title: title.map(|r| label(&r.label, lang)),
                part: part_of(t, &social).into(),
                columns,
                rows,
            }
        })
        .collect()
}

fn period_code(p: Period) -> &'static str {
    match p {
        Period::Current => "current",
        Period::Previous => "previous",
    }
}

pub fn view(data: &YearData) -> AnnualAccountView {
    view_as(data, model_of(data))
}

/// The annual account in `model` (the saved one, or another one to look at
/// before saving).
pub fn view_as(data: &YearData, model: Model) -> AnnualAccountView {
    let a = assemble(data, model);
    let lang = label_lang(current());
    let (company, officers) = company_of(data);
    AnnualAccountView {
        fiscal_year: data.year.clone(),
        saved: data.stored.is_some(),
        provisional: !data.year.closed(),
        model: model.code().into(),
        meeting_date: data.stored.as_ref().and_then(|s| s.meeting_date),
        no_employees: data.stored.as_ref().map(|s| s.no_employees).unwrap_or(true),
        previous_source: a.previous_source.into(),
        previous_year: data.previous.as_ref().map(|p| p.year.clone()),
        previous_start: a.previous_period.map(|p| p.0),
        previous_end: a.previous_period.map(|p| p.1),
        previous_dates_editable: data.previous.is_none()
            && data
                .stored
                .as_ref()
                .and_then(|s| s.previous_filing.as_ref())
                .and_then(|f| f.0.start_date.zip(f.0.end_date))
                .is_none(),
        previous_identical: a.previous_identical,
        previous_identical_chosen: data.stored.as_ref().and_then(|s| s.previous_identical),
        previous_filing_name: data
            .stored
            .as_ref()
            .and_then(|s| s.previous_filing_name.clone()),
        company,
        officers,
        tables: tables(&a, lang),
        checks: a.checks.clone(),
        unmapped: unmapped(model, &data.books),
        taxonomy: taxonomy().into(),
        updated_at: data.stored.as_ref().map(|s| s.updated_at),
    }
}

/// The rubric facts to file: values that are not empty (amounts not zero),
/// the balance sheet totals always.
pub fn facts(a: &Assembled) -> Vec<(&'static Cell, String)> {
    a.model
        .pack()
        .cells
        .iter()
        .filter_map(|c| {
            let (value, _) = a.values.get(&(c.code.clone(), c.period))?;
            Some((c, value.clone()))
        })
        .chain(
            ["20/58", "10/49"]
                .iter()
                .filter(|code| !a.values.contains_key(&(code.to_string(), Period::Current)))
                .filter_map(|code| a.model.pack().cell(code, Period::Current))
                .map(|c| (c, "0.00".to_string())),
        )
        .collect()
}

pub fn xbrl_file(data: &YearData) -> Download {
    let model = model_of(data);
    let a = assemble(data, model);
    let (company, officers) = company_of(data);
    let filing = Filing {
        model,
        company: &company,
        officers: &officers,
        start: data.year.start_date,
        end: data.year.end_date,
        previous: a.previous_period,
        previous_identical: a.previous_identical,
        meeting: data.stored.as_ref().and_then(|s| s.meeting_date),
        facts: facts(&a),
    };
    Download {
        file_name: format!(
            "{}-{}-{}.xbrl",
            company.enterprise_number,
            data.year.end_date.format("%Y-%m-%d"),
            model.code()
        ),
        content_type: "application/xml",
        content: write(&filing).into_bytes(),
    }
}

#[derive(Serialize)]
struct PdfTable {
    title: String,
    columns: Vec<String>,
    rows: Vec<PdfRow>,
}

#[derive(Serialize)]
struct PdfRow {
    label: String,
    code: String,
    depth: u32,
    bold: bool,
    values: Vec<String>,
}

#[derive(Serialize)]
struct PdfOfficer {
    name: String,
    function: String,
    mandate: String,
}

#[derive(Serialize)]
struct PdfPayload {
    title: String,
    company: String,
    enterprise_number: String,
    legal_form: String,
    address: String,
    year: String,
    model: String,
    provisional: bool,
    officers: Vec<PdfOfficer>,
    tables: Vec<PdfTable>,
}

fn format_amount(value: &str, kind: &str) -> String {
    if kind != "amount" {
        return value.to_string();
    }
    let Ok(v) = BigDecimal::from_str(value) else {
        return value.to_string();
    };
    let negative = v.is_negative();
    let text = v.abs().with_scale(2).to_string();
    let (int, dec) = text.split_once('.').unwrap_or((&text, "00"));
    let mut grouped = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    format!("{}{grouped},{dec}", if negative { "-" } else { "" })
}

pub fn pdf_payload(data: &YearData) -> impl Serialize + 'static {
    let model = model_of(data);
    let a = assemble(data, model);
    let lang = label_lang(current());
    let (company, officers) = company_of(data);
    let list_label = |items: &[ListItem], code: &str| {
        items
            .iter()
            .find(|i| i.code == code)
            .map(|i| label(&i.label, lang))
            .unwrap_or_default()
    };
    let tables = tables(&a, lang)
        .into_iter()
        .filter(|t| {
            matches!(
                t.part.as_str(),
                "balance_sheet" | "income_statement" | "allocation"
            ) || t
                .rows
                .iter()
                .any(|r| r.cells.iter().any(|c| c.value.is_some()))
        })
        .map(|t| PdfTable {
            title: t.title.clone().unwrap_or_default(),
            columns: t.columns.iter().map(|c| c.label.clone()).collect(),
            rows: t
                .rows
                .iter()
                .map(|r| PdfRow {
                    label: r.label.clone(),
                    code: r.code.clone().unwrap_or_default(),
                    depth: r.depth,
                    bold: r.is_abstract || r.depth == 0,
                    values: t
                        .columns
                        .iter()
                        .map(|col| {
                            r.cells
                                .iter()
                                .find(|c| c.column == col.id)
                                .and_then(|c| c.value.as_deref().map(|v| format_amount(v, &c.kind)))
                                .unwrap_or_default()
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    PdfPayload {
        title: tr("Éves beszámoló"),
        company: company.name.clone(),
        enterprise_number: company.enterprise_number.clone(),
        legal_form: list_label(&LISTS.legal_forms, &company.legal_form),
        address: [
            [
                company.street.as_str(),
                company.number.as_str(),
                company.r#box.as_str(),
            ]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" "),
            [company.postal_code.as_str(), company.city.as_str()]
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" "),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", "),
        year: format!(
            "{} - {}",
            data.year.start_date.format("%d/%m/%Y"),
            data.year.end_date.format("%d/%m/%Y")
        ),
        model: model.code().into(),
        provisional: !data.year.closed(),
        officers: officers
            .iter()
            .map(|o| PdfOfficer {
                name: if o.is_person() {
                    format!("{} {}", o.first_name, o.name)
                } else {
                    format!("{} ({})", o.name, o.enterprise_number)
                },
                function: list_label(&LISTS.functions, &o.function),
                mandate: [o.mandate_start, o.mandate_end]
                    .iter()
                    .map(|d| {
                        d.map(|d| d.format("%d/%m/%Y").to_string())
                            .unwrap_or_default()
                    })
                    .collect::<Vec<_>>()
                    .join(" - "),
            })
            .collect(),
        tables,
    }
}

impl<'a, T> BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn year_data(&self, fiscal_year_id: uuid::Uuid) -> AccountingServiceResult<YearData> {
        let tenant = self.active_tenant()?;
        self.module()
            .annual_accounts_repo(tenant)?
            .year_data(fiscal_year_id)
            .await?
            .ok_or(AccountingServiceError::Rule(YEAR_NOT_FOUND))
    }
}

impl<'a, T> AnnualAccountsService for BaseService<'a, T>
where
    T: AppStateInterface,
{
    async fn company(&self) -> AccountingServiceResult<CompanySettings> {
        let tenant = self.active_tenant()?;
        let (company, officers) = self
            .module()
            .annual_accounts_repo(tenant)?
            .company()
            .await?;
        Ok(settings(company, officers))
    }

    async fn save_company(&self, input: &CompanyInput) -> AccountingServiceResult<CompanySettings> {
        let tenant = self.active_tenant()?;
        let checked = input.check().map_err(AccountingServiceError::Fields)?;
        let repo = self.module().annual_accounts_repo(tenant)?;
        repo.save_company(checked).await?;
        let (company, officers) = repo.company().await?;
        Ok(settings(company, officers))
    }

    async fn get(&self, query: &YearQuery) -> AccountingServiceResult<AnnualAccountView> {
        let id = parse_year_id(query).map_err(AccountingServiceError::Fields)?;
        let data = self.year_data(id).await?;
        Ok(view_as(&data, model_or(&data, query.model.as_deref())))
    }

    async fn save(&self, input: &SaveInput) -> AccountingServiceResult<AnnualAccountView> {
        let tenant = self.active_tenant()?;
        let user_id = self.claims()?.sub();
        let id = parse_year_id(&YearQuery {
            fiscal_year_id: input.fiscal_year_id.clone(),
            model: None,
        })
        .map_err(AccountingServiceError::Fields)?;
        let data = self.year_data(id).await?;
        let checked = input
            .check(data.previous.is_none(), data.year.start_date)
            .map_err(AccountingServiceError::Fields)?;
        let repo = self.module().annual_accounts_repo(tenant)?;
        if !repo.save(checked, user_id).await? {
            return Err(AccountingServiceError::Rule(YEAR_NOT_FOUND));
        }
        Ok(view(&self.year_data(id).await?))
    }

    async fn previous_filing(
        &self,
        input: &PreviousFilingInput,
    ) -> AccountingServiceResult<AnnualAccountView> {
        let tenant = self.active_tenant()?;
        let user_id = self.claims()?.sub();
        let id = parse_year_id(&YearQuery {
            fiscal_year_id: input.fiscal_year_id.clone(),
            model: None,
        })
        .map_err(AccountingServiceError::Fields)?;
        let data = self.year_data(id).await?;
        // The saved model; the one sent only for a first save (the filing
        // is read for the cells of that model).
        let model = match &data.stored {
            Some(_) => model_of(&data),
            None => Model::parse(input.model.trim()).unwrap_or(Model::M87),
        };
        let filing = read_previous(model, &input.content)
            .map_err(|_| AccountingServiceError::Rule(FILING_INVALID))?;
        if filing.values.is_empty() {
            return Err(AccountingServiceError::Rule(FILING_EMPTY));
        }
        let name: String = input.file_name.trim().chars().take(255).collect();
        self.module()
            .annual_accounts_repo(tenant)?
            .save_previous_filing(id, model.code().into(), Some((name, filing)), user_id)
            .await?;
        Ok(view(&self.year_data(id).await?))
    }

    async fn remove_previous_filing(
        &self,
        query: &YearQuery,
    ) -> AccountingServiceResult<AnnualAccountView> {
        let tenant = self.active_tenant()?;
        let user_id = self.claims()?.sub();
        let id = parse_year_id(query).map_err(AccountingServiceError::Fields)?;
        let data = self.year_data(id).await?;
        self.module()
            .annual_accounts_repo(tenant)?
            .save_previous_filing(id, model_of(&data).code().into(), None, user_id)
            .await?;
        Ok(view(&self.year_data(id).await?))
    }

    async fn xbrl(&self, query: &YearQuery) -> AccountingServiceResult<Download> {
        let id = parse_year_id(query).map_err(AccountingServiceError::Fields)?;
        let data = self.year_data(id).await?;
        if assemble(&data, model_of(&data))
            .checks
            .iter()
            .any(|c| c.level == "error")
        {
            return Err(AccountingServiceError::Rule(XBRL_HAS_ERRORS));
        }
        Ok(xbrl_file(&data))
    }

    async fn pdf(&self, query: &YearQuery) -> AccountingServiceResult<Download> {
        let id = parse_year_id(query).map_err(AccountingServiceError::Fields)?;
        let data = self.year_data(id).await?;
        let content =
            PdfGenerator::gen_pdf_temporary(&PdfTemplates::AnnualAccountView, pdf_payload(&data))
                .map_err(|e| AccountingServiceError::Internal(e.to_string()))?;
        Ok(Download {
            file_name: format!(
                "annual-account-{}.pdf",
                data.year.end_date.format("%Y-%m-%d")
            ),
            content_type: "application/pdf",
            content,
        })
    }
}
