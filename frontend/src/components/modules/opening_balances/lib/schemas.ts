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
    schemaGuard,
    successResponseSchema,
} from "@/lib/api/schemas";

const nullableString = z.string().nullish();
/** Amounts come as text with two decimals ("1234.50"). */
const amount = z.string();

export const openingLineSchema = z.looseObject({
    id: nullableString,
    account_id: nullableString,
    account_code: nullableString,
    account_name: nullableString,
    contact_id: nullableString,
    contact_name: nullableString,
    debit: amount,
    credit: amount,
    document_number: nullableString,
    document_date: nullableString,
    due_date: nullableString,
    payment_reference: nullableString,
});

export const openingBalanceSchema = z.looseObject({
    id: nullableString,
    status: nullableString,
    entry_id: nullableString,
    allowed: z.boolean().nullish(),
    reason: nullableString,
    lines: z.array(openingLineSchema).nullish(),
    total_debit: amount,
    total_credit: amount,
    entry_display_number: nullableString,
    updated_at: nullableString,
});

/** Field errors per sent line, by the index of the line. */
export const openingErrorSchema = z.looseObject({
    lines: z
        .record(z.string(), z.record(z.string(), z.string().nullish()))
        .nullish(),
});

export const importErrorSchema = z.looseObject({
    line: z.union([z.string(), z.number()]),
    message: z.string(),
});

export const openingImportSchema = z.looseObject({
    lines: z.array(openingLineSchema),
    errors: z.array(importErrorSchema).nullish(),
    /** The separator used (given or detected): ";", "," or a tab. */
    separator: z.string().nullish(),
    /** Whether the first line was read as a header and skipped. */
    header: z.boolean().nullish(),
});

/** An open item of the posted opening balance (receivable or payable). */
export const openItemSchema = z.looseObject({
    id: z.string(),
    account_code: nullableString,
    contact_id: nullableString,
    contact_name: nullableString,
    document_number: z.string(),
    document_date: nullableString,
    due_date: nullableString,
    payment_reference: nullableString,
    /** Paid by money in (a receivable); otherwise by money out. */
    incoming: z.boolean(),
    amount,
    open_amount: amount,
    payment_status: z.enum(["open", "partial", "paid"]),
});

export const isOpenItemsResponse = schemaGuard(
    successResponseSchema(z.array(openItemSchema)),
);

export const isOpeningBalanceResponse = schemaGuard(
    successResponseSchema(openingBalanceSchema),
);
export const isOpeningImportResponse = schemaGuard(
    successResponseSchema(openingImportSchema),
);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);
export const isOpeningError = schemaGuard(openingErrorSchema);

export type OpeningLine = z.infer<typeof openingLineSchema>;
export type OpeningBalance = z.infer<typeof openingBalanceSchema>;
export type OpeningImport = z.infer<typeof openingImportSchema>;
export type OpeningErrors = z.infer<typeof openingErrorSchema>;
export type ImportError = z.infer<typeof importErrorSchema>;
export type OpenItem = z.infer<typeof openItemSchema>;
