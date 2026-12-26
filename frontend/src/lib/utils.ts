/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

import { parseDecimal, plainDecimal, roundDecimal } from "@/lib/decimal";
import { type ClassValue, clsx } from "clsx";
import { twMerge } from "tailwind-merge";
import { currentLocale } from "@/i18n";

export function cn(...inputs: ClassValue[]) {
    return twMerge(clsx(inputs));
}

/** Formats a date and time in the interface language and the user's time zone. */
export function formatDateLocal(
    dateString: string,
    timeZone: string | undefined,
): string {
    if (!timeZone) {
        return "";
    }
    try {
        const date = new Date(dateString);

        if (isNaN(date.getTime())) {
            return "";
        }

        return date.toLocaleString(currentLocale(), { timeZone });
    } catch (error) {
        console.log(error);
        return "";
    }
}

export function formatDateToYMD(dateString: string): string {
    try {
        const date = new Date(dateString);

        if (isNaN(date.getTime())) {
            return "";
        }

        const year = date.getFullYear();
        const month = String(date.getMonth() + 1).padStart(2, "0");
        const day = String(date.getDate()).padStart(2, "0");

        return `${year}-${month}-${day}`;
    } catch (error) {
        console.log(error);
        return "";
    }
}

export function formatNumber(
    value: string | number,
    options: {
        showThousandSeparator?: boolean;
        decimalPlaces?: number;
        allowEmpty?: boolean;
        preserveIncomplete?: boolean; // New option to preserve incomplete inputs
    } = {},
): string {
    const {
        showThousandSeparator = true,
        decimalPlaces,
        allowEmpty = true,
        preserveIncomplete = false,
    } = options;

    // Handle empty values
    if (value === "" || value == null) {
        return allowEmpty ? "" : "0";
    }

    // Convert to string and clean up
    const stringValue = value.toString().trim();

    if (stringValue === "") {
        return allowEmpty ? "" : "0";
    }

    // If preserveIncomplete is true and value ends with decimal separator, don't format
    if (
        preserveIncomplete &&
        (stringValue.endsWith(",") || stringValue.endsWith("."))
    ) {
        return stringValue.replace(/\./g, ",");
    }

    // Exact: the digits as typed, rounded on the text (backlog 9), never
    // through parseFloat.
    const decimal = parseDecimal(
        typeof value === "number" ? numberToText(value) : stringValue,
    );

    if (decimal === null) {
        return stringValue; // Return original if not a valid number
    }

    // Format the number
    // Without decimal places, as a JavaScript number prints: no trailing
    // zeros ("5678.90" is "5678.9").
    let formatted =
        decimalPlaces !== undefined
            ? roundDecimal(decimal, decimalPlaces)
            : plainDecimal(decimal);

    if (showThousandSeparator) {
        // Split integer and decimal parts
        const [integerPart, decimalPart] = formatted.split(".");

        // Add thousand separators (spaces) to integer part
        const formattedInteger = integerPart.replace(
            /\B(?=(\d{3})+(?!\d))/g,
            " ",
        );

        // Combine with decimal part using comma as decimal separator
        formatted = decimalPart
            ? `${formattedInteger},${decimalPart}`
            : formattedInteger;
    } else {
        // Just replace dot with comma for decimal separator
        formatted = formatted.replace(".", ",");
    }

    return formatted;
}

/** A JavaScript number as plain decimal text, without an exponent. */
function numberToText(value: number): string {
    return Number.isFinite(value)
        ? value.toLocaleString("en-US", {
              useGrouping: false,
              maximumFractionDigits: 20,
          })
        : String(value);
}

export function isValidNumber(value: string): boolean {
    if (!value || value.trim() === "") {
        return true; // Allow empty values
    }

    // Number pattern: optional minus, digits with spaces as thousand separators, optional comma and decimals
    const numberPattern = /^-?(\d{1,3}(\s\d{3})*|\d+)(,\d+)?$/;
    return numberPattern.test(value.trim());
}

export function openPopup(): Window | undefined {
    const w = window.open("", "obviaWindow", "popup");

    if (!w) {
        return;
    }

    try {
        w.opener = null;
    } catch (e) {
        console.log(e);
        w.close();
        return;
    }

    try {
        w.document.title = "Loading…";

        const doc = w.document;
        const body =
            doc.body ??
            doc.getElementsByTagName("body")[0] ??
            doc.createElement("body");

        if (!doc.body) {
            doc.documentElement.appendChild(body);
        }

        body.style.fontFamily = "sans-serif";
        body.style.padding = "16px";
        body.textContent = "Loading…";
    } catch {
        console.log('Going without "Loading..." indicator');
    }
    return w;
}

export function updateWindowWithPdfData(
    handler: Window,
    data: Uint8Array<ArrayBuffer> | null,
) {
    if (data === null) {
        return;
    }
    const blob = new Blob([data], { type: "application/pdf" });
    const url = URL.createObjectURL(blob);

    handler.location.href = url;

    setTimeout(() => URL.revokeObjectURL(url), 60_000);
}
