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

//! Customers and suppliers (Odoo: res.partner). A row becomes a
//! `CustomerUserInput` of the core, so the VAT number, IBAN, BIC, language,
//! payment days and the address are checked as on the contact form, and
//! is stored by the contacts repository. A row updates the contact of its
//! external id, else (unless switched off) the contact with its VAT number,
//! else, without VAT number and external id, the contact with its exact
//! name; otherwise it makes a new one. Only mapped columns change a
//! contact.

use super::lookup;
use super::{
    Ctx, Done, Field, Importer, Kind, Outcome, Problem, Problems, Row, db_problem, fill,
    problems_of,
};
use crate::messages::{
    ACCOUNT_UNKNOWN, ADDRESS_SKIPPED, COMPANY_TYPE_INVALID, COUNTRY_UNKNOWN, DUPLICATE_IN_FILE,
};
use crate::values::{normalize, vat_key};
use async_trait::async_trait;
use obvia::tenant::address::dto::user_input::AddressUserInputHelper;
use obvia::tenant::customers::dto::user_input::{CustomerUserInput, CustomerUserInputHelper};
use obvia::tenant::customers::repository::{insert_on, update_on};
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

pub const FIELDS: &[Field] = &[
    Field {
        key: "external_id",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "externalid",
            "id",
            "externeid",
            "identifiantexterne",
            "kulsoazonosito",
            "xmlid",
        ],
        example: "klant-001",
    },
    Field {
        key: "odoo_id",
        required: false,
        kind: Kind::Code,
        synonyms: &["odooid", "databaseid"],
        example: "",
    },
    Field {
        key: "name",
        required: true,
        kind: Kind::Text,
        synonyms: &[
            "name",
            "naam",
            "nom",
            "nev",
            "bedrijfsnaam",
            "companyname",
            "raisonsociale",
            "partner",
            "displayname",
            "klantnaam",
            "relatie",
        ],
        example: "Tulp Proef NV",
    },
    Field {
        key: "company_type",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "companytype",
            "iscompany",
            "isacompany",
            "soort",
            "type",
            "typedepartenaire",
            "customertype",
            "partnertipus",
        ],
        example: "company",
    },
    Field {
        key: "contact_name",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "contactname",
            "contact",
            "contactpersoon",
            "contactperson",
            "personnedecontact",
            "kapcsolattarto",
        ],
        example: "An Peeters",
    },
    Field {
        key: "is_customer",
        required: false,
        kind: Kind::Bool,
        synonyms: &[
            "iscustomer",
            "customer",
            "klant",
            "client",
            "vevo",
            "customerrank",
        ],
        example: "1",
    },
    Field {
        key: "is_supplier",
        required: false,
        kind: Kind::Bool,
        synonyms: &[
            "issupplier",
            "supplier",
            "vendor",
            "leverancier",
            "fournisseur",
            "szallito",
            "supplierrank",
        ],
        example: "0",
    },
    Field {
        key: "email",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "email",
            "mail",
            "emailadres",
            "courriel",
            "adresseemail",
            "emailcim",
        ],
        example: "info@tulp.example",
    },
    Field {
        key: "phone",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "phone",
            "phonenumber",
            "telefoon",
            "telefoonnummer",
            "telephone",
            "tel",
            "telefon",
            "telefonszam",
            "gsm",
            "mobile",
            "mobiel",
        ],
        example: "+3230000001",
    },
    Field {
        key: "vat_number",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "vat",
            "vatnumber",
            "vatid",
            "taxid",
            "btw",
            "btwnummer",
            "tva",
            "numerotva",
            "numerodetva",
            "adoszam",
            "kozossegiadoszam",
            "ondernemingsnummer",
        ],
        example: "BE0000000097",
    },
    Field {
        key: "street",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "street",
            "straat",
            "rue",
            "address",
            "adres",
            "adresse",
            "utca",
            "street1",
            "straatnaam",
        ],
        example: "Stationsstraat 5",
    },
    Field {
        key: "house_number",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "housenumber",
            "huisnummer",
            "nummer",
            "numero",
            "number",
            "nr",
            "hazszam",
        ],
        example: "",
    },
    Field {
        key: "postal_code",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "postalcode",
            "zip",
            "zipcode",
            "postcode",
            "codepostal",
            "iranyitoszam",
        ],
        example: "2000",
    },
    Field {
        key: "city",
        required: false,
        kind: Kind::Text,
        synonyms: &[
            "city",
            "stad",
            "gemeente",
            "plaats",
            "woonplaats",
            "ville",
            "localite",
            "varos",
            "telepules",
        ],
        example: "Antwerpen",
    },
    Field {
        key: "country_code",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "country",
            "countrycode",
            "countryid",
            "land",
            "landcode",
            "pays",
            "orszag",
            "orszagkod",
        ],
        example: "BE",
    },
    Field {
        key: "language",
        required: false,
        kind: Kind::Code,
        synonyms: &["language", "lang", "taal", "langue", "nyelv"],
        example: "nl",
    },
    Field {
        key: "payment_days",
        required: false,
        kind: Kind::Number,
        synonyms: &[
            "paymentdays",
            "paymentterm",
            "paymentterms",
            "betalingstermijn",
            "termijn",
            "delaidepaiement",
            "conditionsdepaiement",
            "fizetesihatarido",
        ],
        example: "30",
    },
    Field {
        key: "iban",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "iban",
            "bankaccount",
            "accountnumber",
            "bankaccountnumber",
            "accnumber",
            "rekeningnummer",
            "bankrekening",
            "comptebancaire",
            "bankszamla",
            "bankids",
        ],
        example: "BE71096123456769",
    },
    Field {
        key: "bic",
        required: false,
        kind: Kind::Code,
        synonyms: &["bic", "swift", "bicswift", "bankbic"],
        example: "",
    },
    Field {
        key: "expense_account",
        required: false,
        kind: Kind::Code,
        synonyms: &[
            "expenseaccount",
            "kostenrekening",
            "comptedecharge",
            "raforditasszamla",
        ],
        example: "",
    },
];

/// The address fields of a row.
const ADDRESS: &[&str] = &[
    "street",
    "house_number",
    "postal_code",
    "city",
    "country_code",
];

/// Country names as exports write them, to their ISO code.
const COUNTRY_NAMES: &[(&str, &str)] = &[
    ("belgium", "BE"),
    ("belgie", "BE"),
    ("belgique", "BE"),
    ("belgien", "BE"),
    ("belgium", "BE"),
    ("netherlands", "NL"),
    ("nederland", "NL"),
    ("paysbas", "NL"),
    ("niederlande", "NL"),
    ("hollandia", "NL"),
    ("france", "FR"),
    ("frankrijk", "FR"),
    ("frankreich", "FR"),
    ("franciaorszag", "FR"),
    ("germany", "DE"),
    ("duitsland", "DE"),
    ("allemagne", "DE"),
    ("deutschland", "DE"),
    ("nemetorszag", "DE"),
    ("luxembourg", "LU"),
    ("luxemburg", "LU"),
    ("hungary", "HU"),
    ("hongarije", "HU"),
    ("hongrie", "HU"),
    ("magyarorszag", "HU"),
    ("unitedkingdom", "GB"),
    ("verenigdkoninkrijk", "GB"),
    ("royaumeuni", "GB"),
    ("spain", "ES"),
    ("spanje", "ES"),
    ("espagne", "ES"),
    ("italy", "IT"),
    ("italie", "IT"),
    ("italia", "IT"),
    ("austria", "AT"),
    ("oostenrijk", "AT"),
    ("autriche", "AT"),
    ("ireland", "IE"),
    ("ierland", "IE"),
    ("irlande", "IE"),
    ("poland", "PL"),
    ("polen", "PL"),
    ("pologne", "PL"),
    ("portugal", "PT"),
    ("switzerland", "CH"),
    ("zwitserland", "CH"),
    ("suisse", "CH"),
    ("unitedstates", "US"),
    ("verenigdestaten", "US"),
    ("etatsunis", "US"),
];

/// The ISO code of a country as written in a file.
pub fn country_code(text: &str) -> Option<String> {
    let t = text.trim();
    if t.len() == 2 && t.chars().all(|c| c.is_ascii_alphabetic()) {
        return Some(t.to_ascii_uppercase());
    }
    let key = normalize(t);
    COUNTRY_NAMES
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, code)| code.to_string())
}

/// `Kerkstraat 12` is street and number; so is `12 rue de la Paix`.
pub fn split_street(street: &str) -> (String, String) {
    let s = street.trim();
    let is_number = |w: &str| w.chars().next().is_some_and(|c| c.is_ascii_digit()) && w.len() <= 10;
    if let Some((head, last)) = s.rsplit_once(' ')
        && is_number(last)
    {
        return (
            head.trim_end_matches(',').trim().to_string(),
            last.to_string(),
        );
    }
    if let Some((first, rest)) = s.split_once(' ')
        && is_number(first.trim_end_matches(','))
    {
        return (
            rest.trim().to_string(),
            first.trim_end_matches(',').to_string(),
        );
    }
    (s.to_string(), String::new())
}

/// `company`, `person` and their words in the four languages (Odoo exports
/// `is_company` as True/False).
fn customer_type(text: &str) -> Option<&'static str> {
    match normalize(text).as_str() {
        "company" | "legal" | "bedrijf" | "onderneming" | "rechtspersoon" | "societe"
        | "entreprise" | "ceg" | "true" | "1" | "yes" | "ja" => Some("legal"),
        "person" | "individual" | "natural" | "persoon" | "particulier" | "prive" | "individu"
        | "personne" | "maganszemely" | "false" | "0" | "no" | "nee" => Some("natural"),
        _ => None,
    }
}

/// `nl`, `nl_BE`, `Dutch / Nederlands`: the language code the contact keeps.
fn language(text: &str) -> String {
    let t = text.trim().to_ascii_lowercase();
    let code: String = t.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    match code.as_str() {
        "dutch" | "nederlands" => "nl".into(),
        "french" | "francais" => "fr".into(),
        "english" => "en".into(),
        "hungarian" | "magyar" => "hu".into(),
        _ if code.len() >= 2 => code[..2].to_string(),
        _ => t,
    }
}

#[derive(sqlx::FromRow)]
struct Existing {
    name: String,
    contact_name: Option<String>,
    email: Option<String>,
    phone_number: Option<String>,
    vat_number: Option<String>,
    language: Option<String>,
    payment_days: Option<i32>,
    is_customer: bool,
    is_supplier: bool,
    iban: Option<String>,
    bic: Option<String>,
    expense_account_id: Option<Uuid>,
    status: String,
    customer_type: String,
    billing_address: Option<Uuid>,
    mailing_address: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct StoredAddress {
    address_type: String,
    country_code: String,
    postal_code: String,
    settlement: String,
    mailbox: String,
    topographic_number: String,
    name_of_public_space: String,
    type_of_public_space: String,
    house_number: String,
    building: String,
    stairway: String,
    floor: String,
    door: String,
}

async fn address_helper(
    conn: &mut PgConnection,
    id: Option<Uuid>,
) -> sqlx::Result<Option<AddressUserInputHelper>> {
    let Some(id) = id else { return Ok(None) };
    let row: Option<StoredAddress> = sqlx::query_as(
        "SELECT type::text AS address_type, country_code::text AS country_code,
                coalesce(postal_code, '')::text AS postal_code, coalesce(settlement, '')::text AS settlement,
                coalesce(mailbox, '')::text AS mailbox, coalesce(topographic_number, '')::text AS topographic_number,
                coalesce(name_of_public_space, '')::text AS name_of_public_space,
                coalesce(type_of_public_space, '')::text AS type_of_public_space,
                coalesce(house_number, '')::text AS house_number, coalesce(building, '')::text AS building,
                coalesce(stairway, '')::text AS stairway, coalesce(floor, '')::text AS floor,
                coalesce(door, '')::text AS door
         FROM address WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(|r| AddressUserInputHelper {
        id: Some(id.to_string()),
        address_type: r.address_type,
        country_code: r.country_code,
        postal_code: r.postal_code,
        settlement: r.settlement,
        mailbox: r.mailbox,
        topographic_number: r.topographic_number,
        name_of_public_space: r.name_of_public_space,
        type_of_public_space: r.type_of_public_space,
        house_number: r.house_number,
        building: r.building,
        stairway: r.stairway,
        floor: r.floor,
        door: r.door,
    }))
}

/// The contact as its form would show it, to overlay the row on.
async fn helper_of(conn: &mut PgConnection, id: Uuid) -> sqlx::Result<CustomerUserInputHelper> {
    let e: Existing = sqlx::query_as(
        "SELECT name, contact_name, email, phone_number, vat_number, language, payment_days,
                is_customer, is_supplier, iban, bic, expense_account_id, status, customer_type,
                billing_address, mailing_address
         FROM customers WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    let opt = |v: Option<String>| v.unwrap_or_default();
    Ok(CustomerUserInputHelper {
        id: Some(id.to_string()),
        name: e.name,
        contact_name: opt(e.contact_name),
        email: opt(e.email),
        phone_number: opt(e.phone_number),
        vat_number: opt(e.vat_number),
        language: opt(e.language),
        payment_days: e.payment_days.map(|d| d.to_string()).unwrap_or_default(),
        is_customer: e.is_customer.to_string(),
        is_supplier: e.is_supplier.to_string(),
        iban: opt(e.iban),
        bic: opt(e.bic),
        expense_account_id: e
            .expense_account_id
            .map(|i| i.to_string())
            .unwrap_or_default(),
        status: e.status,
        customer_type: e.customer_type,
        billing_address: address_helper(conn, e.billing_address).await?,
        mailing_address: address_helper(conn, e.mailing_address).await?,
    })
}

fn blank() -> CustomerUserInputHelper {
    CustomerUserInputHelper {
        id: None,
        name: String::new(),
        contact_name: String::new(),
        email: String::new(),
        phone_number: String::new(),
        vat_number: String::new(),
        language: String::new(),
        payment_days: String::new(),
        is_customer: String::new(),
        is_supplier: String::new(),
        iban: String::new(),
        bic: String::new(),
        expense_account_id: String::new(),
        status: "active".into(),
        customer_type: "legal".into(),
        billing_address: None,
        mailing_address: None,
    }
}

pub struct Contacts {
    /// The key of each contact seen in this file, with its row.
    seen: HashMap<String, usize>,
}

impl Contacts {
    pub async fn new(_conn: &mut PgConnection) -> Result<Self, Problem> {
        Ok(Contacts {
            seen: HashMap::new(),
        })
    }

    /// The contact the row updates, if any.
    async fn existing(
        &self,
        conn: &mut PgConnection,
        ctx: &Ctx,
        row: &Row,
    ) -> Result<Option<Uuid>, Problem> {
        if let Some(ext) = row.text("external_id")
            && let Some(id) = lookup::find(
                conn,
                &ctx.source,
                "res.partner",
                ext,
                row.odoo_id(),
                "customers",
            )
            .await
            .map_err(db_problem)?
        {
            return Ok(Some(id));
        }
        if !ctx.match_existing {
            return Ok(None);
        }
        if let Some(vat) = row.text("vat_number") {
            return lookup::contact_by_vat(conn, vat, "vat_number").await;
        }
        if row.text("external_id").is_none()
            && let Some(name) = row.text("name")
        {
            return lookup::contact_by_name(conn, name, "name").await;
        }
        Ok(None)
    }
}

/// The calling code and national trunk prefix of the countries whose
/// national numbers are read (ITU-T E.164 assignments; the trunk prefix as
/// the national numbering plans write it).
const CALLING: &[(&str, &str, &str)] = &[
    ("BE", "32", "0"),
    ("NL", "31", "0"),
    ("FR", "33", "0"),
    ("DE", "49", "0"),
    ("LU", "352", ""),
    ("HU", "36", "06"),
];

/// A phone number as the contact stores it (E.164): spaces, dots,
/// dashes, slashes and brackets dropped, `00` read as `+`
/// (`+32 9 000 00 01` is `+3290000001`). A national number is read in
/// `country` (ISO code): its trunk prefix becomes the calling code
/// (`09 123 45 67` in Belgium is `+3291234567`, `06 30 123 4567` in
/// Hungary `+36301234567`). Another country's national number stays as
/// it is, and the contact's check refuses it.
pub fn phone(text: &str, country: &str) -> String {
    let digits: String = text
        .chars()
        .filter(|c| !matches!(c, ' ' | '.' | '-' | '/' | '(' | ')' | '\u{a0}'))
        .collect();
    if let Some(rest) = digits.strip_prefix("00") {
        return format!("+{rest}");
    }
    if digits.starts_with('+') {
        return digits;
    }
    match CALLING
        .iter()
        .find(|(code, _, _)| code.eq_ignore_ascii_case(country.trim()))
    {
        Some((_, calling, trunk)) if !trunk.is_empty() => match digits.strip_prefix(trunk) {
            Some(rest) if !rest.is_empty() => format!("+{calling}{rest}"),
            _ => digits,
        },
        Some((_, calling, _)) if !digits.is_empty() => format!("+{calling}{digits}"),
        _ => digits,
    }
}

/// The contact's own field names as the import's fields.
fn own_fields(problems: Vec<Problem>) -> Vec<Problem> {
    problems
        .into_iter()
        .map(|mut p| {
            if p.field.as_deref() == Some("phone_number") {
                p.field = Some("phone".into());
            }
            p
        })
        .collect()
}

/// Puts the mapped values of the row on the helper; the address only when
/// the row has one (a row without address keeps the contact's).
async fn overlay(
    conn: &mut PgConnection,
    ctx: &Ctx,
    row: &Row,
    h: &mut CustomerUserInputHelper,
    p: &mut Problems,
) {
    let set = |field: &str, slot: &mut String| {
        if row.has(field) {
            *slot = row.text(field).unwrap_or_default().to_string();
        }
    };
    set("name", &mut h.name);
    set("contact_name", &mut h.contact_name);
    set("email", &mut h.email);
    if row.has("phone") {
        // A national number is read in the contact's country, else the
        // company's.
        let country = row
            .text("country_code")
            .and_then(country_code)
            .unwrap_or_else(|| ctx.country.clone());
        h.phone_number = row
            .text("phone")
            .map(|t| phone(t, &country))
            .unwrap_or_default();
    }
    set("vat_number", &mut h.vat_number);
    set("iban", &mut h.iban);
    set("bic", &mut h.bic);
    if row.has("language") {
        h.language = row.text("language").map(language).unwrap_or_default();
    }
    if row.has("payment_days") {
        h.payment_days = match row.text("payment_days") {
            None => String::new(),
            Some(text) => {
                let digits: String = text
                    .chars()
                    .skip_while(|c| !c.is_ascii_digit())
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if digits.is_empty() {
                    text.to_string()
                } else {
                    digits
                }
            }
        };
    }
    if let Some(text) = row.text("company_type") {
        match customer_type(text) {
            Some(kind) => h.customer_type = kind.into(),
            None => {
                p.push(Problem::error(Some("company_type"), COMPANY_TYPE_INVALID).with_value(text))
            }
        }
    }
    for (field, slot) in [
        ("is_customer", &mut h.is_customer),
        ("is_supplier", &mut h.is_supplier),
    ] {
        if let Some(flag) = p.take(ctx.flag(row, field)).flatten() {
            *slot = flag.to_string();
        }
    }
    // A supplier only (Odoo: supplier_rank without customer_rank).
    if h.id.is_none() && h.is_supplier == "true" && !row.has("is_customer") {
        h.is_customer = "false".into();
    }
    if row.has("expense_account") {
        h.expense_account_id = match row.text("expense_account") {
            None => String::new(),
            Some(code) => match lookup::account(conn, &ctx.source, code, "expense_account").await {
                Ok((id, _, true)) => id.to_string(),
                Ok(_) => {
                    p.push(
                        Problem::error(Some("expense_account"), fill(ACCOUNT_UNKNOWN, &[code]))
                            .with_value(code),
                    );
                    String::new()
                }
                Err(problem) => {
                    p.push(problem);
                    String::new()
                }
            },
        };
    }
    // A company needs a contact person on the form; the import uses the
    // name when the file has none.
    if h.customer_type == "legal" && h.contact_name.trim().is_empty() {
        h.contact_name = h.name.clone();
    }
    if ADDRESS.iter().any(|f| row.text(f).is_some()) {
        let mut a = h.billing_address.clone().unwrap_or(AddressUserInputHelper {
            id: None,
            address_type: "full_address".into(),
            country_code: ctx.country.clone(),
            postal_code: String::new(),
            settlement: String::new(),
            mailbox: String::new(),
            topographic_number: String::new(),
            name_of_public_space: String::new(),
            type_of_public_space: String::new(),
            house_number: String::new(),
            building: String::new(),
            stairway: String::new(),
            floor: String::new(),
            door: String::new(),
        });
        if row.has("street") {
            let street = row.text("street").unwrap_or_default();
            if row.has("house_number") {
                a.name_of_public_space = street.to_string();
            } else {
                let (name, number) = split_street(street);
                a.name_of_public_space = name;
                a.house_number = number;
            }
        }
        if row.has("house_number") {
            a.house_number = row.text("house_number").unwrap_or_default().to_string();
        }
        if row.has("postal_code") {
            a.postal_code = row.text("postal_code").unwrap_or_default().to_string();
        }
        if row.has("city") {
            a.settlement = row.text("city").unwrap_or_default().to_string();
        }
        if let Some(country) = row.text("country_code") {
            match country_code(country) {
                Some(code) => a.country_code = code,
                None => p.push(
                    Problem::error(Some("country_code"), fill(COUNTRY_UNKNOWN, &[country]))
                        .with_value(country),
                ),
            }
        }
        h.billing_address = Some(a);
    }
}

fn same(a: &CustomerUserInputHelper, b: &CustomerUserInputHelper) -> bool {
    serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

#[async_trait]
impl Importer for Contacts {
    async fn row(
        &mut self,
        conn: &mut PgConnection,
        ctx: &Ctx,
        row: &Row,
    ) -> Result<Done, Vec<Problem>> {
        let mut p = Problems::default();
        let name = p.take(ctx.required(row, "name").map(str::to_string));
        let key = row
            .text("external_id")
            .map(|e| format!("id:{e}"))
            .or_else(|| {
                row.text("vat_number")
                    .map(|v| format!("vat:{}", vat_key(v)))
            })
            .or_else(|| name.as_ref().map(|n| format!("name:{}", n.to_lowercase())));
        if let Some(key) = &key
            && let Some(first) = self.seen.get(key)
        {
            return Err(vec![Problem::error(
                None,
                fill(DUPLICATE_IN_FILE, &[&first.to_string()]),
            )]);
        }
        let existing = p.take(self.existing(conn, ctx, row).await).flatten();
        let before = match existing {
            Some(id) => Some(helper_of(conn, id).await.map_err(|e| vec![db_problem(e)])?),
            None => None,
        };
        let mut helper = before.clone().unwrap_or_else(blank);
        overlay(conn, ctx, row, &mut helper, &mut p).await;
        p.into_result()?;
        if let Some(key) = key {
            self.seen.insert(key, row.number);
        }
        let mut warnings = Vec::new();
        let (id, outcome) = match existing {
            Some(id) if before.as_ref().is_some_and(|b| same(b, &helper)) => {
                (id, Outcome::Unchanged)
            }
            _ => {
                let input = match CustomerUserInput::try_from(helper.clone()) {
                    Ok(input) => input,
                    Err(errors) => {
                        let all = own_fields(problems_of(
                            &serde_json::to_value(&errors).unwrap_or_default(),
                            "",
                        ));
                        let address_only = all.iter().all(|pr| {
                            pr.field
                                .as_deref()
                                .is_some_and(|f| f.starts_with("billing_address"))
                        });
                        if !address_only {
                            return Err(all);
                        }
                        // The contact without the address of the row: it
                        // keeps the one it had.
                        warnings.push(Problem::warning(Some("street"), ADDRESS_SKIPPED));
                        helper.billing_address =
                            before.as_ref().and_then(|b| b.billing_address.clone());
                        CustomerUserInput::try_from(helper).map_err(|e| {
                            own_fields(problems_of(
                                &serde_json::to_value(&e).unwrap_or_default(),
                                "",
                            ))
                        })?
                    }
                };
                match existing {
                    Some(id) => {
                        update_on(conn, &input, ctx.user)
                            .await
                            .map_err(|e| vec![db_problem(e)])?;
                        (id, Outcome::Updated)
                    }
                    None => {
                        let made = insert_on(conn, &input, ctx.user)
                            .await
                            .map_err(|e| vec![db_problem(e)])?;
                        (made.id, Outcome::Created)
                    }
                }
            }
        };
        if let Some(ext) = row.text("external_id") {
            lookup::remember(
                conn,
                &ctx.source,
                "res.partner",
                ext,
                row.odoo_id(),
                "customers",
                id,
                ctx.job,
            )
            .await
            .map_err(|e| vec![db_problem(e)])?;
        }
        Ok(Done { outcome, warnings })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_numbers_lose_their_separators_and_get_their_country() {
        assert_eq!(phone("+32 9 000 00 01", "BE"), "+3290000001");
        assert_eq!(phone("0032 9/000.00.01", "BE"), "+3290000001");
        assert_eq!(phone("09 123 45 67", "BE"), "+3291234567");
        assert_eq!(phone("0475 12 34 56", "BE"), "+32475123456");
        assert_eq!(phone("0475 12 34 56", "be"), "+32475123456");
        assert_eq!(phone("+36-30-123-4567", "BE"), "+36301234567");
        assert_eq!(phone("06 30 123 4567", "HU"), "+36301234567");
        assert_eq!(phone("020 123 4567", "NL"), "+31201234567");
        assert_eq!(phone("01 23 45 67 89", "FR"), "+33123456789");
        assert_eq!(phone("030 1234567", "DE"), "+49301234567");
        assert_eq!(phone("26 12 34", "LU"), "+352261234");
        // A country without a plan here: left for the contact's check.
        assert_eq!(phone("09 000 00 01", "US"), "090000001");
    }
}
