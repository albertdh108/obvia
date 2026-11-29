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

import { afterEach, describe, expect, it } from "vitest";
import {
    preferredCountry,
    preferredCurrency,
    rememberCountry,
    rememberCurrency,
} from "@/lib/defaults";

describe("defaults for new records", () => {
    afterEach(() => localStorage.clear());

    it("start in Hungary with forint", () => {
        expect(preferredCountry()).toBe("HU");
        expect(preferredCurrency()).toBe("HUF");
    });

    it("follow the last country and currency chosen", () => {
        rememberCountry("BE");
        rememberCurrency("EUR");
        expect(preferredCountry()).toBe("BE");
        expect(preferredCurrency()).toBe("EUR");
    });

    it("ignore values that are not codes", () => {
        rememberCountry("");
        rememberCurrency("euro");
        expect(preferredCountry()).toBe("HU");
        expect(preferredCurrency()).toBe("HUF");
    });
});
