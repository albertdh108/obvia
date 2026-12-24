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

//! The country packs of the build (ADR 0017). The CI runs these tests in
//! the reduced builds too, where packs are left out.

use obvia::countries::{is_legacy, left_out_reason, pack, pack_left_out, pack_of};
use pretty_assertions::assert_eq;

/// A derived country whose pack was left out of the build gets no country
/// rules, never the legacy (Belgian) ones; without the Belgian pack nobody
/// gets the legacy pack. The startup warning names those companies.
#[test]
fn a_pack_left_out_of_the_build_gives_no_country_rules() {
    for (country, built) in [("BE", cfg!(feature = "be")), ("HU", cfg!(feature = "hu"))] {
        assert_eq!(pack(country).country() == country, built, "{country}");
        assert_eq!(pack_left_out(country), !built, "{country}");
        for confirmed in [false, true] {
            let p = pack_of(Some(country), confirmed);
            if built {
                assert_eq!(p.country(), country);
                assert_eq!(left_out_reason(Some(country), confirmed), None);
            } else {
                assert!(!is_legacy(p) && p.country().is_empty(), "{country}");
                assert!(left_out_reason(Some(country), confirmed).is_some());
            }
        }
    }
    // No pack anywhere: the legacy pack while only derived, if the build
    // has it.
    assert!(!pack_left_out("NL"));
    let be = cfg!(feature = "be");
    assert_eq!(is_legacy(pack_of(Some("NL"), false)), be);
    assert_eq!(is_legacy(pack_of(None, false)), be);
    assert!(!is_legacy(pack_of(Some("NL"), true)));
    assert_eq!(left_out_reason(Some("NL"), false).is_some(), !be);
    assert_eq!(left_out_reason(None, false).is_some(), !be);
    assert_eq!(left_out_reason(Some("NL"), true), None);
}
