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

//! The header of a quote or invoice (customer, dates, language, notes and
//! lines), the messages they share, and the copies of seller and customer
//! that are kept in a final invoice.

use crate::common::error::RepositoryResult;
use crate::common::error::v2::{AppError, AppErrorVisibility};
use crate::common::types::{IsoDate, UuidVO};
use crate::common::value_object::{ValueObjectOptional, ValueObjectRequired};
use crate::tenant::address::model::Address;
use crate::tenant::invoicing_settings::model::InvoicingSettings;
use crate::tenant::sales::calc::{TOO_LARGE, fits_amount};
use crate::tenant::sales::lines::{
    MAX_LINES, REQUIRED, SalesLineHelper, SalesLineInput, TOO_MANY_LINES, parse_language,
    parse_lines,
};
use axum::http::StatusCode;
use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sqlx::{FromRow, PgConnection};
use tracing::Level;
use uuid::Uuid;

pub const CUSTOMER_NOT_FOUND: &str = "Az ügyfél nem található";
pub const TAX_UNUSABLE: &str = "Ez az adókulcs nem használható";
pub const ONLY_DRAFT: &str = "Csak piszkozat módosítható és törölhető";
pub const NO_LINES: &str = "Legalább egy sor szükséges";
pub const NOT_ISSUED: &str = "Csak kiadott dokumentum küldhető el";
pub const SECOND_DATE_BEFORE: &str = "Ez a dátum nem lehet korábbi a dokumentum dátumánál";
pub const NOTES_TOO_LONG: &str = "A megjegyzés legfeljebb 2000 karakter lehet";
pub const MAIL_OFF: &str = "Az e-mail küldés nincs beállítva; töltse le a PDF-et";
pub const MAIL_SENT: &str = "Az e-mail elküldve";
pub const EMAIL_INVALID: &str = "A megadott e-mail cím formátuma nem megfelelő";

/// A parsed header and lines; `second_date` is the valid-until date of a
/// quote or the due date of an invoice (None: calculated by the server).
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentInput {
    pub id: Option<Uuid>,
    pub customer_id: Uuid,
    pub date: NaiveDate,
    pub second_date: Option<NaiveDate>,
    pub language: Option<String>,
    pub notes: String,
    pub lines: Vec<SalesLineInput>,
}

/// A document ready to be stored: the language and the second date are
/// filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentDraft {
    pub id: Option<Uuid>,
    pub customer_id: Uuid,
    pub date: NaiveDate,
    pub second_date: NaiveDate,
    pub language: String,
    pub notes: String,
    pub lines: Vec<SalesLineInput>,
}

/// `{ id }` of a document.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct IdInput {
    pub id: Uuid,
}

/// `{ id, updated_at }`: act on the document only if it did not change.
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct VersionInput {
    pub id: Uuid,
    pub updated_at: DateTime<Utc>,
}

/// `{ id, to }`: e-mail the document to `to` (empty: the customer's e-mail).
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SendInput {
    pub id: Uuid,
    #[serde(default)]
    pub to: String,
}

/// Field errors of a document, keyed by the API's field names.
#[derive(Debug)]
pub struct DocumentInputError(pub Value);

impl std::fmt::Display for DocumentInputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DocumentInputError: {}", self.0)
    }
}

impl From<DocumentInputError> for AppError {
    fn from(value: DocumentInputError) -> Self {
        AppError::new(
            Level::DEBUG,
            StatusCode::UNPROCESSABLE_ENTITY,
            AppErrorVisibility::UserFacing,
            json!({"message": "Kérjük ellenőrizze a hibás mezőket!", "fields": value.0}),
        )
    }
}

/// The raw fields of a header, with the API names of the two dates.
pub struct RawHeader<'a> {
    pub id: &'a Option<String>,
    pub customer_id: &'a str,
    pub date: (&'static str, &'a str),
    pub second_date: (&'static str, &'a str),
    pub language: &'a str,
    pub notes: &'a str,
    pub lines: &'a [SalesLineHelper],
}

pub fn parse_document(raw: RawHeader) -> Result<DocumentInput, DocumentInputError> {
    let mut fields = Map::new();
    let id = raw
        .id
        .clone()
        .unwrap_or_default()
        .parse::<ValueObjectOptional<UuidVO>>()
        .map_err(|e| fields.insert("id".into(), e.to_string().into()))
        .ok()
        .and_then(|v| v.as_uuid());
    let customer_id = raw
        .customer_id
        .parse::<ValueObjectRequired<UuidVO>>()
        .map_err(|e| fields.insert("customer_id".into(), e.to_string().into()))
        .ok()
        .and_then(|v| v.as_uuid().ok());
    let date = raw
        .date
        .1
        .parse::<ValueObjectRequired<IsoDate>>()
        .map_err(|e| fields.insert(raw.date.0.into(), e.to_string().into()))
        .ok()
        .and_then(|v| v.as_date_naive().ok().copied());
    let second_date = raw
        .second_date
        .1
        .parse::<ValueObjectOptional<IsoDate>>()
        .map_err(|e| fields.insert(raw.second_date.0.into(), e.to_string().into()))
        .ok()
        .and_then(|v| v.as_date_naive().copied());
    if let (Some(date), Some(second)) = (date, second_date)
        && second < date
    {
        fields.insert(raw.second_date.0.into(), SECOND_DATE_BEFORE.into());
    }
    let language = parse_language(raw.language)
        .map_err(|e| fields.insert("language".into(), e.into()))
        .ok()
        .flatten();
    let notes = raw.notes.trim().to_string();
    if notes.chars().count() > 2000 {
        fields.insert("notes".into(), NOTES_TOO_LONG.into());
    }
    let lines = if raw.lines.len() > MAX_LINES {
        fields.insert("lines".into(), TOO_MANY_LINES.into());
        None
    } else {
        parse_lines(raw.lines)
            .map_err(|errors| fields.insert("line_errors".into(), json!(errors)))
            .ok()
    };
    // The totals are stored as numeric(15, 2); VAT at most doubles the net.
    if let Some(lines) = &lines {
        let total: BigDecimal = lines.iter().map(|l| &l.net).sum();
        if !fits_amount(&(total * BigDecimal::from(2))) {
            fields.insert("lines".into(), TOO_LARGE.into());
        }
    }
    match (customer_id, date, lines) {
        (Some(customer_id), Some(date), Some(lines)) if fields.is_empty() => Ok(DocumentInput {
            id,
            customer_id,
            date,
            second_date,
            language,
            notes,
            lines,
        }),
        _ => {
            if customer_id.is_none() && !fields.contains_key("customer_id") {
                fields.insert("customer_id".into(), REQUIRED.into());
            }
            Err(DocumentInputError(Value::Object(fields)))
        }
    }
}

/// What a document needs to know about its customer.
#[derive(Clone, Debug, FromRow)]
pub struct CustomerFacts {
    pub id: Uuid,
    pub name: String,
    pub customer_type: String,
    pub language: Option<String>,
    pub payment_days: Option<i32>,
    pub vat_number: Option<String>,
    pub email: Option<String>,
    pub contact_name: Option<String>,
    pub billing_address: Option<Uuid>,
    /// Company register number (KvK, OIN), for Peppol.
    pub registration_number: Option<String>,
}

/// The customer when it exists and is not deleted.
pub async fn customer_facts(
    conn: &mut PgConnection,
    id: Uuid,
) -> RepositoryResult<Option<CustomerFacts>> {
    Ok(sqlx::query_as::<_, CustomerFacts>(
        "SELECT id, name, customer_type, language, payment_days, vat_number, email, contact_name,
             billing_address, registration_number
         FROM customers WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?)
}

/// The street, postal code, city and country of an address, kept next to
/// the printed text so a Peppol invoice can be written later (UBL needs the
/// parts).
pub fn address_parts(address: &Address) -> Value {
    let house_number = crate::tenant::address::model::with_addition(
        &address.country_code,
        &address.house_number,
        &address.building,
    );
    let street = [
        address.name_of_public_space.as_deref(),
        address.type_of_public_space.as_deref(),
        house_number.as_deref(),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" ");
    let additional = match (&address.door, &address.mailbox) {
        (Some(door), _) if !door.trim().is_empty() => format!("bus {}", door.trim()),
        (_, Some(mailbox)) if !mailbox.trim().is_empty() => mailbox.trim().to_string(),
        _ => String::new(),
    };
    json!({
        "street": street,
        "additional": additional,
        "postal_code": address.postal_code,
        "city": address.settlement,
        "country_code": address.country_code,
    })
}

/// An address by id (None when there is none).
pub async fn address_by_id(
    conn: &mut PgConnection,
    id: Option<Uuid>,
) -> RepositoryResult<Option<Address>> {
    let Some(id) = id else {
        return Ok(None);
    };
    Ok(sqlx::query_as::<_, Address>(
        "SELECT id, coalesce(type, '') as type, country_code, postal_code, settlement, mailbox,
             topographic_number, name_of_public_space, type_of_public_space, house_number,
             building, stairway, floor, door, created_by_id, created_at, updated_at, deleted_at
         FROM address WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?)
}

/// The printed address and its parts.
async fn address_text(
    conn: &mut PgConnection,
    id: Option<Uuid>,
) -> RepositoryResult<(String, Value)> {
    Ok(match address_by_id(conn, id).await? {
        Some(a) => (a.to_string(), address_parts(&a)),
        None => (String::new(), Value::Null),
    })
}

/// The seller (the company's own profile and bank details), as printed.
pub async fn seller_copy(
    conn: &mut PgConnection,
    settings: &InvoicingSettings,
) -> RepositoryResult<Value> {
    #[derive(FromRow)]
    struct Owner {
        name: String,
        vat_number: Option<String>,
        email: String,
        phone_number: Option<String>,
        website: Option<String>,
        billing_address: Option<Uuid>,
        registration_number: Option<String>,
    }
    let owner = sqlx::query_as::<_, Owner>(
        "SELECT name, vat_number, email, phone_number, website, billing_address,
             registration_number
         FROM owner_profile ORDER BY id LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    let (address, parts) =
        address_text(conn, owner.as_ref().and_then(|o| o.billing_address)).await?;
    let mut copy = json!({
        "name": owner.as_ref().map(|o| o.name.clone()).unwrap_or_default(),
        "vat_number": owner.as_ref().and_then(|o| o.vat_number.clone()),
        "email": owner.as_ref().map(|o| o.email.clone()),
        "phone_number": owner.as_ref().and_then(|o| o.phone_number.clone()),
        "website": owner.as_ref().and_then(|o| o.website.clone()),
        "address": address,
        "address_parts": parts,
        "iban": settings.iban,
        "bic": settings.bic,
    });
    // Only when there is one, so the copies of companies without (Belgium)
    // stay as they were.
    if let Some(number) = owner.and_then(|o| o.registration_number) {
        copy["registration_number"] = json!(number);
    }
    Ok(copy)
}

/// The customer, as printed.
pub async fn customer_copy(
    conn: &mut PgConnection,
    customer: &CustomerFacts,
    language: &str,
) -> RepositoryResult<Value> {
    let (address, parts) = address_text(conn, customer.billing_address).await?;
    let mut copy = json!({
        "id": customer.id,
        "name": customer.name,
        "customer_type": customer.customer_type,
        "contact_name": customer.contact_name,
        "vat_number": customer.vat_number,
        "email": customer.email,
        "language": language,
        "address": address,
        "address_parts": parts,
    });
    if let Some(number) = &customer.registration_number {
        copy["registration_number"] = json!(number);
    }
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn line() -> SalesLineHelper {
        SalesLineHelper {
            description: "Service".into(),
            quantity: "1".into(),
            unit_price: "100".into(),
            tax_id: Uuid::now_v7().to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn test_parse_document() {
        let customer = Uuid::now_v7().to_string();
        let lines = vec![line()];
        let parsed = parse_document(RawHeader {
            id: &None,
            customer_id: &customer,
            date: ("invoice_date", "2027-01-15"),
            second_date: ("due_date", ""),
            language: "fr",
            notes: "",
            lines: &lines,
        })
        .unwrap();
        assert_eq!(parsed.second_date, None);
        assert_eq!(parsed.language.as_deref(), Some("fr"));
        assert_eq!(parsed.lines.len(), 1);
    }

    #[test]
    fn test_parse_document_errors_use_the_api_names() {
        let lines = vec![SalesLineHelper::default()];
        let error = parse_document(RawHeader {
            id: &None,
            customer_id: "",
            date: ("quote_date", "2027-02-01"),
            second_date: ("valid_until", "2027-01-01"),
            language: "",
            notes: "",
            lines: &lines,
        })
        .unwrap_err();
        let fields = error.0.as_object().unwrap();
        assert!(fields.contains_key("customer_id"));
        assert_eq!(fields["valid_until"], SECOND_DATE_BEFORE);
        assert!(fields.contains_key("line_errors"));
    }

    #[test]
    fn test_totals_too_large_for_the_database() {
        let customer = Uuid::now_v7().to_string();
        let big = SalesLineHelper {
            quantity: "4000000000".into(),
            unit_price: "1000".into(),
            ..line()
        };
        let lines = vec![big.clone(), big];
        let error = parse_document(RawHeader {
            id: &None,
            customer_id: &customer,
            date: ("invoice_date", "2027-01-15"),
            second_date: ("due_date", ""),
            language: "",
            notes: "",
            lines: &lines,
        })
        .unwrap_err();
        assert_eq!(error.0["lines"], TOO_LARGE);
    }
}
