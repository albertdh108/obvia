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
import {
    anySuccessResponseSchema,
    paginatedSuccessResponseSchema,
    schemaGuard,
    successResponseSchema,
} from "@/lib/api/schemas";

const nullableString = z.string().nullish();

export const PAYMENT_STATUSES = ["open", "partial", "paid"] as const;
export type PaymentStatus = (typeof PAYMENT_STATUSES)[number];
export function isPaymentStatus(value: string): value is PaymentStatus {
    return (PAYMENT_STATUSES as readonly string[]).includes(value);
}

export const ALLOCATION_TARGETS = [
    "invoice",
    "purchase_invoice",
    "opening_item",
    "account",
] as const;
export type AllocationTarget = (typeof ALLOCATION_TARGETS)[number];
export function isAllocationTarget(value: string): value is AllocationTarget {
    return (ALLOCATION_TARGETS as readonly string[]).includes(value);
}

/** A bank payment of an invoice or purchase invoice. */
export const paymentSchema = z.looseObject({
    entry_date: nullableString,
    statement_display_number: nullableString,
    amount: z.string(),
});

export const allocationSchema = z.looseObject({
    id: z.string(),
    target: z.string(),
    invoice_id: nullableString,
    purchase_invoice_id: nullableString,
    /** An open item of the opening balance (section 9). */
    opening_item_id: nullableString,
    account_id: nullableString,
    customer_id: nullableString,
    amount: z.string(),
    auto: z.boolean().nullish(),
    document_display_number: nullableString,
    account_label: nullableString,
    journal_entry_id: nullableString,
});

export const suggestionSchema = z.looseObject({
    target: z.string(),
    target_id: nullableString,
    amount: z.string(),
    label: nullableString,
    auto: z.boolean().nullish(),
});

export const statementLineSchema = z.looseObject({
    id: z.string(),
    line_no: z.number(),
    entry_date: z.string(),
    value_date: nullableString,
    amount: z.string(),
    counterparty_name: nullableString,
    counterparty_iban: nullableString,
    counterparty_bic: nullableString,
    communication: nullableString,
    structured_reference: nullableString,
    allocations: z.array(allocationSchema).nullish(),
    suggestions: z.array(suggestionSchema).nullish(),
    open_amount: nullableString,
});

export const statementSummarySchema = z.looseObject({
    id: z.string(),
    journal_id: z.string(),
    journal_code: nullableString,
    display_number: nullableString,
    sequence: z.number().nullish(),
    year: z.number().nullish(),
    old_balance: z.string(),
    old_balance_date: nullableString,
    new_balance: z.string(),
    new_balance_date: nullableString,
    previous_gap: z.boolean().nullish(),
    status: z.string(),
    journal_entry_id: nullableString,
    journal_entry_display_number: nullableString,
    file_name: nullableString,
    updated_at: nullableString,
});

export const statementSchema = statementSummarySchema.extend({
    lines: z.array(statementLineSchema).nullish(),
});

/** An open invoice or purchase invoice for the match dialog. */
export const openDocumentSchema = z.looseObject({
    id: z.string(),
    target: nullableString,
    display_number: nullableString,
    customer_id: nullableString,
    customer_name: nullableString,
    supplier_name: nullableString,
    supplier_number: nullableString,
    invoice_date: nullableString,
    due_date: nullableString,
    structured_reference: nullableString,
    total: nullableString,
    open_amount: z.string(),
});

export const allocationErrorSchema = z.looseObject({
    line_id: nullableString,
    target: nullableString,
    target_id: nullableString,
    amount: nullableString,
    customer_id: nullableString,
});

export const isStatementResponse = schemaGuard(
    successResponseSchema(statementSchema),
);
export const isStatementListResponse = schemaGuard(
    paginatedSuccessResponseSchema(z.array(statementSummarySchema)),
);
export const isImportResponse = schemaGuard(
    successResponseSchema(
        z.union([
            z.array(z.string()),
            z.looseObject({ ids: z.array(z.string()) }),
        ]),
    ),
);
export const isOpenDocumentsResponse = schemaGuard(
    successResponseSchema(z.array(openDocumentSchema)),
);
export const isAllocationError = schemaGuard(allocationErrorSchema);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type Payment = z.infer<typeof paymentSchema>;
export type Allocation = z.infer<typeof allocationSchema>;
export type Suggestion = z.infer<typeof suggestionSchema>;
export type StatementLine = z.infer<typeof statementLineSchema>;
export type StatementSummary = z.infer<typeof statementSummarySchema>;
export type Statement = z.infer<typeof statementSchema>;
export type OpenDocument = z.infer<typeof openDocumentSchema>;
export type AllocationError = z.infer<typeof allocationErrorSchema>;

/** The ids of the statements an import created (array or { ids }). */
export function importedIds(data: string[] | { ids: string[] }): string[] {
    return Array.isArray(data) ? data : data.ids;
}
