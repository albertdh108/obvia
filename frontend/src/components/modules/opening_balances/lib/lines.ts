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
import type { OpeningLine } from "./schemas";

/** A line of the opening balance as typed on the screen. */
export interface LineForm {
    key: string;
    account_id: string;
    account_code: string;
    contact_id: string;
    debit: string;
    credit: string;
    document_number: string;
    document_date: string;
    due_date: string;
    payment_reference: string;
}

let counter = 0;
const nextKey = () => `line-${++counter}`;

export function emptyLine(): LineForm {
    return {
        key: nextKey(),
        account_id: "",
        account_code: "",
        contact_id: "",
        debit: "",
        credit: "",
        document_number: "",
        document_date: "",
        due_date: "",
        payment_reference: "",
    };
}

export function toLineForm(line: OpeningLine): LineForm {
    return {
        key: nextKey(),
        account_id: line.account_id ?? "",
        account_code: line.account_code ?? "",
        contact_id: line.contact_id ?? "",
        debit: formatAmountInput(apiToCents(line.debit)),
        credit: formatAmountInput(apiToCents(line.credit)),
        document_number: line.document_number ?? "",
        document_date: line.document_date ?? "",
        due_date: line.due_date ?? "",
        payment_reference: line.payment_reference ?? "",
    };
}

/** The account code at the start of a select-list title ("400 Klanten"). */
export function codeOfTitle(title: string): string {
    return title.trim().split(/\s+/)[0] ?? "";
}

export interface Totals {
    debit: number;
    credit: number;
    /** Debit minus credit, in cents. */
    difference: number;
}

export function totals(lines: LineForm[]): Totals {
    let debit = 0;
    let credit = 0;
    for (const line of lines) {
        debit += parseAmount(line.debit) ?? 0;
        credit += parseAmount(line.credit) ?? 0;
    }
    return { debit, credit, difference: debit - credit };
}

/** Lines with nothing filled in are left out. */
export function isBlank(line: LineForm): boolean {
    return (
        line.account_id === "" &&
        line.account_code === "" &&
        line.debit.trim() === "" &&
        line.credit.trim() === "" &&
        line.document_number.trim() === ""
    );
}

/** Accounts of the balance sheet (classes 0 to 5): an opening balance has no others. */
export function isBalanceSheetCode(code: string): boolean {
    return /^[0-5]/.test(code);
}

/** Receivables and payables (40, 41, 44, 45): the accounts of open items. */
export function isReceivableOrPayable(code: string): boolean {
    return /^(40|41|44|45)/.test(code);
}

/** What is wrong with a line before it is sent, as translation keys. */
export function lineProblems(line: LineForm): string[] {
    const problems: string[] = [];
    if (line.account_id === "" && line.account_code === "")
        problems.push("opening_balance.problem_account");
    const debit = parseAmount(line.debit);
    const credit = parseAmount(line.credit);
    if (debit === null || credit === null)
        problems.push("opening_balance.problem_amount");
    else if ((debit === 0) === (credit === 0))
        problems.push("opening_balance.problem_debit_or_credit");
    const code = line.account_code.trim();
    if (code !== "" && !isBalanceSheetCode(code))
        problems.push("opening_balance.problem_balance_sheet");
    if (
        code !== "" &&
        line.document_number.trim() !== "" &&
        !isReceivableOrPayable(code)
    )
        problems.push("opening_balance.problem_document_account");
    return problems;
}

/** The lines as the server reads them: everything as text. */
export function linesToApi(lines: LineForm[]) {
    return lines
        .filter((line) => !isBlank(line))
        .map((line) => ({
            account_id: line.account_id,
            account_code: line.account_code,
            contact_id: line.contact_id,
            debit: centsToApi(parseAmount(line.debit) ?? 0),
            credit: centsToApi(parseAmount(line.credit) ?? 0),
            document_number: line.document_number.trim(),
            document_date: line.document_date,
            due_date: line.due_date,
            payment_reference: line.payment_reference.trim(),
        }));
}
