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
    emptyPurchaseLine,
    purchaseLineFromInvoice,
    reverseChargeByDefault,
    toPurchaseInputLines,
} from "./lines";

describe("purchase lines", () => {
    it("sends the filled-in lines with numbers as text", () => {
        const line = {
            ...emptyPurchaseLine("tax-21", "acc-61"),
            description: "Huur",
            quantity: "2",
            unit_price: "1.250,50",
            deductible_percent: "50",
        };
        expect(
            toPurchaseInputLines([line, emptyPurchaseLine("tax-21")]),
        ).toEqual([
            {
                description: "Huur",
                quantity: "2",
                unit_price: "1250.5",
                tax_id: "tax-21",
                deductible_percent: "50",
                expense_account_id: "acc-61",
                purchase_order_line_id: null,
            },
        ]);
    });

    it("keeps the purchase order line when a bill is saved again", () => {
        const stored = {
            id: "line-1",
            line_no: 1,
            description: "Bouten",
            quantity: "5.000",
            unit_price: "12.0000",
            tax_id: "tax-21",
            vat_rate: "21.00",
            tax_label: "21 %",
            deductible_percent: "100.00",
            expense_account_id: "acc-604",
            expense_account: "604 Aankopen",
            net: "60.00",
            purchase_order_line_id: "po-line-1",
        };
        const [line] = toPurchaseInputLines([purchaseLineFromInvoice(stored)]);
        expect(line.purchase_order_line_id).toBe("po-line-1");
        expect(
            purchaseLineFromInvoice({ ...stored, purchase_order_line_id: null })
                .purchase_order_line_id,
        ).toBeNull();
    });

    it("takes 100 % deductible when the percentage is left empty", () => {
        const line = {
            ...emptyPurchaseLine("tax-21", "acc-61"),
            description: "Papier",
            unit_price: "10",
            deductible_percent: " ",
        };
        expect(toPurchaseInputLines([line])[0].deductible_percent).toBe("100");
    });

    it("proposes reverse charge for a supplier in another EU country", () => {
        const members = ["BE", "DE", "HU", "NL"];
        expect(reverseChargeByDefault("NL", "BE", members)).toBe(true);
        expect(reverseChargeByDefault("de", "BE", members)).toBe(true);
        expect(reverseChargeByDefault("BE", "BE", members)).toBe(false);
        expect(reverseChargeByDefault("US", "BE", members)).toBe(false);
        expect(reverseChargeByDefault(null, "BE", members)).toBe(false);
        // From the company's country; Belgium while it is unknown.
        expect(reverseChargeByDefault("BE", "HU", members)).toBe(true);
        expect(reverseChargeByDefault("HU", "HU", members)).toBe(false);
        expect(reverseChargeByDefault("BE", null, members)).toBe(false);
        // Without the list from the server: no default.
        expect(reverseChargeByDefault("NL", "BE", [])).toBe(false);
    });
});
