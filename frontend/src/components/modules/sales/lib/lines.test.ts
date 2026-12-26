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
import i18n, { DEFAULT_LANGUAGE } from "@/i18n";
import {
    addDays,
    apiDecimalToInput,
    emptyLine,
    isBlank,
    lineFromDocument,
    toInputLines,
    withoutTrailingZeros,
} from "./lines";

describe("document lines", () => {
    afterEach(async () => {
        await i18n.changeLanguage(DEFAULT_LANGUAGE);
    });

    it("skips blank lines and sends numbers with a dot", () => {
        const filled = {
            ...emptyLine("t21"),
            description: "Filter",
            quantity: "2,5",
            unit_price: "12,30",
            discount_type: "percent" as const,
            discount_value: "10",
        };
        expect(isBlank(emptyLine())).toBe(true);
        expect(toInputLines([emptyLine(), filled])).toEqual([
            {
                product_id: null,
                service_id: null,
                description: "Filter",
                quantity: "2.5",
                unit_price: "12.3",
                discount_type: "percent",
                discount_value: "10",
                tax_id: "t21",
            },
        ]);
    });

    it("sends the product only for product lines", () => {
        const line = {
            ...emptyLine("t21"),
            source: "free" as const,
            product_id: "p1",
            unit_price: "1",
        };
        expect(toInputLines([line])[0].product_id).toBeNull();
        expect(
            toInputLines([{ ...line, source: "product" }])[0].product_id,
        ).toBe("p1");
    });

    // The margin scheme (art. 58 par. 4 WBTW): the purchase price goes
    // along only when typed in.
    it("sends the purchase price of a margin line", () => {
        const line = {
            ...emptyLine("tm"),
            description: "Velg",
            unit_price: "1",
        };
        expect(toInputLines([line])[0]).not.toHaveProperty("purchase_price");
        expect(
            toInputLines([{ ...line, purchase_price: "40,5" }])[0]
                .purchase_price,
        ).toBe("40.5");
    });

    it("shows API numbers in the interface language", async () => {
        await i18n.changeLanguage("nl");
        expect(apiDecimalToInput("12.5000")).toBe("12,5");
        expect(apiDecimalToInput("3.000")).toBe("3");
        const line = lineFromDocument({
            id: "l1",
            line_no: 1,
            product_id: null,
            service_id: "s1",
            description: "Montage",
            quantity: "1.500",
            unit_price: "40.0000",
            discount_type: "amount",
            discount_value: "5.0000",
            tax_id: "t21",
            net: "55.00",
        });
        expect(line.source).toBe("service");
        expect(line.quantity).toBe("1,5");
        expect(line.discount_value).toBe("5");
    });

    it("keeps the order line of an invoice line when saved again", () => {
        const line = lineFromDocument({
            id: "l1",
            line_no: 1,
            product_id: "p1",
            service_id: null,
            description: "Oliefilter",
            quantity: "3",
            unit_price: "10.0000",
            discount_type: "none",
            discount_value: "0",
            tax_id: "t21",
            net: "30.00",
            sales_order_line_id: "ol-1",
        });
        expect(toInputLines([line])[0].sales_order_line_id).toBe("ol-1");
        // A new line has none and sends none.
        const free = {
            ...emptyLine("t21"),
            description: "Extra",
            unit_price: "1",
        };
        expect(toInputLines([free])[0]).not.toHaveProperty(
            "sales_order_line_id",
        );
    });

    it("adds days to a date", () => {
        expect(addDays("2027-01-15", 30)).toBe("2027-02-14");
        expect(addDays("2027-12-20", 30)).toBe("2028-01-19");
    });

    it("shows a stored rate without trailing zeros", () => {
        expect(withoutTrailingZeros("1.084200000000000000")).toBe("1.0842");
        expect(withoutTrailingZeros("100.000")).toBe("100");
        expect(withoutTrailingZeros("100")).toBe("100");
    });
});
