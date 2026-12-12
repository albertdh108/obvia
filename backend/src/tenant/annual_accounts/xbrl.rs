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

//! The XBRL file of an annual account (for upload in the filing application
//! of the National Bank) and the reading of last year's file.
//!
//! The rubric cells come from the pack data. The identification part
//! (sections s.01 and s.02: enterprise number, name, address, directors)
//! has no rubric codes; its concepts and dimensions are written here, taken
//! from the CBSO taxonomy 26.0 (source: National Bank of Belgium).

use crate::tenant::annual_accounts::pack::{Cell, Model, Period};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::sync::LazyLock;

const NBB: &str = "http://www.nbb.be/be/fr/cbso";

/// Enumerations of the taxonomy (legal forms, courts, functions, countries,
/// Belgian postcodes), generated with the pack data.
#[derive(Debug, Deserialize)]
pub struct Lists {
    pub legal_forms: Vec<ListItem>,
    pub courts: Vec<ListItem>,
    pub functions: Vec<ListItem>,
    pub countries: Vec<ListItem>,
    pub postcodes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ListItem {
    pub code: String,
    pub label: BTreeMap<String, String>,
}

pub static LISTS: LazyLock<Lists> = LazyLock::new(|| {
    serde_json::from_str(crate::tenant::annual_accounts::pack::be_file("lists.json"))
        .expect("lists.json is valid")
});

impl Lists {
    pub fn has(items: &[ListItem], code: &str) -> bool {
        items.iter().any(|i| i.code == code)
    }
}

/// The company as it is filed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CompanyData {
    pub name: String,
    /// Ten digits.
    pub enterprise_number: String,
    /// Member of the legal-form list, e.g. `m610` (BV).
    pub legal_form: String,
    /// Member of the court list, e.g. `m09` (Gent, afdeling Gent).
    pub court: String,
    pub street: String,
    pub number: String,
    pub r#box: String,
    pub postal_code: String,
    pub city: String,
    /// ISO 3166 code, e.g. `BE`.
    pub country: String,
    pub email: String,
    pub website: String,
    /// Date of filing of the latest deed that mentions the publication of
    /// the articles of association or of an amendment.
    #[serde(default)]
    pub last_deed_date: Option<NaiveDate>,
}

/// A director or auditor, as copied into the annual account.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Officer {
    /// `person` or `company`.
    pub kind: String,
    /// Last name, or the name of the company.
    pub name: String,
    pub first_name: String,
    /// Companies: ten digits.
    pub enterprise_number: String,
    /// Member of the function list, e.g. `m30` (Zaakvoerder).
    pub function: String,
    pub mandate_start: Option<NaiveDate>,
    pub mandate_end: Option<NaiveDate>,
    pub street: String,
    pub number: String,
    pub r#box: String,
    pub postal_code: String,
    pub city: String,
    pub country: String,
}

impl Officer {
    pub fn is_person(&self) -> bool {
        self.kind == "person"
    }
}

/// Everything that goes into the file.
pub struct Filing<'a> {
    pub model: Model,
    pub company: &'a CompanyData,
    pub officers: &'a [Officer],
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub previous: Option<(NaiveDate, NaiveDate)>,
    /// Last year's amounts are identical to the published ones.
    pub previous_identical: bool,
    pub meeting: Option<NaiveDate>,
    /// Rubric cells with their value (amounts with two decimals).
    pub facts: Vec<(&'a Cell, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Typed {
    /// `open:str`: a name.
    Str(String),
    /// `open:id`: a line number.
    Id(u32),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Scenario {
    explicit: BTreeMap<String, String>,
    typed: Vec<(String, Typed)>,
}

impl Scenario {
    fn new(dims: &[(&str, &str)]) -> Scenario {
        Scenario {
            explicit: dims
                .iter()
                .map(|(d, m)| (format!("dim:{d}"), format!("{d}:{m}")))
                .collect(),
            typed: Vec::new(),
        }
    }

    fn with(mut self, dim: &str, member: &str) -> Scenario {
        self.explicit
            .insert(format!("dim:{dim}"), format!("{dim}:{member}"));
        self
    }

    fn typed(mut self, dim: &str, value: Typed) -> Scenario {
        self.typed.push((format!("dim:{dim}"), value));
        self
    }
}

struct Fact {
    concept: String,
    scenario: Scenario,
    value: String,
}

#[derive(Default)]
struct Writer {
    facts: Vec<Fact>,
}

impl Writer {
    fn add(&mut self, concept: &str, scenario: Scenario, value: impl Into<String>) {
        let value = value.into();
        if value.trim().is_empty()
            || self
                .facts
                .iter()
                .any(|f| f.concept == concept && f.scenario == scenario)
        {
            return;
        }
        self.facts.push(Fact {
            concept: concept.to_string(),
            scenario,
            value,
        });
    }

    fn str(&mut self, scenario: Scenario, value: &str) {
        self.add("met:str2", scenario, value.trim());
    }

    fn date(&mut self, scenario: Scenario, value: Option<NaiveDate>) {
        if let Some(d) = value {
            self.add("met:dte1", scenario, d.format("%Y-%m-%d").to_string());
        }
    }

    /// An address: street, number, box, postcode (from the list in
    /// Belgium), city when the postcode is not in the list, country.
    #[allow(clippy::too_many_arguments)]
    fn address(
        &mut self,
        base: &Scenario,
        street: &str,
        number: &str,
        r#box: &str,
        postal_code: &str,
        city: &str,
        country: &str,
    ) {
        let at = |ctc: &str| base.clone().with("bas", "m31").with("ctc", ctc);
        self.str(at("m1"), street);
        self.str(at("m2"), number);
        self.str(at("m3"), r#box);
        let country = country.trim().to_uppercase();
        let postal_code = postal_code.trim();
        if country == "BE" && LISTS.postcodes.iter().any(|p| p == postal_code) {
            self.add("pcd-enum:list1", at("m4"), format!("pcd:m{postal_code}"));
        } else {
            self.str(at("m4"), postal_code);
            self.str(at("m5"), city);
        }
        let member = format!("m{country}");
        if Lists::has(&LISTS.countries, &member) {
            self.add("cty-enum:list1", at("m6"), format!("cty:{member}"));
        } else {
            self.str(at("m6"), &country);
        }
    }
}

/// A Belgian enterprise number: ten digits starting with 0 or 1, the last
/// two 97 minus the first eight modulo 97.
pub fn enterprise_number_valid(number: &str) -> bool {
    if number.len() != 10 || !number.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let (Ok(base), Ok(check)) = (number[..8].parse::<u64>(), number[8..].parse::<u64>()) else {
        return false;
    };
    (number.starts_with('0') || number.starts_with('1')) && 97 - base % 97 == check
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn namespace(prefix: &str) -> String {
    match prefix {
        "met" => format!("{NBB}/dict/met"),
        "dim" => format!("{NBB}/dict/dim"),
        p if p.ends_with("-enum") => format!("{NBB}/26.0/enum/{p}"),
        p => format!("{NBB}/dict/dom/{p}"),
    }
}

fn prefix_of(qname: &str) -> Option<&str> {
    qname.split_once(':').map(|(p, _)| p)
}

/// The identification part: company, year, general meeting, directors.
fn identification(w: &mut Writer, f: &Filing) {
    let c = f.company;
    let m2 = || Scenario::new(&[("part", "m2")]);
    w.str(
        m2().with("bas", "m26").with("psn", "m1").with("qlt", "m1"),
        &digits(&c.enterprise_number),
    );
    w.date(m2().with("evt", "m1").with("bas", "m27"), f.meeting);
    let year = |prd: &str, mmt: &str| m2().with("prd", prd).with("mmt", mmt).with("bas", "m27");
    w.date(year("m1", "m1"), Some(f.start));
    w.date(year("m1", "m2"), Some(f.end));
    if let Some((start, end)) = f.previous {
        w.date(year("m2", "m1"), Some(start));
        w.date(year("m2", "m2"), Some(end));
    }
    // Previous-year amounts as published (or not); not in liquidation; not
    // a corrected filing.
    let question = |dcl: &str| m2().with("bas", "m28").with("dcl", dcl);
    w.add(
        "met:bln1",
        question("m1"),
        if f.previous_identical {
            "true"
        } else {
            "false"
        },
    );
    w.add("met:bln1", question("m39"), "false");
    w.add("met:bln1", question("m2"), "false");

    let company = || m2().with("psn", "m1");
    w.str(company().with("bas", "m29"), &c.name);
    w.add(
        "lgf-enum:list2",
        company().with("bas", "m30"),
        format!("lgf:{}", c.legal_form),
    );
    w.address(
        &company(),
        &c.street,
        &c.number,
        &c.r#box,
        &c.postal_code,
        &c.city,
        &c.country,
    );
    w.date(m2().with("bas", "m27").with("evt", "m2"), c.last_deed_date);
    if !c.court.is_empty() {
        w.add(
            "cct-enum:list1",
            m2().with("bas", "m32"),
            format!("cct:{}", c.court),
        );
    }
    w.str(company().with("bas", "m31").with("ctc", "m7"), &c.email);
    w.str(
        m2().with("psn", "m21").with("bas", "m31").with("ctc", "m8"),
        &c.website,
    );
    // No verification or correction by an external accountant.
    w.add(
        "met:bln1",
        m2().with("bas", "m28")
            .with("psn", "m16")
            .with("dcl", "m28"),
        "false",
    );

    for o in f.officers {
        let (psn, names) = if o.is_person() {
            (
                "m12",
                vec![
                    ("annp", Typed::Str(o.name.trim().to_string())),
                    ("afnp", Typed::Str(o.first_name.trim().to_string())),
                ],
            )
        } else {
            ("m10", vec![("anlp", Typed::Str(o.name.trim().to_string()))])
        };
        let named = |s: Scenario| names.iter().fold(s, |s, (d, v)| s.typed(d, v.clone()));
        let base = named(m2().with("psn", psn));
        if !o.is_person() {
            w.str(
                base.clone().with("bas", "m26").with("qlt", "m1"),
                &digits(&o.enterprise_number),
            );
            w.add(
                "nmt-enum:list1",
                base.clone().with("bas", "m26").with("dcl", "m7"),
                "nmt:m1",
            );
        }
        // Address type atc:m001, "Adres maatschappelijke zetel of
        // domicilie": the registered office of a company, the domicile of a
        // person (the only address Obvia keeps of an officer).
        w.add(
            "atc-enum:list1",
            base.clone().with("bas", "m31").with("dcl", "m7"),
            "atc:m001",
        );
        w.address(
            &base,
            &o.street,
            &o.number,
            &o.r#box,
            &o.postal_code,
            &o.city,
            &o.country,
        );
        let mandate = || {
            named(
                m2().with("psn", psn)
                    .with("bas", "m115")
                    .typed("open", Typed::Id(1)),
            )
        };
        w.add(
            "fct-enum:list1",
            mandate().with("dcl", "m6"),
            format!("fct:{}", o.function),
        );
        w.date(mandate().with("mmt", "m1"), o.mandate_start);
        w.date(mandate().with("mmt", "m2"), o.mandate_end);
    }
}

fn unit_of(concept: &str) -> Option<&'static str> {
    match concept {
        c if c.starts_with("met:am") => Some("EUR"),
        "met:int1" | "met:int2" => Some("shares"),
        c if c.starts_with("met:int") || c.starts_with("met:dec") || c.starts_with("met:pct") => {
            Some("pure")
        }
        _ => None,
    }
}

/// The XBRL instance.
pub fn write(f: &Filing) -> String {
    let mut w = Writer::default();
    identification(&mut w, f);
    for (cell, value) in &f.facts {
        let scenario = Scenario {
            explicit: cell.dims.clone(),
            typed: Vec::new(),
        };
        w.add(&cell.metric, scenario, value.clone());
    }

    // Contexts, one per scenario.
    let mut contexts: BTreeMap<Scenario, String> = BTreeMap::new();
    for fact in &w.facts {
        let n = contexts.len() + 1;
        contexts
            .entry(fact.scenario.clone())
            .or_insert_with(|| format!("c{n}"));
    }
    let mut prefixes: BTreeSet<String> = ["met", "dim"].map(String::from).into();
    let mut units: BTreeSet<&str> = BTreeSet::new();
    for fact in &w.facts {
        prefixes.extend(prefix_of(&fact.concept).map(String::from));
        if fact.concept.contains("-enum:") {
            prefixes.extend(prefix_of(&fact.value).map(String::from));
        }
        for member in fact.scenario.explicit.values() {
            prefixes.extend(prefix_of(member).map(String::from));
        }
        if !fact.scenario.typed.is_empty() {
            prefixes.insert("open".into());
        }
        units.extend(unit_of(&fact.concept));
    }

    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(
        "<xbrli:xbrl xmlns:xbrli=\"http://www.xbrl.org/2003/instance\" \
         xmlns:link=\"http://www.xbrl.org/2003/linkbase\" \
         xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         xmlns:xbrldi=\"http://xbrl.org/2006/xbrldi\" \
         xmlns:iso4217=\"http://www.xbrl.org/2003/iso4217\"",
    );
    for p in &prefixes {
        let _ = write!(out, " xmlns:{p}=\"{}\"", namespace(p));
    }
    out.push_str(">\n");
    let _ = writeln!(
        out,
        "  <link:schemaRef xlink:type=\"simple\" xlink:href=\"{}\"/>",
        f.model.pack().schema_ref
    );
    let entity = digits(&f.company.enterprise_number);
    let instant = f.end.format("%Y-%m-%d");
    let mut ordered: Vec<(&Scenario, &String)> = contexts.iter().collect();
    ordered.sort_by_key(|(_, id)| id[1..].parse::<usize>().unwrap_or(0));
    for (scenario, id) in &ordered {
        let _ = write!(
            out,
            "  <xbrli:context id=\"{id}\"><xbrli:entity><xbrli:identifier \
             scheme=\"https://economie.fgov.be\">{entity}</xbrli:identifier></xbrli:entity>\
             <xbrli:period><xbrli:instant>{instant}</xbrli:instant></xbrli:period><xbrli:scenario>"
        );
        for (dim, member) in &scenario.explicit {
            let _ = write!(
                out,
                "<xbrldi:explicitMember dimension=\"{dim}\">{member}</xbrldi:explicitMember>"
            );
        }
        for (dim, value) in &scenario.typed {
            let inner = match value {
                Typed::Str(s) => format!("<open:str>{}</open:str>", escape(s)),
                Typed::Id(n) => format!("<open:id>{n}</open:id>"),
            };
            let _ = write!(
                out,
                "<xbrldi:typedMember dimension=\"{dim}\">{inner}</xbrldi:typedMember>"
            );
        }
        out.push_str("</xbrli:scenario></xbrli:context>\n");
    }
    for unit in &units {
        let measure = match *unit {
            "EUR" => "iso4217:EUR",
            "shares" => "xbrli:shares",
            _ => "xbrli:pure",
        };
        let _ = writeln!(
            out,
            "  <xbrli:unit id=\"{unit}\"><xbrli:measure>{measure}</xbrli:measure></xbrli:unit>"
        );
    }
    for fact in &w.facts {
        let id = &contexts[&fact.scenario];
        let unit = unit_of(&fact.concept)
            .map(|u| format!(" unitRef=\"{u}\" decimals=\"INF\""))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "  <{c} contextRef=\"{id}\"{unit}>{v}</{c}>",
            c = fact.concept,
            v = escape(&fact.value)
        );
    }
    out.push_str("</xbrli:xbrl>\n");
    out
}

/// What was read from last year's file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PreviousFiling {
    /// The start of the year the file is about.
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    /// The end of the year the file is about.
    pub end_date: Option<NaiveDate>,
    /// Rubric code to value, for the cells of this year's model.
    pub values: BTreeMap<String, String>,
}

/// The prefix Obvia uses for a namespace of the taxonomy.
fn our_prefix(ns: &str) -> Option<String> {
    let rest = ns.strip_prefix(NBB)?;
    if rest == "/dict/met" {
        return Some("met".into());
    }
    if rest == "/dict/dim" {
        return Some("dim".into());
    }
    if let Some(dom) = rest.strip_prefix("/dict/dom/") {
        return Some(dom.to_string());
    }
    rest.rsplit('/')
        .next()
        .filter(|p| p.ends_with("-enum"))
        .map(String::from)
}

/// A QName of the file (`d:bas`) in Obvia's prefixes (`dim:bas`).
fn normalize(node: roxmltree::Node, qname: &str) -> Option<String> {
    let (prefix, local) = qname.trim().split_once(':')?;
    let ns = node.lookup_namespace_uri(Some(prefix))?;
    Some(format!("{}:{local}", our_prefix(ns)?))
}

/// Reads last year's XBRL file: the facts of the year it is about
/// (`prd:m1`), matched by concept and dimensions to this year's cells.
pub fn read_previous(model: Model, xml: &str) -> Result<PreviousFiling, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() != "xbrl" {
        return Err("not an XBRL instance".into());
    }
    let mut contexts: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut end_date = None;
    for ctx in root.children().filter(|n| n.tag_name().name() == "context") {
        let Some(id) = ctx.attribute("id") else {
            continue;
        };
        if ctx
            .descendants()
            .any(|n| n.tag_name().name() == "typedMember")
        {
            continue;
        }
        let mut dims = BTreeMap::new();
        let mut ok = true;
        for m in ctx
            .descendants()
            .filter(|n| n.tag_name().name() == "explicitMember")
        {
            let dim = m.attribute("dimension").and_then(|d| normalize(m, d));
            let member = m.text().and_then(|t| normalize(m, t));
            match (dim, member) {
                (Some(d), Some(v)) => {
                    dims.insert(d, v);
                }
                _ => ok = false,
            }
        }
        if let Some(instant) = ctx
            .descendants()
            .find(|n| n.tag_name().name() == "instant")
            .and_then(|n| n.text())
        {
            end_date =
                end_date.or_else(|| NaiveDate::parse_from_str(instant.trim(), "%Y-%m-%d").ok());
        }
        if ok {
            contexts.insert(id.to_string(), dims);
        }
    }
    let pack = model.pack();
    let mut values = BTreeMap::new();
    // The dates of the year the file is about: met:dte1 with part:m2,
    // bas:m27, prd:m1 and mmt:m1 (start) or mmt:m2 (end).
    let year_date = |dims: &BTreeMap<String, String>, mmt: &str| {
        dims.len() == 4
            && dims.get("dim:part").map(String::as_str) == Some("part:m2")
            && dims.get("dim:bas").map(String::as_str) == Some("bas:m27")
            && dims.get("dim:prd").map(String::as_str) == Some("prd:m1")
            && dims.get("dim:mmt").map(String::as_str) == Some(mmt)
    };
    let mut start_date = None;
    let mut declared_end = None;
    for fact in root.children().filter(|n| n.is_element()) {
        let Some(ctx) = fact.attribute("contextRef") else {
            continue;
        };
        let Some(dims) = contexts.get(ctx) else {
            continue;
        };
        let Some(prefix) = fact.tag_name().namespace().and_then(our_prefix) else {
            continue;
        };
        let concept = format!("{prefix}:{}", fact.tag_name().name());
        if concept == "met:dte1" {
            let value = fact
                .text()
                .and_then(|t| NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok());
            if year_date(dims, "mmt:m1") {
                start_date = start_date.or(value);
            } else if year_date(dims, "mmt:m2") {
                declared_end = declared_end.or(value);
            }
        }
        // Some codes are the same fact shown twice ((21) in the note and 21).
        for cell in pack
            .cells_in(Period::Current)
            .filter(|c| c.metric == concept && &c.dims == dims)
        {
            values.insert(
                cell.code.clone(),
                fact.text().unwrap_or("").trim().to_string(),
            );
        }
    }
    Ok(PreviousFiling {
        start_date,
        end_date: declared_end.or(end_date),
        values,
    })
}
