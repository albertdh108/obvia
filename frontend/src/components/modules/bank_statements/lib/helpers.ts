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

import type { TFunction } from "i18next";
import { apiToCents } from "@/lib/amount";
import type { PaymentStatus, StatementLine } from "./schemas";

/** The name of a payment status in the interface language. */
export function paymentStatusLabel(
    t: TFunction,
    status: PaymentStatus,
): string {
    switch (status) {
        case "open":
            return t("bank.status_open");
        case "partial":
            return t("bank.status_partial");
        case "paid":
            return t("bank.status_paid");
    }
}

/** The number of a statement as shown: journal/year/sequence. */
export function statementNumber(
    t: TFunction,
    statement: {
        display_number?: string | null;
        journal_code?: string | null;
        year?: number | null;
        sequence?: number | null;
    },
): string {
    if (statement.display_number) return statement.display_number;
    if (statement.journal_code && statement.year && statement.sequence)
        return `${statement.journal_code}/${statement.year}/${String(statement.sequence).padStart(3, "0")}`;
    return t("bank.statement");
}

/**
 * A structured reference as printed: an RF creditor reference (ISO 11649)
 * in groups of four, a Belgian one as +++123/4567/89012+++.
 */
export function formatStructuredReference(value: string): string {
    if (value.toUpperCase().startsWith("RF"))
        return (value.replace(/\s/g, "").match(/.{1,4}/g) ?? [value]).join(" ");
    const digits = value.replace(/\D/g, "");
    if (digits.length !== 12) return value;
    return `+++${digits.slice(0, 3)}/${digits.slice(3, 7)}/${digits.slice(7)}+++`;
}

/** The part of a line that is not matched yet, in cents (sign of the line). */
export function lineRest(line: StatementLine): number {
    if (line.open_amount !== null && line.open_amount !== undefined)
        return apiToCents(line.open_amount);
    const allocated = (line.allocations ?? []).reduce(
        (sum, allocation) => sum + apiToCents(allocation.amount),
        0,
    );
    return apiToCents(line.amount) - allocated;
}
