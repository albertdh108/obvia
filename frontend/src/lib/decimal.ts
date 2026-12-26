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

/**
 * Exact decimal numbers as text (backlog 9): prices, rates and quantities of
 * the forms are kept as the digits the user typed and sent to the server as
 * text, never through a binary float (`parseFloat` rounded 0.1 * 3 to
 * 0.30000000000000004 and long numbers to 17 digits). The arithmetic is on
 * `bigint`, as `sales/lib/calc.ts` does for the documents.
 */

interface Parts {
    negative: boolean;
    digits: bigint;
    scale: number;
}

/**
 * A decimal typed by a user, in the API form ("-1234.5"): spaces (thousands
 * separators) dropped, a comma or a dot as decimal separator, an optional
 * sign. `.5` is `0.5` and `5.` is `5`. With both a dot and a comma, the
 * last one is the decimal separator and the other a thousands separator
 * between groups of three digits ("1.234,56" and "1,234.56" are 1234.56).
 * Returns null for anything else (exponents, `Infinity`, letters, the same
 * separator twice, "1.23,4") and for an empty text: never a wrong value.
 */
export function parseDecimal(value: string | null | undefined): string | null {
    if (value == null) {
        return null;
    }
    let compact = value.replace(/\s/g, "");
    const lastDot = compact.lastIndexOf(".");
    const lastComma = compact.lastIndexOf(",");
    if (lastDot >= 0 && lastComma >= 0) {
        const thousands = lastDot < lastComma ? "." : ",";
        const at = Math.max(lastDot, lastComma);
        const integer = compact.slice(0, at);
        const groups = /^[+-]?\d{1,3}(?:[.,]\d{3})+$/;
        if (
            !groups.test(integer) ||
            integer.includes(thousands === "." ? "," : ".")
        ) {
            return null;
        }
        compact = `${integer.split(thousands).join("")}.${compact.slice(at + 1)}`;
    } else {
        compact = compact.replace(/,/g, ".");
    }
    const match = /^([+-]?)(\d*)(?:\.(\d*))?$/.exec(compact);
    if (!match) {
        return null;
    }
    const [, sign, integer, decimals = ""] = match;
    if (integer === "" && decimals === "") {
        return null;
    }
    const units = integer.replace(/^0+(?=\d)/, "") || "0";
    const text = decimals === "" ? units : `${units}.${decimals}`;
    return sign === "-" ? `-${text}` : text;
}

function parts(text: string): Parts {
    const negative = text.startsWith("-");
    const [integer, decimals = ""] = text.replace("-", "").split(".");
    return {
        negative,
        digits: BigInt(`${integer}${decimals}` || "0"),
        scale: decimals.length,
    };
}

function fromParts({ negative, digits, scale }: Parts): string {
    const padded = digits.toString().padStart(scale + 1, "0");
    const integer = padded.slice(0, padded.length - scale);
    const decimals = padded.slice(padded.length - scale);
    const text = scale > 0 ? `${integer}.${decimals}` : integer;
    return negative && digits !== 0n ? `-${text}` : text;
}

/** `text` (API form) rounded to `places` decimals, half away from zero. */
export function roundDecimal(text: string, places: number): string {
    const p = parts(text);
    if (p.scale <= places) {
        return fromParts({
            ...p,
            digits: p.digits * 10n ** BigInt(places - p.scale),
            scale: places,
        });
    }
    const divisor = 10n ** BigInt(p.scale - places);
    const rounded = (p.digits + divisor / 2n) / divisor;
    return fromParts({ negative: p.negative, digits: rounded, scale: places });
}

/** The exact product of two decimals (API form). */
export function multiplyDecimals(a: string, b: string): string {
    const x = parts(a);
    const y = parts(b);
    return fromParts({
        negative: x.negative !== y.negative,
        digits: x.digits * y.digits,
        scale: x.scale + y.scale,
    });
}

/** The absolute value of a decimal (API form). */
export function absDecimal(text: string): string {
    return text.replace("-", "");
}

/** Whether a decimal (API form) is zero. */
export function isZeroDecimal(text: string): boolean {
    return parts(text).digits === 0n;
}

/** A decimal without trailing zeros: "12.50" is "12.5", "3.00" is "3". */
export function plainDecimal(text: string): string {
    const trimmed = text.includes(".")
        ? text.replace(/0+$/, "").replace(/\.$/, "")
        : text;
    return trimmed === "-0" ? "0" : trimmed;
}

/**
 * A quantity as the stock screens show it: its absolute value without
 * trailing zeros, or null when it is zero or not a number ("N/A").
 */
export function displayQuantity(
    value: string | null | undefined,
): string | null {
    const text = parseDecimal(value);
    if (text === null || isZeroDecimal(text)) {
        return null;
    }
    return plainDecimal(absDecimal(text));
}
