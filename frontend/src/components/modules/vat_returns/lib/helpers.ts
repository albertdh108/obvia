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
import { centsToApi, parseAmount } from "@/lib/amount";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { PURCHASE_ROUTE } from "@/components/modules/purchases/lib/route";
import { DOCUMENT_ROUTE } from "@/components/modules/sales/document_helpers";
import type { GridLine } from "./schemas";

/** Saves a downloaded file under `name`. */
export function saveBlob(blob: Blob, name: string) {
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = name;
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

/** A local date as YYYY-MM-DD. */
export function isoDate(date: Date): string {
    const y = date.getFullYear();
    const m = String(date.getMonth() + 1).padStart(2, "0");
    const d = String(date.getDate()).padStart(2, "0");
    return `${y}-${m}-${d}`;
}

/** The first and last day of the quarter before the one of `today`. */
export function previousQuarter(today: Date): [string, string] {
    const quarter = Math.floor(today.getMonth() / 3);
    const start = new Date(today.getFullYear(), quarter * 3 - 3, 1);
    const end = new Date(today.getFullYear(), quarter * 3, 0);
    return [isoDate(start), isoDate(end)];
}

/** "1/1/2027 - 31/3/2027" in the dates of the language. */
export function periodLabel(start: string, end: string): string {
    return `${formatDate(start)} - ${formatDate(end)}`;
}

/** A typed amount as the API reads it; "" stays "", a wrong one goes as typed. */
export function manualToApi(input: string): string {
    if (input.trim() === "") return "";
    const negative = input.trim().startsWith("-");
    const cents = parseAmount(input.trim().replace(/^-/, ""));
    if (cents === null) return input.trim();
    return centsToApi(negative ? -cents : cents);
}

/** The page of the document behind a line, null when there is none. */
export function documentLink(line: GridLine): string | null {
    if (!line.document_id) return null;
    switch (line.document_kind) {
        case "invoice":
        case "credit_note":
            return `${DOCUMENT_ROUTE.invoice}/reszletek/${line.document_id}`;
        case "purchase_invoice":
        case "purchase_credit_note":
            return `${PURCHASE_ROUTE}/reszletek/${line.document_id}`;
        default:
            return null;
    }
}

/** The text of a form label in the interface language, else Dutch. */
export function pickText(texts: Record<string, string>, language: string) {
    const primary = language.split("-")[0] ?? "";
    return texts[primary] ?? texts["nl"] ?? Object.values(texts)[0] ?? "";
}

/** A whole-euro amount as the language writes it ("1.050" in Dutch); empty
 * stays empty. */
export function wholeEuros(value: string | null | undefined): string {
    if (value == null || value === "") return "";
    const number = Number(value);
    if (!Number.isFinite(number)) return value;
    return new Intl.NumberFormat(currentLocale(), {
        maximumFractionDigits: 0,
    }).format(number);
}
