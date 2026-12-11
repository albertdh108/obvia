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

const text = z.string().nullish();

/** An entry of a list of the National Bank (legal forms, courts, functions). */
export const listItemSchema = z.looseObject({
    code: z.string(),
    label: z.record(z.string(), z.string()),
});

export const companySchema = z.looseObject({
    name: text,
    enterprise_number: text,
    legal_form: text,
    court: text,
    street: text,
    number: text,
    box: text,
    postal_code: text,
    city: text,
    country: text,
    last_deed_date: text,
});

export const officerSchema = z.looseObject({
    kind: z.string(),
    name: text,
    first_name: text,
    enterprise_number: text,
    function: text,
    mandate_start: text,
    mandate_end: text,
    street: text,
    number: text,
    box: text,
    postal_code: text,
    city: text,
    country: text,
});

export const companySettingsSchema = z.looseObject({
    company: companySchema,
    officers: z.array(officerSchema),
    legal_forms: z.array(listItemSchema),
    courts: z.array(listItemSchema),
    functions: z.array(listItemSchema),
});

export const fiscalYearRefSchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    start_date: z.string(),
    end_date: z.string(),
    status: z.string(),
});

export const cellSchema = z.looseObject({
    column: z.string(),
    code: z.string(),
    period: z.string(),
    kind: z.string(),
    value: text,
    source: z.string(),
    editable: z.boolean(),
});

export const rowSchema = z.looseObject({
    id: z.string(),
    depth: z.number(),
    code: text,
    label: z.string(),
    is_abstract: z.boolean(),
    cells: z.array(cellSchema),
});

export const tableSchema = z.looseObject({
    section: z.string(),
    id: z.string(),
    title: text,
    part: z.string(),
    columns: z.array(
        z.looseObject({
            id: z.string(),
            label: z.string(),
            period: z.string(),
        }),
    ),
    rows: z.array(rowSchema),
});

export const checkSchema = z.looseObject({
    code: z.string(),
    level: z.string(),
    message: z.string(),
});

export const annualAccountSchema = z.looseObject({
    fiscal_year: fiscalYearRefSchema,
    saved: z.boolean(),
    provisional: z.boolean(),
    model: z.string(),
    meeting_date: text,
    no_employees: z.boolean(),
    previous_source: z.string(),
    previous_year: fiscalYearRefSchema.nullish(),
    previous_start: text,
    previous_end: text,
    previous_dates_editable: z.boolean().nullish(),
    previous_identical: z.boolean().nullish(),
    previous_identical_chosen: z.boolean().nullish(),
    previous_filing_name: text,
    company: companySchema,
    officers: z.array(officerSchema),
    tables: z.array(tableSchema),
    checks: z.array(checkSchema),
    unmapped: z.array(
        z.looseObject({
            code: z.string(),
            name: z.string(),
            amount: z.string(),
        }),
    ),
    taxonomy: z.string(),
    updated_at: text,
});

/** Field errors: `meeting_date`, `current.9087`, `officers.0.name`, ... */
export const fieldErrorsSchema = z.record(z.string(), z.string());

export const isCompanySettingsResponse = schemaGuard(
    successResponseSchema(companySettingsSchema),
);
export const isAnnualAccountResponse = schemaGuard(
    successResponseSchema(annualAccountSchema),
);
export const isFieldErrors = schemaGuard(fieldErrorsSchema);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type ListItem = z.infer<typeof listItemSchema>;
export type Officer = z.infer<typeof officerSchema>;
export type CompanySettings = z.infer<typeof companySettingsSchema>;
export type AnnualAccount = z.infer<typeof annualAccountSchema>;
export type AccountTable = z.infer<typeof tableSchema>;
export type AccountRow = z.infer<typeof rowSchema>;
export type AccountCell = z.infer<typeof cellSchema>;
export type FieldErrors = z.infer<typeof fieldErrorsSchema>;
