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
import { formatVatNumber } from "@/lib/vat_number";

describe("formatVatNumber", () => {
    it("writes Belgian numbers with spaces and dots", () => {
        expect(formatVatNumber("BE0123456749")).toBe("BE 0123.456.749");
    });

    it("leaves other numbers as they are", () => {
        expect(formatVatNumber("NL123456789B01")).toBe("NL123456789B01");
        expect(formatVatNumber(null)).toBe("");
    });
});
