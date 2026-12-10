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
    ALLOCATION_FIELDS,
    allocationToApi,
    blockingChecks,
    carryForward,
    counterAccount,
    emptyAllocation,
    invalidFields,
} from "./allocation";

describe("allocation of the result", () => {
    it("carries forward what is left after additions and withdrawals", () => {
        const form = {
            ...emptyAllocation(),
            legal_reserve: "100",
            dividend: "250,50",
            reserves_withdrawal: "50",
        };
        // 1000 - 100 - 250.50 + 50 = 699.50
        expect(carryForward("1000.00", form)).toBe(69950);
        // A loss stays negative when nothing covers it.
        expect(carryForward("-300.00", emptyAllocation())).toBe(-30000);
        expect(
            carryForward("-300.00", {
                ...emptyAllocation(),
                partners_contribution: "300",
            }),
        ).toBe(0);
    });

    it("sends every amount as text and refuses invalid ones", () => {
        const form = { ...emptyAllocation(), dividend: "1.234,5" };
        const api = allocationToApi(form);
        expect(Object.keys(api)).toEqual([...ALLOCATION_FIELDS]);
        expect(api.dividend).toBe("1234.50");
        expect(api.legal_reserve).toBe("0.00");
        expect(invalidFields(form)).toEqual([]);
        expect(
            invalidFields({ ...form, directors: "-5", employees: "abc" }),
        ).toEqual(["directors", "employees"]);
    });

    it("takes the counter account from the settings", () => {
        const accounts = {
            dividend: { id: "a1", code: "471", name: "Dividenden" },
            contribution: { id: "a2", code: "110", name: "Inbreng" },
            other_reserves: null,
        };
        expect(counterAccount("dividend", accounts)).toBe("471");
        expect(counterAccount("contribution_addition", accounts)).toBe("110");
        expect(counterAccount("contribution_withdrawal", accounts)).toBe("110");
        expect(counterAccount("other_reserves", accounts)).toBeNull();
        expect(counterAccount("dividend", null)).toBeNull();
    });

    it("only errors block the closing", () => {
        const checks = [
            { code: "next_missing", level: "error", message: "x" },
            { code: "vat_returns_open", level: "warning", message: "y" },
        ];
        expect(blockingChecks(checks).map((check) => check.code)).toEqual([
            "next_missing",
        ]);
    });
});
