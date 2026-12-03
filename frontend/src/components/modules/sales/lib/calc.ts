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

// Live preview of the amounts of a quote or invoice, with the rules of
// docs/invoicing.md. The server calculates the real amounts; this preview
// uses the same rules so the user sees the result while typing. All money is
// kept in exact integers (BigInt), never in floating point.

export type DiscountType = "none" | "percent" | "amount";

const QUANTITY_DECIMALS = 3;
const PRICE_DECIMALS = 4;
const RATE_DECIMALS = 2;

/**
 * Reads a decimal number typed by the user ("12,5", "1.234,50", "12.5") with
 * at most `decimals` decimals. Returns it scaled by 10^decimals, 0 for an
 * empty field, or null when it is not a valid non-negative number.
 */
export function parseDecimal(input: string, decimals: number): bigint | null {
    const compact = input.replace(/\s/g, "");
    if (compact === "") return 0n;
    const lastComma = compact.lastIndexOf(",");
    const lastDot = compact.lastIndexOf(".");
    const decimalSeparator = lastComma > lastDot ? "," : ".";
    const groupSeparator = decimalSeparator === "," ? "." : ",";
    const normalized = compact
        .split(groupSeparator)
        .join("")
        .replace(decimalSeparator, ".");
    const pattern = new RegExp(`^\\d{1,15}(\\.\\d{1,${decimals}})?$`);
    if (!pattern.test(normalized)) return null;
    const [units, fraction = ""] = normalized.split(".");
    return BigInt(units + fraction.padEnd(decimals, "0"));
}

/** A scaled number as the API expects it: "12.5" (dot, no trailing zeros). */
export function scaledToApi(value: bigint, decimals: number): string {
    const text = value.toString().padStart(decimals + 1, "0");
    const units = text.slice(0, text.length - decimals);
    const fraction = text.slice(text.length - decimals).replace(/0+$/, "");
    return fraction === "" ? units : `${units}.${fraction}`;
}

/** A user-typed decimal as the API expects it; the text itself when invalid. */
export function decimalToApi(input: string, decimals: number): string {
    const parsed = parseDecimal(input, decimals);
    return parsed === null ? input : scaledToApi(parsed, decimals);
}

export const quantityToApi = (input: string) =>
    decimalToApi(input, QUANTITY_DECIMALS);
export const priceToApi = (input: string) =>
    decimalToApi(input, PRICE_DECIMALS);

/** Divides and rounds half away from zero. */
function divideRounded(numerator: bigint, denominator: bigint): bigint {
    const negative = numerator < 0n !== denominator < 0n;
    const n = numerator < 0n ? -numerator : numerator;
    const d = denominator < 0n ? -denominator : denominator;
    const result = (n * 2n + d) / (2n * d);
    return negative ? -result : result;
}

export interface CalcLine {
    quantity: string;
    unit_price: string;
    discount_type: DiscountType;
    discount_value: string;
    tax_id: string;
}

export interface CalcTax {
    id: string;
    /** "21.00", or null when no rate applies (exempt, reverse charge, ...). */
    rate: string | null;
}

export interface LineResult {
    /** Net amount in cents, or null when an input is invalid. */
    net: bigint | null;
    /** Net plus VAT in cents (for private customers), or null. */
    incl: bigint | null;
    /** Unit price plus VAT in ten-thousandths (for display), or null. */
    unitPriceIncl: bigint | null;
    /**
     * An amount discount plus VAT in ten-thousandths (for display), so that
     * unit price, discount and amount incl. VAT add up; null for a percentage
     * or no discount.
     */
    discountIncl: bigint | null;
}

export interface VatLine {
    tax_id: string;
    rate: string | null;
    base: bigint;
    vat: bigint;
}

export interface CalcResult {
    lines: LineResult[];
    vat: VatLine[];
    totalNet: bigint;
    totalVat: bigint;
    total: bigint;
    /** False when a line has an invalid number or a negative net. */
    valid: boolean;
}

/** A VAT rate in hundredths of a percent (21.00 % → 2100), 0 when none. */
function rateOf(tax: CalcTax | undefined): bigint {
    if (!tax || tax.rate === null) return 0n;
    return parseDecimal(tax.rate, RATE_DECIMALS) ?? 0n;
}

/**
 * The net of one line in cents: quantity × unit price minus the discount,
 * rounded half away from zero. Null when an input is invalid or the net
 * would be negative.
 */
export function lineNet(line: CalcLine): bigint | null {
    const quantity = parseDecimal(line.quantity, QUANTITY_DECIMALS);
    const price = parseDecimal(line.unit_price, PRICE_DECIMALS);
    if (quantity === null || price === null) return null;
    // gross in 10^-7 (3 + 4 decimals); cents are 10^-2, so divide by 10^5
    const gross = quantity * price;
    if (line.discount_type === "percent") {
        // percent in 10^-4; 100 % is 10^6
        const percent = parseDecimal(line.discount_value, PRICE_DECIMALS);
        if (percent === null || percent > 1_000_000n) return null;
        return divideRounded(
            gross * (1_000_000n - percent),
            1_000_000n * 100_000n,
        );
    }
    let discount = 0n;
    if (line.discount_type === "amount") {
        // amount in 10^-4 → 10^-7
        const amount = parseDecimal(line.discount_value, PRICE_DECIMALS);
        if (amount === null) return null;
        discount = amount * 1000n;
    }
    const net = gross - discount;
    if (net < 0n) return null;
    return divideRounded(net, 100_000n);
}

/** Calculates lines, VAT per rate and totals. */
export function calculate(lines: CalcLine[], taxes: CalcTax[]): CalcResult {
    const taxById = new Map(taxes.map((tax) => [tax.id, tax]));
    const bases = new Map<string, bigint>();
    let valid = true;
    const lineResults = lines.map((line): LineResult => {
        const net = lineNet(line);
        if (net === null) {
            valid = false;
            return {
                net: null,
                incl: null,
                unitPriceIncl: null,
                discountIncl: null,
            };
        }
        if (line.tax_id !== "") {
            bases.set(line.tax_id, (bases.get(line.tax_id) ?? 0n) + net);
        }
        const rate = rateOf(taxById.get(line.tax_id));
        const price = parseDecimal(line.unit_price, PRICE_DECIMALS) ?? 0n;
        return {
            net,
            incl: divideRounded(net * (10000n + rate), 10000n),
            unitPriceIncl: divideRounded(price * (10000n + rate), 10000n),
            discountIncl:
                line.discount_type === "amount"
                    ? divideRounded(
                          (parseDecimal(line.discount_value, PRICE_DECIMALS) ??
                              0n) *
                              (10000n + rate),
                          10000n,
                      )
                    : null,
        };
    });
    const vat: VatLine[] = [...bases.entries()].map(([taxId, base]) => {
        const tax = taxById.get(taxId);
        return {
            tax_id: taxId,
            rate: tax?.rate ?? null,
            base,
            vat: divideRounded(base * rateOf(tax), 10000n),
        };
    });
    const totalNet = lineResults.reduce(
        (sum, line) => sum + (line.net ?? 0n),
        0n,
    );
    const totalVat = vat.reduce((sum, line) => sum + line.vat, 0n);
    return {
        lines: lineResults,
        vat,
        totalNet,
        totalVat,
        total: totalNet + totalVat,
        valid,
    };
}

/**
 * A price or amount in ten-thousandths plus VAT at `rate` ("21"), rounded to
 * cents like the server does for display (result still in ten-thousandths).
 */
export function inclVatCents(value: bigint, rate: string | null): bigint {
    const rateValue = rate ? (parseDecimal(rate, RATE_DECIMALS) ?? 0n) : 0n;
    return divideRounded(value * (10000n + rateValue), 1_000_000n) * 100n;
}

/** Cents as a number, for the amount formatter. */
export function centsNumber(value: bigint | null): number {
    return value === null ? 0 : Number(value);
}

/** A price in ten-thousandths for display, e.g. "12,3456" or "12,50". */
export function formatPrice(value: bigint, locale: string): string {
    const units = value / 10000n;
    const fraction = value % 10000n;
    const decimals = fraction % 100n === 0n ? 2 : 4;
    return new Intl.NumberFormat(locale, {
        minimumFractionDigits: decimals,
        maximumFractionDigits: decimals,
    }).format(Number(units) + Number(fraction) / 10000);
}
