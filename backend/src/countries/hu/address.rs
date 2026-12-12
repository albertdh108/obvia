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

//! The Hungarian address line, as upstream Obvia writes it:
//! "HU1132 Budapest, Váci út 1111. A épület, B lépcsőház, 1. emelet, 2. ajtó",
//! or with a PO box ("PF. 123") or a land registry number ("HRSZ.: 123").

use crate::common::i18n::tr_format;

/// The parts after the place.
pub struct Parts<'a> {
    pub mailbox: &'a Option<String>,
    pub topographic_number: &'a Option<String>,
    pub name_of_public_space: &'a Option<String>,
    pub type_of_public_space: &'a Option<String>,
    pub house_number: &'a Option<String>,
    pub building: &'a Option<String>,
    pub stairway: &'a Option<String>,
    pub floor: &'a Option<String>,
    pub door: &'a Option<String>,
}

/// The address line: `place` ("HU1132 Budapest") and the parts.
pub fn line(place: &str, p: &Parts) -> String {
    let mut address = format!("{place},");

    if let Some(mailbox) = p.mailbox {
        address += &format!(" {}", tr_format("PF. {0}", mailbox));
        return address;
    }

    if let Some(topographic_number) = p.topographic_number {
        address += &format!(" {}", tr_format("HRSZ.: {0}", topographic_number));
        return address;
    }

    if let Some(name_of_public_space) = p.name_of_public_space {
        address += &format!(" {name_of_public_space}");
    }

    if let Some(type_of_public_space) = p.type_of_public_space {
        address += &format!(" {type_of_public_space}");
    }

    if let Some(house_number) = p.house_number {
        address += &format!(" {house_number}.");
    }

    let (stairway, floor, door) = (p.stairway, p.floor, p.door);

    if let Some(building) = p.building {
        if stairway.is_none() && floor.is_none() && door.is_none() {
            address += &format!(" {}", tr_format("{0} épület", building));
        } else {
            address += &format!(" {},", tr_format("{0} épület", building));
        }
    }

    if let Some(stairway) = stairway {
        if floor.is_none() && door.is_none() {
            address += &format!(" {}", tr_format("{0} lépcsőház", stairway));
        } else {
            address += &format!(" {},", tr_format("{0} lépcsőház", stairway));
        }
    }

    if let Some(floor) = floor {
        if door.is_none() {
            address += &format!(" {}", tr_format("{0}. emelet", floor));
        } else {
            address += &format!(" {},", tr_format("{0}. emelet", floor));
        }
    }

    if let Some(door) = door {
        address += &format!(" {}", tr_format("{0}. ajtó", door));
    }

    address
}
