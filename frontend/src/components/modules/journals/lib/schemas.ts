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
    selectOptionListResponseSchema,
    successResponseSchema,
} from "@/lib/api/schemas";

const nullableString = z.string().nullish();

export const JOURNAL_TYPES = [
    "sale",
    "purchase",
    "financial",
    "miscellaneous",
    "opening",
] as const;
export type JournalType = (typeof JOURNAL_TYPES)[number];

export function isJournalType(value: string): value is JournalType {
    return (JOURNAL_TYPES as readonly string[]).includes(value);
}

export const journalUserInputSchema = z.looseObject({
    id: z.string().nullable(),
    code: z.string(),
    name: z.string(),
    journal_type: z.string(),
    account_id: z.string().nullable(),
    /** Financial journals: the own bank account; "" for none. */
    iban: z.string().optional(),
    is_active: z.boolean(),
});

export const journalErrorSchema = z.looseObject({
    id: nullableString,
    code: nullableString,
    name: nullableString,
    journal_type: nullableString,
    account_id: nullableString,
    iban: nullableString,
    is_active: nullableString,
});

export const journalSchema = z.looseObject({
    id: z.string(),
    code: z.string(),
    name: z.string(),
    journal_type: z.string(),
    account_id: nullableString,
    account_code: nullableString,
    account_name: nullableString,
    iban: nullableString,
    is_active: z.boolean(),
    created_by: nullableString,
    created_at: z.string(),
    updated_at: z.string(),
});

export const journalResponseSchema = successResponseSchema(journalSchema);
export const journalListResponseSchema = paginatedSuccessResponseSchema(
    z.array(journalSchema),
);

export const isJournalError = schemaGuard(journalErrorSchema);
export const isJournalResponse = schemaGuard(journalResponseSchema);
export const isJournalListResponse = schemaGuard(journalListResponseSchema);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);
export const isSelectListResponse = schemaGuard(selectOptionListResponseSchema);

export type JournalUserInput = z.infer<typeof journalUserInputSchema>;
export type JournalError = z.infer<typeof journalErrorSchema>;
export type Journal = z.infer<typeof journalSchema>;
