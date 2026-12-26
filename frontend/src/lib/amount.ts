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

import { currentLocale } from "@/i18n";

/**
 * Reads an amount typed by the user, with a comma or a dot as decimal
 * separator ("1234,5", "1.234,50", "1234.50"). Returns the amount in cents,
 * 0 for an empty field, or null when it is not a valid amount.
 */
export function parseAmount(input: string): number | null {
    const compact = input.replace(/\s/g, "");
    if (compact === "") {
        return 0;
    }
    const lastComma = compact.lastIndexOf(",");
    const lastDot = compact.lastIndexOf(".");
    const decimalSeparator = lastComma > lastDot ? "," : ".";
    const groupSeparator = decimalSeparator === "," ? "." : ",";
    const normalized = compact
        .split(groupSeparator)
        .join("")
        .replace(decimalSeparator, ".");
    if (!/^\d+(\.\d{1,2})?$/.test(normalized)) {
        return null;
    }
    const [units, decimals = ""] = normalized.split(".");
    return Number(units) * 100 + Number(decimals.padEnd(2, "0"));
}

/** Cents as the API expects them: "1234.50". */
export function centsToApi(cents: number): string {
    const sign = cents < 0 ? "-" : "";
    const absolute = Math.abs(cents);
    const units = Math.floor(absolute / 100);
    const decimals = String(absolute % 100).padStart(2, "0");
    return `${sign}${units}.${decimals}`;
}

/** An API amount ("1234.50") in cents. */
export function apiToCents(value: string | null | undefined): number {
    if (!value) {
        return 0;
    }
    const parsed = parseAmount(value.replace("-", ""));
    const cents = parsed ?? 0;
    return value.trim().startsWith("-") ? -cents : cents;
}

/** An amount for display in the interface language, with two decimals. */
export function formatAmount(
    value: string | number | null | undefined,
): string {
    const cents = typeof value === "number" ? value : apiToCents(value);
    return new Intl.NumberFormat(currentLocale(), {
        minimumFractionDigits: 2,
        maximumFractionDigits: 2,
    }).format(cents / 100);
}

/** An amount in an input field: no thousands separators, two decimals. */
export function formatAmountInput(cents: number): string {
    if (cents === 0) {
        return "";
    }
    return new Intl.NumberFormat(currentLocale(), {
        minimumFractionDigits: 2,
        maximumFractionDigits: 2,
        useGrouping: false,
    }).format(cents / 100);
}

/**
 * An amount with its currency code, in the interface language and with the
 * decimals of the currency (docs/currency.md): "1.234,50 USD" in Dutch,
 * "USD 1,234.50" in English. A code that is not a currency shows after the
 * amount.
 */
export function formatMoney(
    value: string | number | null | undefined,
    currency: string,
    decimals = 2,
): string {
    const amount = typeof value === "number" ? value : Number(value ?? 0) || 0;
    try {
        return new Intl.NumberFormat(currentLocale(), {
            style: "currency",
            currency,
            currencyDisplay: "code",
            minimumFractionDigits: decimals,
            maximumFractionDigits: decimals,
        }).format(amount);
    } catch {
        const plain = new Intl.NumberFormat(currentLocale(), {
            minimumFractionDigits: decimals,
            maximumFractionDigits: decimals,
        }).format(amount);
        return `${plain} ${currency}`;
    }
}

/** The name of a currency in the interface language ("US-dollar"). */
export function currencyName(code: string): string {
    try {
        return (
            new Intl.DisplayNames(currentLocale(), { type: "currency" }).of(
                code,
            ) ?? code
        );
    } catch {
        return code;
    }
}

/**
 * A rate as "1 EUR = 1,0842 USD": units of the document currency for one
 * unit of the company currency, without trailing zeros.
 */
export function formatRate(
    rate: string | null | undefined,
    company: string,
    currency: string,
): string {
    const value = Number(rate ?? 0) || 0;
    const shown = new Intl.NumberFormat(currentLocale(), {
        minimumFractionDigits: 0,
        maximumFractionDigits: 12,
    }).format(value);
    return `1 ${company} = ${shown} ${currency}`;
}
