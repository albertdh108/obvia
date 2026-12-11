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

export const yearEndCheckSchema = z.looseObject({
    code: z.string(),
    level: z.string(),
    message: z.string(),
    count: z.union([z.string(), z.number()]).nullish(),
});

export const yearEndFiscalYearSchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    start_date: z.string(),
    end_date: z.string(),
    status: z.string(),
    updated_at: nullableString,
});

/** An account the allocation uses, from the settings. */
export const allocationAccountSchema = z.looseObject({
    id: nullableString,
    code: z.string(),
    name: nullableString,
});

const account = allocationAccountSchema.nullish();

export const yearEndAccountsSchema = z.looseObject({
    carried_forward: account,
    legal_reserve: account,
    other_reserves: account,
    contribution: account,
    dividend: account,
    directors: account,
    employees: account,
    other_beneficiaries: account,
    partners_contribution: account,
});

export const nextFiscalYearSchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    start_date: z.string(),
});

export const yearEndPreviewSchema = z.looseObject({
    fiscal_year: yearEndFiscalYearSchema,
    next_fiscal_year: nextFiscalYearSchema.nullish(),
    checks: z.array(yearEndCheckSchema),
    result_of_year: amount,
    carried_forward: amount,
    result_to_allocate: amount,
    accounts: yearEndAccountsSchema.nullish(),
    /** Set once the year is closed: the entries of the closing. */
    allocation_entry_id: nullableString,
    opening_entry_id: nullableString,
});

export const previewLineSchema = z.looseObject({
    account_code: z.string(),
    account_name: nullableString,
    contact_name: nullableString,
    debit: amount,
    credit: amount,
});

export const yearEndSimulationSchema = z.looseObject({
    carry_forward: amount,
    allocation_lines: z.array(previewLineSchema),
    opening_lines: z.array(previewLineSchema),
    errors: z.array(z.string()).nullish(),
    /** Per allocation field, like the errors of other forms. */
    field_errors: z.record(z.string(), z.string().nullish()).nullish(),
});

export const yearEndClosedSchema = z.looseObject({
    fiscal_year: yearEndFiscalYearSchema.nullish(),
    allocation_entry_id: nullableString,
    opening_entry_id: nullableString,
});

export const isYearEndPreviewResponse = schemaGuard(
    successResponseSchema(yearEndPreviewSchema),
);
export const isYearEndSimulationResponse = schemaGuard(
    successResponseSchema(yearEndSimulationSchema),
);
export const isYearEndClosedResponse = schemaGuard(
    successResponseSchema(yearEndClosedSchema),
);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type YearEndCheck = z.infer<typeof yearEndCheckSchema>;
export type YearEndPreview = z.infer<typeof yearEndPreviewSchema>;
export type YearEndAccounts = z.infer<typeof yearEndAccountsSchema>;
export type PreviewLine = z.infer<typeof previewLineSchema>;
export type YearEndSimulation = z.infer<typeof yearEndSimulationSchema>;
export type YearEndClosed = z.infer<typeof yearEndClosedSchema>;
