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
    apiToCents,
    centsToApi,
    currencyName,
    formatAmount,
    formatAmountInput,
    formatMoney,
    formatRate,
    parseAmount,
} from "@/lib/amount";

describe("amounts", () => {
    afterEach(async () => {
        await i18n.changeLanguage(DEFAULT_LANGUAGE);
    });

    it("read a comma or a dot as decimal separator", () => {
        expect(parseAmount("121")).toBe(12100);
        expect(parseAmount("121,5")).toBe(12150);
        expect(parseAmount("121.50")).toBe(12150);
        expect(parseAmount("1.234,56")).toBe(123456);
        expect(parseAmount("1,234.56")).toBe(123456);
        expect(parseAmount(" 0,01 ")).toBe(1);
        expect(parseAmount("")).toBe(0);
    });

    it("reject what is not an amount", () => {
        expect(parseAmount("abc")).toBeNull();
        expect(parseAmount("1,234")).toBeNull();
        expect(parseAmount("1.2.3")).toBeNull();
        expect(parseAmount("12,345")).toBeNull();
        expect(parseAmount("-5")).toBeNull();
    });

    it("convert between cents and the API format", () => {
        expect(centsToApi(12150)).toBe("121.50");
        expect(centsToApi(5)).toBe("0.05");
        expect(centsToApi(-100)).toBe("-1.00");
        expect(apiToCents("121.50")).toBe(12150);
        expect(apiToCents("-1.00")).toBe(-100);
        expect(apiToCents(null)).toBe(0);
    });

    it("show amounts in the interface language", async () => {
        await i18n.changeLanguage("nl");
        expect(formatAmount("1234.5")).toBe("1.234,50");
        expect(formatAmountInput(123450)).toBe("1234,50");
        expect(formatAmountInput(0)).toBe("");
        await i18n.changeLanguage("en");
        expect(formatAmount(123450)).toBe("1,234.50");
    });

    it("show an amount with the decimals of its currency", async () => {
        const plain = (text: string) => text.replace(/\s/g, " ");
        await i18n.changeLanguage("nl");
        expect(plain(formatMoney("1234.5", "USD"))).toBe("USD 1.234,50");
        expect(plain(formatMoney("1234", "JPY", 0))).toBe("JPY 1.234");
        expect(plain(formatMoney("1.2345", "KWD", 3))).toBe("KWD 1,235");
        expect(plain(formatMoney("10", "XYZ1"))).toBe("10,00 XYZ1");
        await i18n.changeLanguage("en");
        expect(plain(formatMoney(-5, "GBP"))).toBe("-GBP 5.00");
    });

    it("show a rate for one unit of the company currency", async () => {
        const plain = (text: string) => text.replace(/\s/g, " ");
        await i18n.changeLanguage("nl");
        expect(plain(formatRate("1.084200000000000000", "EUR", "USD"))).toBe(
            "1 EUR = 1,0842 USD",
        );
        await i18n.changeLanguage("en");
        expect(currencyName("USD")).toBe("US Dollar");
        expect(currencyName("not a code")).toBe("not a code");
    });
});
