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
    absDecimal,
    displayQuantity,
    isZeroDecimal,
    multiplyDecimals,
    parseDecimal,
    plainDecimal,
    roundDecimal,
} from "@/lib/decimal";

// Backlog 9: amounts, prices, rates and quantities never pass through a
// binary float in the screens. The check is on the source, as the one
// against hard-coded texts.
const sources = import.meta.glob<string>(
    ["/src/**/*.{ts,tsx}", "!/src/**/*.test.{ts,tsx}"],
    { query: "?raw", import: "default", eager: true },
);

function withoutComments(source: string): string {
    return source.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");
}

describe("decimals", () => {
    it("are never read with parseFloat", () => {
        const found = Object.entries(sources).flatMap(([file, source]) =>
            withoutComments(source)
                .split("\n")
                .filter((line) => /\bparseFloat\s*\(/.test(line))
                .map((line) => `${file}: ${line.trim()}`),
        );
        expect(Object.keys(sources).length).toBeGreaterThan(100);
        expect(found).toEqual([]);
    });

    it("are read exactly as typed", () => {
        expect(parseDecimal("1 234,56")).toBe("1234.56");
        expect(parseDecimal("-0,5")).toBe("-0.5");
        expect(parseDecimal(".5")).toBe("0.5");
        expect(parseDecimal("5.")).toBe("5");
        expect(parseDecimal("+007")).toBe("7");
        // Belgian and English thousands separators.
        expect(parseDecimal("1.234,56")).toBe("1234.56");
        expect(parseDecimal("1.234.567,5")).toBe("1234567.5");
        expect(parseDecimal("1,234.56")).toBe("1234.56");
        expect(parseDecimal("-12.345,00")).toBe("-12345.00");
        expect(parseDecimal("12345678901234567890.123456789")).toBe(
            "12345678901234567890.123456789",
        );
        for (const wrong of [
            "",
            " ",
            "abc",
            "12abc",
            "1e5",
            "Infinity",
            "NaN",
            "1.2.3",
            "1,2,3",
            "1.23,4",
            "1234.567,8",
            "1.234,5,6",
            "1,234,5.6",
            "-",
            ".",
        ]) {
            expect(parseDecimal(wrong)).toBeNull();
        }
        expect(parseDecimal(null)).toBeNull();
    });

    it("round half away from zero on the digits", () => {
        expect(roundDecimal("1.005", 2)).toBe("1.01");
        expect(roundDecimal("-1.005", 2)).toBe("-1.01");
        expect(roundDecimal("1234.5678", 0)).toBe("1235");
        expect(roundDecimal("1.5", 3)).toBe("1.500");
        expect(roundDecimal("-0.004", 2)).toBe("0.00");
    });

    it("multiply exactly", () => {
        expect(multiplyDecimals("3", "0.1")).toBe("0.3");
        expect(multiplyDecimals("0.1", "0.2")).toBe("0.02");
        expect(multiplyDecimals("-2.5", "4")).toBe("-10.0");
        expect(multiplyDecimals("12345678.91", "1000.01")).toBe(
            "12345802366.7891",
        );
    });

    it("show quantities as before, without floats", () => {
        expect(displayQuantity("-12.50")).toBe("12.5");
        expect(displayQuantity("3.00")).toBe("3");
        expect(displayQuantity("0.00")).toBeNull();
        expect(displayQuantity("x")).toBeNull();
        expect(plainDecimal("10")).toBe("10");
        expect(absDecimal("-1")).toBe("1");
        expect(isZeroDecimal("-0.000")).toBe(true);
    });
});
