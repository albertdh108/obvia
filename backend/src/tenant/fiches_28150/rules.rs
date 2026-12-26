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

//! The rules of fiche 281.50, without a database: who gets a fiche, the
//! amounts per box, the checks of the Belcotax-on-web brochure (income year
//! 2026, pre-production October 2026) and the JSON Lines file.

use crate::common::i18n::tr;
use crate::countries::eu;
use crate::tenant::address::model::Address;
use bigdecimal::{BigDecimal, RoundingMode, Zero};
use chrono::NaiveDate;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use std::sync::LazyLock;
use uuid::Uuid;

// The boxes (2060-2063) and the threshold (a fiche only above it per
// beneficiary and year, then for the whole amount) are data:
// countries/be/fiche_28150.json.
/// The first income year Belcotax-on-web accepts as JSON Lines.
pub const FIRST_JSONL_YEAR: i32 = 2026;
/// Version of the fiche schema in the pre-production schemas.
pub const FICHE_SCHEMA_VERSION: &str = "2";

pub const NO_RULES_FOR_YEAR: &str = "Erre az évre az Obviában nincsenek 281.50-es szabályok";
pub const DEBTOR_ENTERPRISE_NUMBER: &str =
    "A cég belga vállalkozásszáma (adószáma) hiányzik a cégadatokból";
pub const DEBTOR_ADDRESS: &str = "A cég címe hiányos (utca, irányítószám, település)";
pub const CONTACT_EMAIL: &str = "A kapcsolattartó e-mail-címe hiányzik vagy érvénytelen";
pub const PERSON_IDENTITY: &str = "Személyi azonosító szám nélkül a teljes név (kereszt- és vezetéknév) és a teljes cím (utca, házszám, irányítószám, település) szükséges";
pub const PERSON_NO_NATIONAL_NUMBER: &str = "Nincs személyi azonosító szám: 2028-tól kötelező";
pub const PERSON_FIRST_NAME: &str = "A keresztnév hiányzik";
pub const COMPANY_ENTERPRISE_NUMBER: &str = "A belga vállalkozás vállalkozásszáma hiányzik";
pub const FOREIGN_ADDRESS: &str =
    "Külföldi kedvezményezett: a teljes cím (utca, irányítószám, település) szükséges";
pub const COUNTRY_UNKNOWN: &str = "Az ország NIS-kódja ismeretlen";
pub const UNALLOCATED: &str =
    "Kifizetés vagy visszatérítés teljesen jóváírt számlán: kézzel ellenőrizze";
pub const NEGATIVE_YEAR: &str =
    "Az évben visszatérítés több volt, mint a kifizetés: a dobozok 0-ra állnak";

/// ISO country code to the NIS code of the FPS (address field `l`).
static NIS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let data: Value =
        serde_json::from_str(crate::countries::be::nis_countries()).unwrap_or_default();
    data.get("countries")
        .and_then(Value::as_object)
        .map(|countries| {
            countries
                .iter()
                .filter_map(|(iso, nis)| Some((iso.clone(), nis.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
});

/// The NIS code of a country (ISO 3166 alpha-2; Greece also as "EL").
pub fn nis_code(iso: &str) -> Option<&'static str> {
    let iso = iso.trim().to_uppercase();
    let iso = if iso == "EL" { "GR".to_string() } else { iso };
    NIS.get(&iso).map(String::as_str)
}

/// The digits of a text.
fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

// The national register number and the enterprise number are Belgian
// rules of the pack.
pub use crate::countries::be::nrn::{
    NATIONAL_NUMBER_INVALID, mask as mask_national_number, parse as parse_national_number,
    valid as national_number_valid,
};

/// The Belgian enterprise number (ten digits, starting with 0 or 1) of a
/// Belgian VAT number.
pub fn enterprise_number(vat_number: Option<&str>) -> Option<String> {
    crate::countries::be::kbo::from_vat_number(vat_number)
}

/// The date the rules of an income year are looked up on: its last day.
pub fn income_year_end(year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, 12, 31).unwrap_or_default()
}

/// Whether a VAT number belongs to an EU member state on `on`.
pub fn eu_vat_number(vat_number: Option<&str>, on: NaiveDate) -> bool {
    let vat: String = vat_number
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    vat.len() > 4
        && vat
            .get(..2)
            .is_some_and(|p| eu::is_member_prefix_or_code(p, on))
}

/// An address as the fiche wants it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FicheAddress {
    pub street: String,
    pub number: String,
    pub box_number: String,
    pub postal_code: String,
    pub city: String,
    pub country_code: String,
}

impl FicheAddress {
    pub fn from_address(address: &Address) -> Self {
        let text = |value: &Option<String>| value.as_deref().unwrap_or_default().trim().to_string();
        let street = [
            text(&address.name_of_public_space),
            text(&address.type_of_public_space),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
        let door = text(&address.door);
        Self {
            street,
            number: text(&address.house_number),
            box_number: if door.is_empty() {
                text(&address.mailbox)
            } else {
                door
            },
            postal_code: address.postal_code.trim().to_string(),
            city: address.settlement.trim().to_string(),
            country_code: address.country_code.trim().to_uppercase(),
        }
    }

    /// Street, postal code and city are there.
    pub fn complete(&self) -> bool {
        !self.street.is_empty() && !self.postal_code.is_empty() && !self.city.is_empty()
    }

    /// The address object `a` of a resource (empty parts left out).
    pub fn to_json(&self) -> Value {
        let mut a = Map::new();
        let mut put = |key: &str, value: &str, max: usize| {
            let value: String = value.trim().chars().take(max).collect();
            if !value.is_empty() {
                a.insert(key.into(), Value::String(value));
            }
        };
        put("s", &self.street, 100);
        put("n", &self.number, 20);
        put("b", &self.box_number, 100);
        put("p", &self.postal_code, 50);
        put("c", &self.city, 100);
        a.insert(
            "l".into(),
            Value::String(nis_code(&self.country_code).unwrap_or_default().to_string()),
        );
        Value::Object(a)
    }

    pub fn text(&self) -> String {
        let street = [self.street.as_str(), self.number.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let place = [self.postal_code.as_str(), self.city.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        [street, place, self.country_code.clone()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// A supplier with the 281.50 flag, as the report needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BeneficiaryFacts {
    pub customer_id: Uuid,
    pub name: String,
    /// natural | legal
    pub customer_type: String,
    pub vat_number: Option<String>,
    pub address: Option<FicheAddress>,
    pub first_name: String,
    pub last_name: String,
    pub national_number: Option<String>,
    pub birth_date: Option<NaiveDate>,
    pub birth_place: String,
    pub profession: String,
}

impl BeneficiaryFacts {
    pub fn is_person(&self) -> bool {
        self.customer_type == "natural"
    }

    fn country(&self) -> String {
        self.address
            .as_ref()
            .map(|a| a.country_code.clone())
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| "BE".to_string())
    }

    /// What blocks the fiche (first) and what only warns, as messages.
    pub fn problems(&self) -> (Vec<String>, Vec<String>) {
        let mut blocking = Vec::new();
        let mut warnings = Vec::new();
        let address_complete = self.address.as_ref().is_some_and(FicheAddress::complete);
        if self.address.is_some() && nis_code(&self.country()).is_none() {
            blocking.push(tr(COUNTRY_UNKNOWN));
        }
        if self.is_person() {
            if self.national_number.is_none() {
                // Brochure 3.5: without the number, first and last name and
                // the full address including the house number.
                let has_number = self
                    .address
                    .as_ref()
                    .is_some_and(|a| !a.number.trim().is_empty());
                if self.first_name.trim().is_empty()
                    || self.last_name.trim().is_empty()
                    || !address_complete
                    || !has_number
                {
                    blocking.push(tr(PERSON_IDENTITY));
                }
                warnings.push(tr(PERSON_NO_NATIONAL_NUMBER));
            } else if self.first_name.trim().is_empty() {
                warnings.push(tr(PERSON_FIRST_NAME));
            }
        } else if self.country() == "BE" {
            if enterprise_number(self.vat_number.as_deref()).is_none() {
                blocking.push(tr(COMPANY_ENTERPRISE_NUMBER));
            }
        } else if !address_complete {
            blocking.push(tr(FOREIGN_ADDRESS));
        }
        (blocking, warnings)
    }

    /// The beneficiary as a resource of the file.
    pub fn resource(&self, key: &str, language: &str, on: NaiveDate) -> Value {
        let mut r = Map::new();
        let names = |text: &str| -> Value {
            let text: String = text.trim().chars().take(50).collect();
            json!([text])
        };
        if self.is_person() {
            r.insert("$s".into(), json!("urn:r:d:p:1"));
            r.insert("k".into(), json!(key));
            if let Some(number) = &self.national_number {
                r.insert("i".into(), json!({ "ssin": number }));
            } else if let Some(number) = enterprise_number(self.vat_number.as_deref()) {
                r.insert("i".into(), json!({ "cbein": number }));
            }
            if !self.first_name.trim().is_empty() {
                r.insert("fn".into(), names(&self.first_name));
            }
            let last = if self.last_name.trim().is_empty() {
                &self.name
            } else {
                &self.last_name
            };
            if !last.trim().is_empty() {
                r.insert("ln".into(), names(last));
            }
            if let Some(date) = self.birth_date {
                r.insert("bd".into(), json!(date.format("%Y-%m-%d").to_string()));
            }
            let place: String = self.birth_place.trim().chars().take(255).collect();
            if !place.is_empty() {
                r.insert("bp".into(), json!(place));
            }
        } else {
            r.insert("$s".into(), json!("urn:r:d:o:1"));
            r.insert("k".into(), json!(key));
            if let Some(number) = enterprise_number(self.vat_number.as_deref()) {
                r.insert("i".into(), json!({ "cbein": number }));
            } else if eu_vat_number(self.vat_number.as_deref(), on) {
                let vat: String = self
                    .vat_number
                    .as_deref()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .collect::<String>()
                    .to_uppercase();
                r.insert("i".into(), json!({ "vat": vat }));
            }
            let name: String = self.name.trim().chars().take(255).collect();
            r.insert("n".into(), json!({ language: name }));
        }
        if let Some(address) = &self.address {
            r.insert("a".into(), address.to_json());
        }
        Value::Object(r)
    }
}

/// A final purchase document of a beneficiary.
#[derive(Clone, Debug, PartialEq)]
pub struct PurchaseDoc {
    pub id: Uuid,
    /// The invoice, also for its credit notes.
    pub group_id: Uuid,
    pub supplier_id: Uuid,
    pub is_credit_note: bool,
    /// What is paid for it: the total, or the net with reverse charge.
    pub amount: BigDecimal,
    /// The VAT number on the document (frozen supplier copy).
    pub vat_number: Option<String>,
    /// VAT on a line, or reverse charge: an invoice under the VAT rules.
    pub under_vat_rules: bool,
}

/// What a beneficiary got in the year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Amounts {
    pub boxes: BTreeMap<&'static str, BigDecimal>,
    /// Paid in the year on invoices of an EU VAT number under the VAT
    /// rules: no fiche for those.
    pub excluded: BigDecimal,
    /// Refunds in the year were larger than payments for a box.
    pub negative: bool,
    /// A payment or refund in the year on an invoice credited in full: it
    /// cannot be spread over the boxes.
    pub unallocated: bool,
}

impl Amounts {
    pub fn total(&self) -> BigDecimal {
        self.boxes
            .values()
            .fold(BigDecimal::zero(), |sum, v| sum + v)
    }
}

pub fn round2(value: &BigDecimal) -> BigDecimal {
    value.with_scale_round(2, RoundingMode::HalfUp)
}

/// The amounts per beneficiary: per invoice with its credit notes, the part
/// paid in the year (payments minus refunds, against what was to pay) of
/// the net amounts on accounts with a 281.50 box.
///
/// `box_nets`: per document, the net per box. `paid`: per document, the
/// bank allocations dated in the year (payments out negative).
pub fn amounts(
    year: i32,
    docs: &[PurchaseDoc],
    box_nets: &HashMap<Uuid, Vec<(String, BigDecimal)>>,
    paid: &HashMap<Uuid, BigDecimal>,
) -> HashMap<Uuid, Amounts> {
    struct Group {
        supplier_id: Uuid,
        to_pay: BigDecimal,
        paid: BigDecimal,
        nets: BTreeMap<&'static str, BigDecimal>,
        excluded: bool,
        net_total: BigDecimal,
    }
    let on = income_year_end(year);
    let boxes = crate::countries::be::fiche_28150_boxes(on);
    let mut groups: BTreeMap<Uuid, Group> = BTreeMap::new();
    for doc in docs {
        let group = groups.entry(doc.group_id).or_insert_with(|| Group {
            supplier_id: doc.supplier_id,
            to_pay: BigDecimal::zero(),
            paid: BigDecimal::zero(),
            nets: BTreeMap::new(),
            excluded: false,
            net_total: BigDecimal::zero(),
        });
        let sign = if doc.is_credit_note {
            BigDecimal::from(-1)
        } else {
            BigDecimal::from(1)
        };
        group.to_pay += &doc.amount * &sign;
        // Payments out are negative allocations; refunds positive.
        if let Some(allocated) = paid.get(&doc.id) {
            group.paid -= allocated;
        }
        if !doc.is_credit_note
            && eu_vat_number(doc.vat_number.as_deref(), on)
            && doc.under_vat_rules
        {
            group.excluded = true;
        }
        for (code, net) in box_nets.get(&doc.id).into_iter().flatten() {
            if let Some(code) = boxes.iter().copied().find(|b| *b == code.as_str()) {
                *group.nets.entry(code).or_insert_with(BigDecimal::zero) += net * &sign;
                group.net_total += net * &sign;
            }
        }
    }
    let mut sums: HashMap<Uuid, (BTreeMap<&'static str, BigDecimal>, BigDecimal, bool)> =
        HashMap::new();
    for group in groups.values() {
        if group.paid.is_zero() || group.nets.is_empty() {
            continue;
        }
        if group.to_pay <= BigDecimal::zero() {
            // Credited in full (or more): no share to apply; say so.
            sums.entry(group.supplier_id)
                .or_insert_with(|| (BTreeMap::new(), BigDecimal::zero(), false))
                .2 = true;
            continue;
        }
        // Never more than the whole document.
        let one = BigDecimal::from(1);
        let share = (&group.paid / &group.to_pay).min(one);
        let entry = sums
            .entry(group.supplier_id)
            .or_insert_with(|| (BTreeMap::new(), BigDecimal::zero(), false));
        if group.excluded {
            entry.1 += &group.net_total * &share;
        } else {
            for (code, net) in &group.nets {
                *entry.0.entry(code).or_insert_with(BigDecimal::zero) += net * &share;
            }
        }
    }
    sums.into_iter()
        .map(|(supplier, (boxes, excluded, unallocated))| {
            let mut negative = false;
            let boxes = boxes
                .into_iter()
                .map(|(code, value)| {
                    let value = round2(&value);
                    if value < BigDecimal::zero() {
                        negative = true;
                        (code, BigDecimal::zero().with_scale(2))
                    } else {
                        (code, value)
                    }
                })
                .filter(|(_, value)| !value.is_zero())
                .collect();
            (
                supplier,
                Amounts {
                    boxes,
                    excluded: round2(&excluded),
                    negative,
                    unallocated,
                },
            )
        })
        .collect()
}

/// The threshold of income year `year` (250 euro); `None` for a year
/// before the rules Obvia has.
pub fn threshold(year: i32) -> Option<BigDecimal> {
    crate::countries::be::fiche_28150_threshold(income_year_end(year))
        .and_then(|amount| BigDecimal::from_str(amount).ok())
}

/// Whether the amounts of income year `year` make a fiche: more than the
/// threshold of that year. Never for a year without rules.
pub fn above_threshold(total: &BigDecimal, year: i32) -> bool {
    threshold(year).is_some_and(|threshold| total > &threshold)
}

/// The file was not written: an amount is not a number JSON can carry
/// exactly (backlog 8). Never 0 in its place.
pub const AMOUNT_NOT_WRITTEN: &str = "Egy összeg nem írható a fájlba";

/// A JSON number with two decimals, exactly as the amount (serde_json's
/// `arbitrary_precision`, an explicit feature of the workspace, keeps the
/// digits). An amount that does not read back as the same number refuses
/// the file instead of writing 0 (backlog 8).
fn number(value: &BigDecimal) -> Result<Value, &'static str> {
    let text = format!("{:.2}", round2(value));
    let parsed = serde_json::from_str::<Value>(&text).map_err(|_| AMOUNT_NOT_WRITTEN)?;
    match &parsed {
        Value::Number(n) if n.to_string() == text => Ok(parsed),
        _ => Err(AMOUNT_NOT_WRITTEN),
    }
}

/// A phone number in the international form the file wants (+32...), and
/// whether it is a mobile number (Belgian 04..).
pub fn international_phone(text: &str) -> Option<(String, bool)> {
    // "+32 (0)470 ..." : the 0 in brackets is not dialled from abroad.
    let trimmed = text.trim().replace("(0)", "");
    let trimmed = trimmed.trim();
    let digits = digits(trimmed);
    let international = if trimmed.starts_with('+') {
        digits
    } else if let Some(rest) = digits.strip_prefix("00") {
        rest.to_string()
    } else {
        format!("32{}", digits.strip_prefix('0')?)
    };
    if !(9..=15).contains(&international.len()) {
        return None;
    }
    let mobile = international.starts_with("324");
    Some((format!("+{international}"), mobile))
}

pub fn email_valid(email: &str) -> bool {
    static FORM: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$")
            .expect("valid pattern")
    });
    FORM.is_match(email.trim())
}

/// The person who answers questions about the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contact {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    /// nl | fr | de
    pub language: String,
}

/// The company that paid (the debtor).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Debtor {
    pub name: String,
    pub vat_number: Option<String>,
    pub address: Option<FicheAddress>,
}

impl Debtor {
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if enterprise_number(self.vat_number.as_deref()).is_none() {
            problems.push(tr(DEBTOR_ENTERPRISE_NUMBER));
        }
        match &self.address {
            Some(address) if address.complete() => {
                if nis_code(&address.country_code).is_none() {
                    problems.push(tr(COUNTRY_UNKNOWN));
                }
            }
            _ => problems.push(tr(DEBTOR_ADDRESS)),
        }
        problems
    }
}

/// One fiche of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Fiche {
    pub beneficiary: BeneficiaryFacts,
    pub amounts: Amounts,
    pub sequence: usize,
}

/// Keys are unique per sender: the contact and the debtor carry the
/// enterprise number of the company.
pub fn contact_key(debtor: &Debtor) -> String {
    format!(
        "contact-{}",
        enterprise_number(debtor.vat_number.as_deref()).unwrap_or_default()
    )
}

pub fn debtor_key(debtor: &Debtor) -> String {
    format!(
        "debtor-{}",
        enterprise_number(debtor.vat_number.as_deref()).unwrap_or_default()
    )
}

pub fn beneficiary_key(customer_id: Uuid) -> String {
    format!("beneficiary-{customer_id}")
}

pub fn fiche_key(year: i32, customer_id: Uuid) -> String {
    format!("28150-{year}-{customer_id}")
}

/// The JSON Lines file: the contact, the debtor, the beneficiaries and the
/// fiches, one object per line. Keys stay the same from one sending to the
/// next, so sending again replaces the fiches.
///
/// Fails (never writes 0) when an amount cannot be written exactly.
pub fn jsonl(
    year: i32,
    contact: &Contact,
    debtor: &Debtor,
    fiches: &[Fiche],
) -> Result<String, &'static str> {
    let language = match contact.language.as_str() {
        "fr" | "de" => contact.language.clone(),
        _ => "nl".to_string(),
    };
    let mut lines: Vec<Value> = Vec::new();
    let mut c = Map::new();
    c.insert("$s".into(), json!("urn:r:d:c:1"));
    let contact_key = contact_key(debtor);
    let debtor_key = debtor_key(debtor);
    c.insert("k".into(), json!(contact_key));
    let name = |text: &str| -> Option<Value> {
        let text: String = text.trim().chars().take(50).collect();
        (!text.is_empty()).then(|| json!([text]))
    };
    if let Some(first) = name(&contact.first_name) {
        c.insert("fn".into(), first);
    }
    if let Some(last) = name(&contact.last_name) {
        c.insert("ln".into(), last);
    }
    c.insert("e".into(), json!(contact.email.trim()));
    if let Some((phone, mobile)) = international_phone(&contact.phone) {
        c.insert("p".into(), json!({ if mobile { "m" } else { "l" }: phone }));
    }
    c.insert("l".into(), json!(language));
    lines.push(Value::Object(c));

    let mut d = Map::new();
    d.insert("$s".into(), json!("urn:r:d:o:1"));
    d.insert("k".into(), json!(debtor_key));
    if let Some(number) = enterprise_number(debtor.vat_number.as_deref()) {
        d.insert("i".into(), json!({ "cbein": number }));
    }
    let debtor_name: String = debtor.name.trim().chars().take(255).collect();
    d.insert("n".into(), json!({ language.as_str(): debtor_name }));
    if let Some(address) = &debtor.address {
        d.insert("a".into(), address.to_json());
    }
    lines.push(Value::Object(d));

    for fiche in fiches {
        let key = beneficiary_key(fiche.beneficiary.customer_id);
        lines.push(
            fiche
                .beneficiary
                .resource(&key, &language, income_year_end(year)),
        );
    }
    for fiche in fiches {
        let mut f = Map::new();
        f.insert(
            "$s".into(),
            json!(format!("urn:f:d:{year}:50:{FICHE_SCHEMA_VERSION}")),
        );
        f.insert(
            "k".into(),
            json!(fiche_key(year, fiche.beneficiary.customer_id)),
        );
        f.insert(
            "b".into(),
            json!(beneficiary_key(fiche.beneficiary.customer_id)),
        );
        f.insert("c".into(), json!(contact_key));
        f.insert("d".into(), json!(debtor_key));
        f.insert("2010".into(), json!(fiche.sequence.to_string()));
        for (code, value) in &fiche.amounts.boxes {
            f.insert((*code).into(), number(value)?);
        }
        f.insert("2064".into(), number(&fiche.amounts.total())?);
        let profession: String = fiche.beneficiary.profession.trim().to_string();
        if !profession.is_empty() {
            f.insert("2107".into(), json!(profession));
        }
        lines.push(Value::Object(f));
    }
    Ok(lines
        .iter()
        .map(|line| format!("{line}\n"))
        .collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn d(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).unwrap()
    }

    #[test]
    fn national_numbers() {
        // Born in 1985 and in 2003 (check with "2" in front).
        let born_1985 = {
            let base = 850730033_u64;
            format!("{base:09}{:02}", 97 - base % 97)
        };
        assert!(national_number_valid(&born_1985));
        let born_2003 = {
            let base = 30215012_u64;
            format!("{base:09}{:02}", 97 - (2_000_000_000 + base) % 97)
        };
        assert!(national_number_valid(&born_2003));
        let typed = format!(
            "{}.{}.{}-{}.{}",
            &born_1985[..2],
            &born_1985[2..4],
            &born_1985[4..6],
            &born_1985[6..9],
            &born_1985[9..]
        );
        assert_eq!(parse_national_number(&typed), Ok(Some(born_1985.clone())));
        assert_eq!(parse_national_number(" "), Ok(None));
        let mut wrong = born_1985.clone();
        wrong.replace_range(10..11, if &born_1985[10..] == "0" { "1" } else { "0" });
        assert_eq!(parse_national_number(&wrong), Err(NATIONAL_NUMBER_INVALID));
        assert_eq!(
            parse_national_number("85073003328x"),
            Err(NATIONAL_NUMBER_INVALID)
        );
        assert_eq!(
            mask_national_number(&born_1985),
            format!("**.**.**-***.{}", &born_1985[9..])
        );
    }

    #[test]
    fn enterprise_and_vat_numbers() {
        assert_eq!(
            enterprise_number(Some("BE 0123.456.749")),
            Some("0123456749".into())
        );
        assert_eq!(
            enterprise_number(Some("BE123456749")),
            Some("0123456749".into())
        );
        assert_eq!(enterprise_number(Some("NL123456789B01")), None);
        // The first digit of an enterprise number is 0 or 1.
        assert_eq!(enterprise_number(Some("BE2123456789")), None);
        assert_eq!(
            enterprise_number(Some("BE1123456789")),
            Some("1123456789".into())
        );
        assert_eq!(enterprise_number(None), None);
        let on = income_year_end(2026);
        assert!(eu_vat_number(Some("BE0123456749"), on));
        assert!(eu_vat_number(Some("el 123456789"), on));
        assert!(!eu_vat_number(Some("CHE-123.456.789"), on));
        assert!(!eu_vat_number(None, on));
        assert!(!eu_vat_number(Some("GB123456789"), on));
        assert!(eu_vat_number(Some("GB123456789"), income_year_end(2020)));
        assert_eq!(nis_code("be"), Some("150"));
        assert_eq!(nis_code("NL"), Some("129"));
        assert_eq!(nis_code("EL"), nis_code("GR"));
        assert_eq!(nis_code("ZZ"), None);
    }

    #[test]
    fn phones() {
        assert_eq!(
            international_phone("0470 12 34 56"),
            Some(("+32470123456".into(), true))
        );
        assert_eq!(
            international_phone("09 123 45 67"),
            Some(("+3291234567".into(), false))
        );
        assert_eq!(
            international_phone("+31 20 123 4567"),
            Some(("+31201234567".into(), false))
        );
        assert_eq!(
            international_phone("+32 (0)470 12 34 56"),
            Some(("+32470123456".into(), true))
        );
        assert_eq!(international_phone("123"), None);
        assert_eq!(international_phone(""), None);
    }

    fn doc(id: u128, group: u128, supplier: u128, credit: bool, amount: &str) -> PurchaseDoc {
        PurchaseDoc {
            id: Uuid::from_u128(id),
            group_id: Uuid::from_u128(group),
            supplier_id: Uuid::from_u128(supplier),
            is_credit_note: credit,
            amount: d(amount),
            vat_number: None,
            under_vat_rules: false,
        }
    }

    #[test]
    fn amounts_follow_the_paid_part() {
        // Invoice 1: 1000 fees + 200 other net, 21 % VAT: 1452 to pay;
        // 726 paid in the year: half of the fees.
        // Invoice 2 with credit note 3: 500 commissions, credited 100,
        // 400 to pay, all paid.
        // Invoice 4: not paid in the year.
        let docs = vec![
            doc(1, 1, 9, false, "1452.00"),
            doc(2, 2, 9, false, "500.00"),
            doc(3, 2, 9, true, "100.00"),
            doc(4, 4, 9, false, "300.00"),
        ];
        let nets = HashMap::from([
            (Uuid::from_u128(1), vec![("2061".to_string(), d("1000.00"))]),
            (Uuid::from_u128(2), vec![("2060".to_string(), d("500.00"))]),
            (Uuid::from_u128(3), vec![("2060".to_string(), d("100.00"))]),
            (Uuid::from_u128(4), vec![("2061".to_string(), d("300.00"))]),
        ]);
        let paid = HashMap::from([
            (Uuid::from_u128(1), d("-726.00")),
            (Uuid::from_u128(2), d("-400.00")),
        ]);
        let result = amounts(2026, &docs, &nets, &paid);
        let mine = &result[&Uuid::from_u128(9)];
        assert_eq!(mine.boxes["2061"], d("500.00"));
        assert_eq!(mine.boxes["2060"], d("400.00"));
        assert_eq!(mine.total(), d("900.00"));
        assert!(!mine.negative);
        assert!(above_threshold(&mine.total(), 2026));
        assert!(!above_threshold(&d("250.00"), 2026));
        assert!(above_threshold(&d("250.01"), 2026));
        assert!(!above_threshold(&d("1000.00"), 2009));
        assert_eq!(threshold(2010), Some(d("250.00")));
    }

    #[test]
    fn eu_vat_invoices_are_left_out() {
        let mut vat_invoice = doc(1, 1, 9, false, "1210.00");
        vat_invoice.vat_number = Some("BE0123456749".into());
        vat_invoice.under_vat_rules = true;
        let mut small_business = doc(2, 2, 9, false, "400.00");
        small_business.vat_number = Some("BE0123456749".into());
        let nets = HashMap::from([
            (Uuid::from_u128(1), vec![("2061".to_string(), d("1000.00"))]),
            (Uuid::from_u128(2), vec![("2061".to_string(), d("400.00"))]),
        ]);
        let paid = HashMap::from([
            (Uuid::from_u128(1), d("-1210.00")),
            (Uuid::from_u128(2), d("-400.00")),
        ]);
        let result = amounts(2026, &[vat_invoice, small_business], &nets, &paid);
        let mine = &result[&Uuid::from_u128(9)];
        assert_eq!(mine.excluded, d("1000.00"));
        // Without VAT on the invoice (exemption scheme) it counts.
        assert_eq!(mine.total(), d("400.00"));
    }

    #[test]
    fn a_refund_larger_than_payments_gives_zero() {
        let docs = vec![doc(1, 1, 9, false, "500.00"), doc(2, 1, 9, true, "100.00")];
        let paid = HashMap::from([(Uuid::from_u128(2), d("100.00"))]);
        let nets = HashMap::from([
            (Uuid::from_u128(1), vec![("2061".to_string(), d("500.00"))]),
            (Uuid::from_u128(2), vec![("2061".to_string(), d("100.00"))]),
        ]);
        let mine = &amounts(2026, &docs, &nets, &paid)[&Uuid::from_u128(9)];
        assert!(mine.negative);
        assert_eq!(mine.total(), d("0"));
    }

    #[test]
    fn a_refund_on_a_fully_credited_invoice_is_flagged() {
        // Paid in full last year, credited in full, refunded this year.
        let docs = vec![doc(1, 1, 9, false, "500.00"), doc(2, 1, 9, true, "500.00")];
        let nets = HashMap::from([
            (Uuid::from_u128(1), vec![("2061".to_string(), d("500.00"))]),
            (Uuid::from_u128(2), vec![("2061".to_string(), d("500.00"))]),
        ]);
        let paid = HashMap::from([(Uuid::from_u128(2), d("500.00"))]);
        let mine = &amounts(2026, &docs, &nets, &paid)[&Uuid::from_u128(9)];
        assert!(mine.unallocated);
        assert_eq!(mine.total(), d("0"));
    }

    fn person() -> BeneficiaryFacts {
        BeneficiaryFacts {
            customer_id: Uuid::from_u128(9),
            name: "Jan Peeters".into(),
            customer_type: "natural".into(),
            first_name: "Jan".into(),
            last_name: "Peeters".into(),
            address: Some(FicheAddress {
                street: "Kerkstraat".into(),
                number: "20".into(),
                box_number: "3".into(),
                postal_code: "3400".into(),
                city: "Landen".into(),
                country_code: "BE".into(),
            }),
            ..BeneficiaryFacts::default()
        }
    }

    #[test]
    fn beneficiary_checks() {
        let jan = person();
        let (blocking, warnings) = jan.problems();
        assert!(blocking.is_empty());
        assert_eq!(warnings, vec![PERSON_NO_NATIONAL_NUMBER.to_string()]);
        let mut no_address = person();
        no_address.address = None;
        assert_eq!(no_address.problems().0, vec![PERSON_IDENTITY.to_string()]);
        let company = BeneficiaryFacts {
            customer_type: "legal".into(),
            name: "Advies BV".into(),
            ..person()
        };
        assert_eq!(
            company.problems().0,
            vec![COMPANY_ENTERPRISE_NUMBER.to_string()]
        );
        let with_number = BeneficiaryFacts {
            vat_number: Some("BE0123456749".into()),
            ..company.clone()
        };
        assert!(with_number.problems().0.is_empty());
        let mut foreign = company.clone();
        foreign.address.as_mut().unwrap().country_code = "NL".into();
        assert!(foreign.problems().0.is_empty());
        foreign.address.as_mut().unwrap().street.clear();
        assert_eq!(foreign.problems().0, vec![FOREIGN_ADDRESS.to_string()]);
        let mut unknown = person();
        unknown.address.as_mut().unwrap().country_code = "ZZ".into();
        assert_eq!(unknown.problems().0, vec![COUNTRY_UNKNOWN.to_string()]);
        // Without national register number: first name and house number too.
        let mut no_first_name = person();
        no_first_name.first_name.clear();
        assert_eq!(
            no_first_name.problems().0,
            vec![PERSON_IDENTITY.to_string()]
        );
        let mut no_house_number = person();
        no_house_number.address.as_mut().unwrap().number.clear();
        assert_eq!(
            no_house_number.problems().0,
            vec![PERSON_IDENTITY.to_string()]
        );
        // With it, a missing first name only warns.
        let mut with_number = no_first_name.clone();
        with_number.national_number = Some("85073003328".into());
        assert_eq!(
            with_number.problems(),
            (vec![], vec![PERSON_FIRST_NAME.to_string()])
        );
        // The debtor's country needs a NIS code.
        let debtor = Debtor {
            name: "X".into(),
            vat_number: Some("BE0123456749".into()),
            address: Some(FicheAddress {
                country_code: "ZZ".into(),
                ..person().address.unwrap()
            }),
        };
        assert_eq!(debtor.problems(), vec![COUNTRY_UNKNOWN.to_string()]);
    }

    /// Backlog 8: an amount is written with every digit, or the file is
    /// refused; never 0 in its place. "0.10" stays "0.10" only with
    /// serde_json's `arbitrary_precision`.
    #[test]
    fn amounts_are_written_exactly() {
        for (value, text) in [
            ("0.1", "0.10"),
            ("1234567890123.45", "1234567890123.45"),
            ("9999999999999.999", "10000000000000.00"),
            ("-0.005", "-0.01"),
        ] {
            assert_eq!(number(&d(value)).unwrap().to_string(), text, "{value}");
        }
    }

    #[test]
    fn the_file() {
        let contact = Contact {
            first_name: "Eva".into(),
            last_name: "Janssens".into(),
            email: "boekhouding@example.com".into(),
            phone: "0470 12 34 56".into(),
            language: "nl".into(),
        };
        let debtor = Debtor {
            name: "Voorbeeld BV".into(),
            vat_number: Some("BE0123456749".into()),
            address: Some(FicheAddress {
                street: "Voorbeeldstraat".into(),
                number: "1".into(),
                postal_code: "9000".into(),
                city: "Gent".into(),
                country_code: "BE".into(),
                ..FicheAddress::default()
            }),
        };
        let mut jan = person();
        jan.profession = "Spreker".into();
        let fiche = Fiche {
            beneficiary: jan,
            amounts: Amounts {
                boxes: BTreeMap::from([("2061", d("900.00")), ("2063", d("45.50"))]),
                ..Amounts::default()
            },
            sequence: 1,
        };
        let text = jsonl(2026, &contact, &debtor, &[fiche]).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(
            lines[0],
            json!({"$s": "urn:r:d:c:1", "k": "contact-0123456749", "fn": ["Eva"], "ln": ["Janssens"],
                "e": "boekhouding@example.com", "p": {"m": "+32470123456"}, "l": "nl"})
        );
        assert_eq!(
            lines[1],
            json!({"$s": "urn:r:d:o:1", "k": "debtor-0123456749", "i": {"cbein": "0123456749"},
                "n": {"nl": "Voorbeeld BV"},
                "a": {"s": "Voorbeeldstraat", "n": "1", "p": "9000", "c": "Gent", "l": "150"}})
        );
        let key = beneficiary_key(Uuid::from_u128(9));
        assert_eq!(
            lines[2],
            json!({"$s": "urn:r:d:p:1", "k": key, "fn": ["Jan"], "ln": ["Peeters"],
                "a": {"s": "Kerkstraat", "n": "20", "b": "3", "p": "3400", "c": "Landen", "l": "150"}})
        );
        let mut expected = json!({"$s": "urn:f:d:2026:50:2",
            "k": fiche_key(2026, Uuid::from_u128(9)),
            "b": key, "c": "contact-0123456749", "d": "debtor-0123456749", "2010": "1",
            "2107": "Spreker"});
        for (code, value) in [("2061", "900.00"), ("2063", "45.50"), ("2064", "945.50")] {
            expected[code] = serde_json::from_str(value).unwrap();
        }
        assert_eq!(lines[3], expected);
        // Amounts are written with two decimals.
        assert!(text.contains("\"2064\":945.50"));
    }
}
