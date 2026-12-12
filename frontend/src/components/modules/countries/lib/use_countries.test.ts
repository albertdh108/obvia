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

import { describe, expect, it } from "vitest";
import {
    addressFormatForForm,
    BUILT_IN_INTERNATIONAL_FORMAT,
} from "./use_countries";

// That it equals countries/address.json is checked by the backend tests
// (countries::address); the frontend image has no access to that file.
describe("the built-in international address format", () => {
    it("serves the form while the formats are not loaded", () => {
        expect(addressFormatForForm(null, "HU")).toBe(
            BUILT_IN_INTERNATIONAL_FORMAT,
        );
    });
});
