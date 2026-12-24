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
import { createApiThunk } from "@/lib/api/api_thunk";
import { apiRequest, type FileAnswer } from "@/lib/api/request";
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";

/** Customers (receivable) or suppliers (payable). */
export type Side = "receivable" | "payable";

const BASE = "/api/partner_reports";

export const agedItemSchema = z.looseObject({
    kind: z.string(),
    id: z.string().nullish(),
    number: z.string(),
    date: z.string(),
    due_date: z.string(),
    days: z.number(),
    bucket: z.number(),
    amount: z.string(),
    unexplained: z.boolean(),
});

export const agedPartnerSchema = z.looseObject({
    customer_id: z.string().nullish(),
    name: z.string(),
    buckets: z.array(z.string()),
    total: z.string(),
    items: z.array(agedItemSchema),
});

export const agedReportSchema = z.looseObject({
    side: z.enum(["receivable", "payable"]),
    as_of: z.string(),
    partners: z.array(agedPartnerSchema),
    buckets: z.array(z.string()),
    total: z.string(),
    ledger_total: z.string(),
    other_total: z.string(),
    unexplained: z.number(),
});

export const ledgerLineSchema = z.looseObject({
    entry_id: z.string(),
    display_number: z.string(),
    date: z.string(),
    account_code: z.string(),
    description: z.string(),
    debit: z.string(),
    credit: z.string(),
    balance: z.string(),
});

export const ledgerPartnerSchema = z.looseObject({
    customer_id: z.string().nullish(),
    name: z.string(),
    opening: z.string(),
    debit: z.string(),
    credit: z.string(),
    closing: z.string(),
    lines: z.array(ledgerLineSchema),
});

export const partnerLedgerSchema = z.looseObject({
    side: z.enum(["receivable", "payable"]),
    date_from: z.string(),
    date_to: z.string(),
    partners: z.array(ledgerPartnerSchema),
    opening: z.string(),
    debit: z.string(),
    credit: z.string(),
    closing: z.string(),
});

export const isAgedResponse = schemaGuard(
    successResponseSchema(agedReportSchema),
);
export const isLedgerResponse = schemaGuard(
    successResponseSchema(partnerLedgerSchema),
);

export type AgedItem = z.infer<typeof agedItemSchema>;
export type AgedPartner = z.infer<typeof agedPartnerSchema>;
export type AgedReport = z.infer<typeof agedReportSchema>;
export type LedgerPartner = z.infer<typeof ledgerPartnerSchema>;
export type PartnerLedger = z.infer<typeof partnerLedgerSchema>;

const isFileAnswer = (value: unknown): value is FileAnswer =>
    typeof value === "object" &&
    value !== null &&
    (value as FileAnswer).blob instanceof Blob;

export interface AgedQuery {
    side: Side;
    as_of: string;
    partner_id?: string;
}

export interface LedgerQuery {
    side: Side;
    date_from: string;
    date_to: string;
    partner_id?: string;
}

/** The query string of a report, without empty values. */
export function reportQuery(query: AgedQuery | LedgerQuery): string {
    const params = new URLSearchParams();
    for (const [key, value] of Object.entries(query)) {
        if (typeof value === "string" && value !== "") params.set(key, value);
    }
    return params.toString();
}

export const aged = createApiThunk(
    "partner_reports/aged",
    (args: AgedQuery, token, signal) =>
        apiRequest(`${BASE}/aged?${reportQuery(args)}`, {
            token,
            signal,
            guard: isAgedResponse,
        }),
);

export const partnerLedger = createApiThunk(
    "partner_reports/partner_ledger",
    (args: LedgerQuery, token, signal) =>
        apiRequest(`${BASE}/partner_ledger?${reportQuery(args)}`, {
            token,
            signal,
            guard: isLedgerResponse,
        }),
);

/** A CSV or PDF of a report. */
export const reportFile = createApiThunk(
    "partner_reports/file",
    (
        args: {
            report: "aged" | "partner_ledger";
            format: "csv" | "pdf";
            query: AgedQuery | LedgerQuery;
        },
        token,
        signal,
    ) =>
        apiRequest(
            `${BASE}/${args.report}/${args.format}?${reportQuery(args.query)}`,
            {
                token,
                signal,
                file: true,
                guard: isFileAnswer,
            },
        ),
);

/** Whether the aged balance equals the receivable (payable) accounts. */
export function sameTotals(report: AgedReport): boolean {
    return Number(report.total) === Number(report.ledger_total);
}
