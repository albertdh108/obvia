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

export const entryLineInputSchema = z.looseObject({
    account_id: z.string(),
    description: z.string(),
    debit: z.string(),
    credit: z.string(),
    customer_id: z.string().nullable(),
});

export const entryUserInputSchema = z.looseObject({
    id: z.string().nullable(),
    journal_id: z.string(),
    entry_date: z.string(),
    description: z.string(),
    lines: z.array(entryLineInputSchema),
});

const lineErrorSchema = z.looseObject({
    account_id: nullableString,
    description: nullableString,
    debit: nullableString,
    credit: nullableString,
    customer_id: nullableString,
});

export const entryErrorSchema = z.looseObject({
    id: nullableString,
    journal_id: nullableString,
    entry_date: nullableString,
    description: nullableString,
    lines: nullableString,
    line_errors: z.array(lineErrorSchema.nullable()).nullish(),
});

export const entryLineSchema = z.looseObject({
    id: z.string(),
    line_no: z.number(),
    account_id: z.string(),
    account_code: z.string(),
    account_name: z.string(),
    description: z.string(),
    debit: z.string(),
    credit: z.string(),
    customer_id: nullableString,
    customer_name: nullableString,
});

export const entrySummarySchema = z.looseObject({
    id: z.string(),
    journal_id: z.string(),
    journal_code: z.string(),
    journal_name: z.string(),
    fiscal_year_id: z.string(),
    fiscal_year_name: z.string(),
    number: z.number().nullish(),
    display_number: nullableString,
    entry_date: z.string(),
    description: z.string(),
    status: z.string(),
    reversal_of_id: nullableString,
    reversed_by_id: nullableString,
    posted_at: nullableString,
    posted_by: nullableString,
    created_by: nullableString,
    created_at: z.string(),
    updated_at: z.string(),
    total_debit: z.string(),
    total_credit: z.string(),
});

export const entrySchema = entrySummarySchema.extend({
    lines: z.array(entryLineSchema),
});

export const entryResponseSchema = successResponseSchema(entrySchema);
export const savedEntryResponseSchema = successResponseSchema(
    z.looseObject({ id: z.string(), updated_at: z.string().nullish() }),
);
export const entryListResponseSchema = paginatedSuccessResponseSchema(
    z.array(entrySummarySchema),
);

export const isEntryError = schemaGuard(entryErrorSchema);
export const isEntryResponse = schemaGuard(entryResponseSchema);
export const isSavedEntryResponse = schemaGuard(savedEntryResponseSchema);
export const isEntryListResponse = schemaGuard(entryListResponseSchema);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type EntryUserInput = z.infer<typeof entryUserInputSchema>;
export type EntryLineInput = z.infer<typeof entryLineInputSchema>;
export type EntryError = z.infer<typeof entryErrorSchema>;
export type EntryLine = z.infer<typeof entryLineSchema>;
export type EntrySummary = z.infer<typeof entrySummarySchema>;
export type Entry = z.infer<typeof entrySchema>;
