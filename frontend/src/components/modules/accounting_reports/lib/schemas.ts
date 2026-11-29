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

import { z } from "zod";
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";
import { apiToCents } from "@/lib/amount";

export const trialBalanceRowSchema = z.looseObject({
    account_id: z.string(),
    account_code: z.string(),
    account_name: z.string(),
    debit: z.string(),
    credit: z.string(),
    balance_debit: z.string(),
    balance_credit: z.string(),
});

// The rows come as a list, or inside an object next to the totals.
export const trialBalanceResponseSchema = successResponseSchema(
    z.union([
        z.array(trialBalanceRowSchema),
        z.looseObject({ rows: z.array(trialBalanceRowSchema) }),
    ]),
);

export const generalLedgerLineSchema = z.looseObject({
    entry_id: z.string(),
    display_number: z.string().nullish(),
    entry_date: z.string(),
    description: z.string(),
    debit: z.string(),
    credit: z.string(),
    running_balance: z.string(),
});

export const generalLedgerResponseSchema = successResponseSchema(
    z.union([
        z.array(generalLedgerLineSchema),
        z.looseObject({
            lines: z.array(generalLedgerLineSchema),
            opening_balance: z.string().nullish(),
            closing_balance: z.string().nullish(),
        }),
    ]),
);

export const isTrialBalanceResponse = schemaGuard(trialBalanceResponseSchema);
export const isGeneralLedgerResponse = schemaGuard(generalLedgerResponseSchema);

export type TrialBalanceRow = z.infer<typeof trialBalanceRowSchema>;
export type GeneralLedgerLine = z.infer<typeof generalLedgerLineSchema>;
type TrialBalanceData = z.infer<typeof trialBalanceResponseSchema>["data"];
type GeneralLedgerData = z.infer<typeof generalLedgerResponseSchema>["data"];

export interface TrialBalance {
    rows: TrialBalanceRow[];
    /** Totals in cents, computed from the rows. */
    totals: {
        debit: number;
        credit: number;
        balance_debit: number;
        balance_credit: number;
    };
}

export function toTrialBalance(data: TrialBalanceData): TrialBalance {
    const rows = Array.isArray(data) ? data : data.rows;
    const sum = (
        field: "debit" | "credit" | "balance_debit" | "balance_credit",
    ) => rows.reduce((total, row) => total + apiToCents(row[field]), 0);
    return {
        rows,
        totals: {
            debit: sum("debit"),
            credit: sum("credit"),
            balance_debit: sum("balance_debit"),
            balance_credit: sum("balance_credit"),
        },
    };
}

export interface GeneralLedger {
    lines: GeneralLedgerLine[];
    /** In cents; the opening balance is 0 when the server does not send it. */
    opening: number;
    closing: number;
    debit: number;
    credit: number;
}

export function toGeneralLedger(data: GeneralLedgerData): GeneralLedger {
    const lines = Array.isArray(data) ? data : data.lines;
    const opening = Array.isArray(data) ? 0 : apiToCents(data.opening_balance);
    const debit = lines.reduce(
        (total, line) => total + apiToCents(line.debit),
        0,
    );
    const credit = lines.reduce(
        (total, line) => total + apiToCents(line.credit),
        0,
    );
    const last = lines[lines.length - 1];
    const closing =
        !Array.isArray(data) && data.closing_balance
            ? apiToCents(data.closing_balance)
            : last
              ? apiToCents(last.running_balance)
              : opening;
    return { lines, opening, closing, debit, credit };
}
