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
import { calculatePurchase } from "./calc";

const taxes = [{ id: "t21", rate: "21" }];

describe("calculatePurchase", () => {
    it("deducts all VAT at 100 %", () => {
        const result = calculatePurchase(
            [
                {
                    quantity: "2",
                    unit_price: "50",
                    tax_id: "t21",
                    deductible_percent: "100",
                },
            ],
            taxes,
            false,
        );
        expect(result.totalNet).toBe(10000n);
        expect(result.totalVat).toBe(2100n);
        expect(result.totalDeductible).toBe(2100n);
        expect(result.payable).toBe(12100n);
    });

    it("deducts half at 50 %", () => {
        const result = calculatePurchase(
            [
                {
                    quantity: "1",
                    unit_price: "100",
                    tax_id: "t21",
                    deductible_percent: "50",
                },
            ],
            taxes,
            false,
        );
        expect(result.totalDeductible).toBe(1050n);
    });

    it("owes the supplier the net only under reverse charge", () => {
        const result = calculatePurchase(
            [
                {
                    quantity: "1",
                    unit_price: "100",
                    tax_id: "t21",
                    deductible_percent: "100",
                },
            ],
            taxes,
            true,
        );
        expect(result.payable).toBe(10000n);
        expect(result.totalVat).toBe(2100n);
    });
});
