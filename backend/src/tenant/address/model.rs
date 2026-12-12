/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

use crate::common::CommonBuilderError;
use crate::common::TEST_TIME;
use crate::common::i18n::tr_format;
use chrono::{DateTime, Utc};
use derive_builder::Builder;
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use std::fmt::Display;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, Builder)]
#[builder(build_fn(error = "CommonBuilderError"))]
pub struct Address {
    pub id: Uuid,
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub address_type: String,
    pub country_code: String,
    pub postal_code: String,
    pub settlement: String,
    pub mailbox: Option<String>,
    pub topographic_number: Option<String>,
    pub name_of_public_space: Option<String>,
    pub type_of_public_space: Option<String>,
    pub house_number: Option<String>,
    pub building: Option<String>,
    pub stairway: Option<String>,
    pub floor: Option<String>,
    pub door: Option<String>,
    pub created_by_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

/// Whether the address format of the country writes the street first
/// ("Kerkstraat 20 bus 3, BE-3400 Landen"); otherwise the Hungarian layout
/// of the HU pack.
fn street_first(country_code: &str) -> bool {
    crate::countries::address::format_for(country_code).line_style
        == crate::countries::address::LineStyle::StreetFirst
}

/// The house number with the addition of the country's format (held in
/// `building`, the only column a street-first format may name for it).
pub fn with_addition(
    country_code: &str,
    house_number: &Option<String>,
    building: &Option<String>,
) -> Option<String> {
    let format = crate::countries::address::format_for(country_code);
    if format.house_number_addition.is_none() {
        return house_number.clone();
    }
    format.house_number_with_addition(house_number.as_deref(), |column| match column {
        "building" => building.clone(),
        _ => None,
    })
}

fn international_address(
    country_code: &str,
    postal_code: &str,
    settlement: &str,
    street: &Option<String>,
    house_number: &Option<String>,
    door: &Option<String>,
) -> String {
    let mut line = [street.as_deref(), house_number.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(door) = door {
        line.push(' ');
        line.push_str(&tr_format("bus {0}", door));
    }
    let place = format!("{country_code}-{postal_code} {settlement}");
    if line.is_empty() {
        place
    } else {
        format!("{line}, {place}")
    }
}

impl Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let country_code = &self.country_code;
        let postal_code = &self.postal_code;
        let settlement = &self.settlement;
        let mailbox = &self.mailbox;
        let topographic_number = &self.topographic_number;
        let name_of_public_space = &self.name_of_public_space;
        let type_of_public_space = &self.type_of_public_space;
        let house_number = &self.house_number;
        let building = &self.building;
        let stairway = &self.stairway;
        let floor = &self.floor;
        let door = &self.door;

        if street_first(country_code) {
            let house_number = with_addition(country_code, house_number, building);
            return write!(
                f,
                "{}",
                international_address(
                    country_code,
                    postal_code,
                    settlement,
                    name_of_public_space,
                    &house_number,
                    door,
                )
            );
        }

        write!(
            f,
            "{}",
            crate::countries::hu::address::line(
                &format!("{country_code}{postal_code} {settlement}"),
                &crate::countries::hu::address::Parts {
                    mailbox,
                    topographic_number,
                    name_of_public_space,
                    type_of_public_space,
                    house_number,
                    building,
                    stairway,
                    floor,
                    door,
                },
            )
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow, Builder, utoipa::ToSchema)]
#[builder(build_fn(error = "CommonBuilderError"))]
pub struct AddressResolved {
    pub id: Uuid,
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub address_type: String,
    pub country_code: String,
    pub country: String,
    pub postal_code: String,
    pub settlement: String,
    pub mailbox: Option<String>,
    pub topographic_number: Option<String>,
    pub name_of_public_space: Option<String>,
    pub type_of_public_space: Option<String>,
    pub house_number: Option<String>,
    pub building: Option<String>,
    pub stairway: Option<String>,
    pub floor: Option<String>,
    pub door: Option<String>,
    pub created_by_id: Uuid,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Display for AddressResolved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let country_code = &self.country_code;
        let country = &self.country;
        let postal_code = &self.postal_code;
        let settlement = &self.settlement;
        let mailbox = &self.mailbox;
        let topographic_number = &self.topographic_number;
        let name_of_public_space = &self.name_of_public_space;
        let type_of_public_space = &self.type_of_public_space;
        let house_number = &self.house_number;
        let building = &self.building;
        let stairway = &self.stairway;
        let floor = &self.floor;
        let door = &self.door;

        if street_first(country_code) {
            let house_number = with_addition(country_code, house_number, building);
            return write!(
                f,
                "{}",
                international_address(
                    country_code,
                    postal_code,
                    settlement,
                    name_of_public_space,
                    &house_number,
                    door,
                )
            );
        }

        write!(
            f,
            "{}",
            crate::countries::hu::address::line(
                &format!("{country} {country_code}{postal_code} {settlement}"),
                &crate::countries::hu::address::Parts {
                    mailbox,
                    topographic_number,
                    name_of_public_space,
                    type_of_public_space,
                    house_number,
                    building,
                    stairway,
                    floor,
                    door,
                },
            )
        )
    }
}

pub fn test_address_resolved_builder() -> AddressResolvedBuilder {
    let mut builder = AddressResolvedBuilder::default();
    builder
        .id(Uuid::now_v7())
        .address_type("billing".to_string())
        .country_code(crate::countries::hu::sample::COUNTRY.to_string())
        .country(crate::countries::hu::sample::COUNTRY_NAME.to_string())
        .postal_code("1132".to_string())
        .settlement("Budapest".to_string())
        .mailbox(None)
        .topographic_number(None)
        .name_of_public_space(Some("Váci".to_string()))
        .type_of_public_space(Some("út".to_string()))
        .house_number(Some("1111".to_string()))
        .building(Some("A".to_string()))
        .stairway(Some("B".to_string()))
        .floor(Some("1".to_string()))
        .door(Some("2".to_string()))
        .created_by_id(Uuid::now_v7())
        .created_by("Test User".to_string())
        .created_at(*TEST_TIME)
        .updated_at(*TEST_TIME)
        .deleted_at(None);

    builder
}

#[cfg(test)]
pub mod tests {

    use super::*;
    use pretty_assertions::assert_eq;

    fn belgian_address(door: Option<&str>) -> Address {
        AddressBuilder::default()
            .id(Uuid::now_v7())
            .address_type("full_address".to_string())
            .country_code("BE".to_string())
            .postal_code("3400".to_string())
            .settlement("Landen".to_string())
            .mailbox(None)
            .topographic_number(None)
            .name_of_public_space(Some("Kerkstraat".to_string()))
            .type_of_public_space(None)
            .house_number(Some("20".to_string()))
            .building(None)
            .stairway(None)
            .floor(None)
            .door(door.map(str::to_string))
            .created_by_id(Uuid::now_v7())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .deleted_at(None)
            .build()
            .unwrap()
    }

    #[test]
    fn test_international_address_display() {
        assert_eq!(
            "Kerkstraat 20 bus 3, BE-3400 Landen",
            belgian_address(Some("3")).to_string()
        );
        assert_eq!(
            "Kerkstraat 20, BE-3400 Landen",
            belgian_address(None).to_string()
        );
    }

    #[tokio::test]
    async fn test_international_address_display_follows_the_language() {
        let text = crate::common::i18n::scope(crate::common::i18n::Lang::Fr, async {
            belgian_address(Some("3")).to_string()
        })
        .await;
        assert_eq!("Kerkstraat 20 boîte 3, BE-3400 Landen", text);
    }

    #[test]
    fn test_full_address_display() {
        let expected = "HU1132 Budapest, Váci út 1111. A épület, B lépcsőház, 1. emelet, 2. ajtó";
        let mut address_builder = AddressBuilder::default();
        let address = address_builder
            .id(Uuid::now_v7())
            .address_type("billing".to_string())
            .country_code("HU".to_string())
            .postal_code("1132".to_string())
            .settlement("Budapest".to_string())
            .mailbox(None)
            .topographic_number(None)
            .name_of_public_space(Some("Váci".to_string()))
            .type_of_public_space(Some("út".to_string()))
            .house_number(Some("1111".to_string()))
            .building(Some("A".to_string()))
            .stairway(Some("B".to_string()))
            .floor(Some("1".to_string()))
            .door(Some("2".to_string()))
            .created_by_id(Uuid::now_v7())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .deleted_at(None)
            .build()
            .unwrap();

        assert_eq!(expected, address.to_string())
    }

    #[test]
    fn test_mailbox_address_display() {
        let expected = "HU1132 Budapest, PF. 123";
        let mut address_builder = AddressBuilder::default();
        let address = address_builder
            .id(Uuid::now_v7())
            .address_type("billing".to_string())
            .country_code("HU".to_string())
            .postal_code("1132".to_string())
            .settlement("Budapest".to_string())
            .mailbox(Some("123".to_string()))
            .topographic_number(None)
            .name_of_public_space(None)
            .type_of_public_space(None)
            .house_number(None)
            .building(None)
            .stairway(None)
            .floor(None)
            .door(None)
            .created_by_id(Uuid::now_v7())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .deleted_at(None)
            .build()
            .unwrap();

        assert_eq!(expected, address.to_string())
    }

    #[test]
    fn test_topographic_number_address_display() {
        let expected = "HU1132 Budapest, HRSZ.: 123";
        let mut address_builder = AddressBuilder::default();
        let address = address_builder
            .id(Uuid::now_v7())
            .address_type("billing".to_string())
            .country_code("HU".to_string())
            .postal_code("1132".to_string())
            .settlement("Budapest".to_string())
            .mailbox(None)
            .topographic_number(Some("123".to_string()))
            .name_of_public_space(None)
            .type_of_public_space(None)
            .house_number(None)
            .building(None)
            .stairway(None)
            .floor(None)
            .door(None)
            .created_by_id(Uuid::now_v7())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .deleted_at(None)
            .build()
            .unwrap();

        assert_eq!(expected, address.to_string())
    }

    #[test]
    fn test_full_address_resolved_display() {
        let expected =
            "Magyarország HU1132 Budapest, Váci út 1111. A épület, B lépcsőház, 1. emelet, 2. ajtó";
        let mut address_resolved_builder = AddressResolvedBuilder::default();
        let address_resolved = address_resolved_builder
            .id(Uuid::now_v7())
            .address_type("billing".to_string())
            .country_code("HU".to_string())
            .country("Magyarország".to_string())
            .postal_code("1132".to_string())
            .settlement("Budapest".to_string())
            .mailbox(None)
            .topographic_number(None)
            .name_of_public_space(Some("Váci".to_string()))
            .type_of_public_space(Some("út".to_string()))
            .house_number(Some("1111".to_string()))
            .building(Some("A".to_string()))
            .stairway(Some("B".to_string()))
            .floor(Some("1".to_string()))
            .door(Some("2".to_string()))
            .created_by_id(Uuid::now_v7())
            .created_by("Test User".to_string())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .deleted_at(None)
            .build()
            .unwrap();

        assert_eq!(expected, address_resolved.to_string())
    }

    #[test]
    fn test_mailbox_address_resolved_display() {
        let expected = "Magyarország HU1132 Budapest, PF. 123";
        let mut address_resolved_builder = AddressResolvedBuilder::default();
        let address_resolved = address_resolved_builder
            .id(Uuid::now_v7())
            .address_type("billing".to_string())
            .country_code("HU".to_string())
            .country("Magyarország".to_string())
            .postal_code("1132".to_string())
            .settlement("Budapest".to_string())
            .mailbox(Some("123".to_string()))
            .topographic_number(None)
            .name_of_public_space(None)
            .type_of_public_space(None)
            .house_number(None)
            .building(None)
            .stairway(None)
            .floor(None)
            .door(None)
            .created_by_id(Uuid::now_v7())
            .created_by("Test User".to_string())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .deleted_at(None)
            .build()
            .unwrap();

        assert_eq!(expected, address_resolved.to_string())
    }

    #[test]
    fn test_topographic_number_address_resolved_display() {
        let expected = "Magyarország HU1132 Budapest, HRSZ.: 123";
        let mut address_resolved_builder = AddressResolvedBuilder::default();
        let address_resolved = address_resolved_builder
            .id(Uuid::now_v7())
            .address_type("billing".to_string())
            .country_code("HU".to_string())
            .country("Magyarország".to_string())
            .postal_code("1132".to_string())
            .settlement("Budapest".to_string())
            .mailbox(None)
            .topographic_number(Some("123".to_string()))
            .name_of_public_space(None)
            .type_of_public_space(None)
            .house_number(None)
            .building(None)
            .stairway(None)
            .floor(None)
            .door(None)
            .created_by_id(Uuid::now_v7())
            .created_by("Test User".to_string())
            .created_at(*TEST_TIME)
            .updated_at(*TEST_TIME)
            .deleted_at(None)
            .build()
            .unwrap();

        assert_eq!(expected, address_resolved.to_string())
    }
}
