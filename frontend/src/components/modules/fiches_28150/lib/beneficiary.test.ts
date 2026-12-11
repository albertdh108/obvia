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
    checkBeneficiary,
    emptyBeneficiary,
    nationalNumberValid,
} from "./beneficiary";

const withCheck = (base: number, born2000 = false) =>
    `${String(base).padStart(9, "0")}${String(
        97 - ((born2000 ? 2_000_000_000 + base : base) % 97),
    ).padStart(2, "0")}`;

describe("281.50 data", () => {
    it("checks the national register number as the server does", () => {
        const before2000 = withCheck(850730033);
        expect(nationalNumberValid(before2000)).toBe(true);
        expect(
            nationalNumberValid(
                `${before2000.slice(0, 2)}.${before2000.slice(2, 4)}.${before2000.slice(4, 6)}-${before2000.slice(6, 9)}.${before2000.slice(9)}`,
            ),
        ).toBe(true);
        expect(nationalNumberValid(withCheck(30215012, true))).toBe(true);
        expect(nationalNumberValid("12345678901")).toBe(false);
        expect(nationalNumberValid(`${before2000}x`)).toBe(false);
    });

    it("finds the field errors before saving", () => {
        const today = new Date(2026, 11, 11);
        expect(checkBeneficiary(emptyBeneficiary(), today)).toBeNull();
        expect(
            checkBeneficiary(
                {
                    ...emptyBeneficiary(),
                    is_beneficiary: true,
                    national_number: "12345678901",
                    first_name: "x".repeat(51),
                    birth_date: "2030-01-01",
                },
                today,
            ),
        ).toEqual({
            national_number: "fiches_28150.error_national_number",
            first_name: "fiches_28150.error_name_length",
            birth_date: "fiches_28150.error_birth_date",
        });
        // Not flagged: nothing is kept, nothing to check.
        expect(
            checkBeneficiary(
                { ...emptyBeneficiary(), national_number: "1" },
                today,
            ),
        ).toBeNull();
    });
});
