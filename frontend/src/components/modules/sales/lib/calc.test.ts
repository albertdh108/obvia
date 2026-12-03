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
    calculate,
    type CalcLine,
    inclVatCents,
    lineNet,
    parseDecimal,
    priceToApi,
    quantityToApi,
    scaledToApi,
} from "./calc";

const line = (overrides: Partial<CalcLine>): CalcLine => ({
    quantity: "1",
    unit_price: "0",
    discount_type: "none",
    discount_value: "",
    tax_id: "t21",
    ...overrides,
});

const taxes = [
    { id: "t21", rate: "21.00" },
    { id: "t6", rate: "6.00" },
    { id: "k", rate: null },
];

describe("parseDecimal", () => {
    it("reads comma and dot as decimal separator", () => {
        expect(parseDecimal("12,5", 2)).toBe(1250n);
        expect(parseDecimal("1.234,56", 2)).toBe(123456n);
        expect(parseDecimal("12.3456", 4)).toBe(123456n);
        expect(parseDecimal("", 3)).toBe(0n);
    });

    it("refuses too many decimals, signs and text", () => {
        expect(parseDecimal("1,23456", 4)).toBeNull();
        expect(parseDecimal("-1", 2)).toBeNull();
        expect(parseDecimal("1e5", 2)).toBeNull();
    });

    it("writes numbers for the API with a dot", () => {
        expect(scaledToApi(125000n, 4)).toBe("12.5");
        expect(scaledToApi(5n, 3)).toBe("0.005");
        expect(quantityToApi("2,5")).toBe("2.5");
        expect(priceToApi("10")).toBe("10");
    });
});

describe("lineNet", () => {
    it("multiplies quantity and price and rounds to cents", () => {
        expect(lineNet(line({ quantity: "3", unit_price: "0,3333" }))).toBe(
            100n,
        );
        expect(lineNet(line({ quantity: "1", unit_price: "0,005" }))).toBe(1n);
    });

    it("applies a percentage discount", () => {
        expect(
            lineNet(
                line({
                    quantity: "2",
                    unit_price: "50",
                    discount_type: "percent",
                    discount_value: "10",
                }),
            ),
        ).toBe(9000n);
    });

    it("applies an amount discount on the whole line", () => {
        expect(
            lineNet(
                line({
                    quantity: "2",
                    unit_price: "50",
                    discount_type: "amount",
                    discount_value: "15,5",
                }),
            ),
        ).toBe(8450n);
    });

    it("refuses a discount above the line or above 100 %", () => {
        expect(
            lineNet(
                line({
                    unit_price: "10",
                    discount_type: "amount",
                    discount_value: "11",
                }),
            ),
        ).toBeNull();
        expect(
            lineNet(
                line({
                    unit_price: "10",
                    discount_type: "percent",
                    discount_value: "101",
                }),
            ),
        ).toBeNull();
    });
});

describe("calculate", () => {
    it("calculates VAT per rate on the sum of the nets", () => {
        const result = calculate(
            [
                line({ unit_price: "0,05" }),
                line({ unit_price: "0,05" }),
                line({ unit_price: "100", tax_id: "t6" }),
                line({ unit_price: "50", tax_id: "k" }),
            ],
            taxes,
        );
        // 0.10 × 21 % = 0.021 → 0.02 (per rate, not 2 × 0.01)
        expect(result.vat).toEqual([
            { tax_id: "t21", rate: "21.00", base: 10n, vat: 2n },
            { tax_id: "t6", rate: "6.00", base: 10000n, vat: 600n },
            { tax_id: "k", rate: null, base: 5000n, vat: 0n },
        ]);
        expect(result.totalNet).toBe(15010n);
        expect(result.totalVat).toBe(602n);
        expect(result.total).toBe(15612n);
        expect(result.valid).toBe(true);
    });

    it("shows prices including VAT for private customers", () => {
        const result = calculate(
            [line({ quantity: "2", unit_price: "10" })],
            taxes,
        );
        expect(result.lines[0].incl).toBe(2420n);
        expect(result.lines[0].unitPriceIncl).toBe(121000n);
    });

    it("marks invalid lines", () => {
        const result = calculate([line({ quantity: "x" })], taxes);
        expect(result.valid).toBe(false);
        expect(result.lines[0].net).toBeNull();
    });
});

describe("amounts incl. VAT", () => {
    it("shows an amount discount incl. VAT, not a percentage", () => {
        const result = calculate(
            [
                line({
                    quantity: "2",
                    unit_price: "100",
                    discount_type: "amount",
                    discount_value: "10",
                }),
                line({
                    quantity: "2",
                    unit_price: "100",
                    discount_type: "percent",
                    discount_value: "10",
                }),
            ],
            taxes,
        );
        // 2 × 121 − 12.10 = 229.90 = (200 − 10) × 1.21
        expect(result.lines[0]).toMatchObject({
            unitPriceIncl: 1210000n,
            discountIncl: 121000n,
            incl: 22990n,
        });
        expect(result.lines[1].discountIncl).toBeNull();
    });

    it("rounds a price incl. VAT to cents like the server", () => {
        // 9.9999 × 1.21 = 12.099879 → 12.10
        expect(inclVatCents(99999n, "21")).toBe(121000n);
        expect(inclVatCents(99999n, null)).toBe(100000n);
    });
});
