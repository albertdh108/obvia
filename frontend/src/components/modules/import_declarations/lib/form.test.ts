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
import { amountToApi, defaultBase, looksDeductedTwice } from "./form";

describe("import declaration form", () => {
    // Art. 34 WBTW: customs value plus duties plus transport to the first
    // destination in the EU.
    it("adds customs value, duties and other costs to the base", () => {
        expect(
            defaultBase({
                customs_value: "1000,00",
                duties: "45,50",
                other_costs: "120",
            }),
        ).toBe(116550);
        expect(
            defaultBase({ customs_value: "", duties: "", other_costs: "" }),
        ).toBe(0);
        expect(
            defaultBase({ customs_value: "abc", duties: "", other_costs: "" }),
        ).toBe(null);
    });

    it("sends amounts as the API reads them", () => {
        expect(amountToApi("1.234,5")).toBe("1234.50");
        expect(amountToApi("")).toBe("");
        expect(amountToApi(" 12x ")).toBe("12x");
    });

    // The forwarder re-invoices the import VAT: deducted twice.
    it("warns when the invoice deducts the declaration's VAT again", () => {
        expect(looksDeductedTwice(["254.10"], ["254.10", null])).toBe(true);
        expect(looksDeductedTwice(["254.10"], ["21.00"])).toBe(false);
        expect(looksDeductedTwice(["0.00"], ["0.00"])).toBe(false);
        expect(looksDeductedTwice([], ["254.10"])).toBe(false);
    });
});
