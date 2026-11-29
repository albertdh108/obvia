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

import {
    apiToCents,
    centsToApi,
    formatAmountInput,
    parseAmount,
} from "@/lib/amount";
import type { EntryLine, EntryLineInput } from "./schemas";

/** One line of the entry form, as the user types it. */
export interface LineForm {
    key: string;
    account_id: string;
    description: string;
    debit: string;
    credit: string;
    customer_id: string;
}

let nextKey = 0;

export function emptyLine(): LineForm {
    nextKey += 1;
    return {
        key: `line-${nextKey}`,
        account_id: "",
        description: "",
        debit: "",
        credit: "",
        customer_id: "",
    };
}

/** A saved line in the form, amounts written in the interface language. */
export function lineFromEntry(line: EntryLine): LineForm {
    return {
        ...emptyLine(),
        account_id: line.account_id,
        description: line.description,
        debit: formatAmountInput(apiToCents(line.debit)),
        credit: formatAmountInput(apiToCents(line.credit)),
        customer_id: line.customer_id ?? "",
    };
}

/** A line the user has not touched is left out when saving. */
export function isBlank(line: LineForm): boolean {
    return (
        line.account_id === "" &&
        line.description.trim() === "" &&
        line.debit.trim() === "" &&
        line.credit.trim() === ""
    );
}

export interface Totals {
    /** Debit total in cents (invalid amounts count as 0). */
    debit: number;
    /** Credit total in cents. */
    credit: number;
    /** Debit minus credit, in cents. */
    difference: number;
    /** Some amount on a line cannot be read. */
    hasInvalidAmount: boolean;
    /** Debit equals credit and the total is not zero. */
    balanced: boolean;
    /** The entry can be posted: balanced, at least two complete lines, no invalid amounts. */
    canPost: boolean;
}

function isComplete(line: LineForm): boolean {
    const debit = parseAmount(line.debit) ?? 0;
    const credit = parseAmount(line.credit) ?? 0;
    return line.account_id !== "" && debit > 0 !== credit > 0;
}

export function computeTotals(lines: LineForm[]): Totals {
    let debit = 0;
    let credit = 0;
    let hasInvalidAmount = false;
    for (const line of lines) {
        const lineDebit = parseAmount(line.debit);
        const lineCredit = parseAmount(line.credit);
        if (lineDebit === null || lineCredit === null) {
            hasInvalidAmount = true;
        }
        debit += lineDebit ?? 0;
        credit += lineCredit ?? 0;
    }
    const filled = lines.filter((line) => !isBlank(line));
    const balanced = debit === credit && debit > 0;
    return {
        debit,
        credit,
        difference: debit - credit,
        hasInvalidAmount,
        balanced,
        canPost:
            balanced &&
            !hasInvalidAmount &&
            filled.length >= 2 &&
            filled.every(isComplete),
    };
}

/** The lines as the API expects them; untouched lines are left out. */
export function toInputLines(lines: LineForm[]): EntryLineInput[] {
    return lines
        .filter((line) => !isBlank(line))
        .map((line) => ({
            account_id: line.account_id,
            description: line.description.trim(),
            debit: centsToApi(parseAmount(line.debit) ?? 0),
            credit: centsToApi(parseAmount(line.credit) ?? 0),
            customer_id: line.customer_id === "" ? null : line.customer_id,
        }));
}
