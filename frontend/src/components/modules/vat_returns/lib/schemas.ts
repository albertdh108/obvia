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
    paginatorMetaSchema,
    schemaGuard,
    successResponseSchema,
} from "@/lib/api/schemas";

const nullableString = z.string().nullish();
/** Amounts as text; a number is accepted until the server is aligned. */
const amount = z.union([z.string(), z.number()]).nullish();
const gridMap = z.record(z.string(), amount).nullish();

/** A text per language (nl, fr, en, hu). */
const texts = z.record(z.string(), z.string());

/** A line of a form with a layout: code, label, its form grids. */
export const formRowSchema = z.looseObject({
    code: z.string(),
    label: texts,
    turnover: nullableString,
    vat: nullableString,
    /** `due` (5a), `deductible` or `balance` (the total). */
    computed: nullableString,
});
export const formSectionSchema = z.looseObject({
    title: texts,
    rows: z.array(formRowSchema),
});
export type FormRow = z.infer<typeof formRowSchema>;
export type FormSection = z.infer<typeof formSectionSchema>;

export const VAT_RETURN_STATUSES = ["draft", "closed"] as const;

export const vatReturnSchema = z.looseObject({
    id: z.string(),
    period_start: z.string(),
    period_end: z.string(),
    status: z.string(),
    grids: gridMap,
    manual_grids: gridMap,
    total_due: amount,
    total_refund: amount,
    ledger_balance: amount,
    return_balance: amount,
    balance_difference: amount,
    entries_without_grids: z.number().nullish(),
    /** The country of the grids ("BE", "NL"). */
    country: nullableString,
    /** `intervat`: an XML file; `none`: typed over, no file. */
    filing: nullableString,
    /** The grids typed in on this form. */
    manual_codes: z.array(z.string()).nullish(),
    /** The form in its order; empty for Belgium (own screen). */
    layout: z.array(formSectionSchema).nullish(),
    /** The return in whole euros (the Netherlands). */
    whole_euros: z
        .looseObject({
            grids: z.record(z.string(), z.string()),
            due: z.string(),
            deductible: z.string(),
            balance: z.string(),
        })
        .nullish(),
    settlement_entry_id: nullableString,
    settlement_entry_display_number: nullableString,
    closed_at: nullableString,
    updated_at: nullableString,
});

/** One line behind a grid. */
export const gridLineSchema = z.looseObject({
    entry_id: nullableString,
    entry_display_number: nullableString,
    entry_date: nullableString,
    document_kind: nullableString,
    document_id: nullableString,
    document_display_number: nullableString,
    contact_name: nullableString,
    amount: amount,
});

export const clientListingRowSchema = z.looseObject({
    customer_id: nullableString,
    name: nullableString,
    vat_number: nullableString,
    turnover: amount,
    vat: amount,
    /** A Belgian VAT number that is not valid: shown, XML refused. */
    invalid: z.boolean().optional(),
    /** Country of the number in doubt: shown apart, not in the XML. */
    warning: nullableString.optional(),
});

export const intraListingRowSchema = z.looseObject({
    customer_id: nullableString,
    name: nullableString,
    vat_number: nullableString,
    code: nullableString,
    amount: amount,
    /** Why the row cannot be filed: the XML is refused. */
    problem: nullableString.optional(),
});

/** A customer VAT number on the Dutch ICP listing, amounts in whole euros. */
export const icpRowSchema = z.looseObject({
    customer_id: nullableString,
    name: nullableString,
    country: nullableString,
    vat_number: nullableString,
    goods: nullableString,
    services: nullableString,
    triangular: nullableString,
    /** `no_vat_number` or `not_eu`: the row is not on the form. */
    problem: nullableString,
});

/** The Dutch ICP listing of a period, checked against rubriek 3b. */
export const icpViewSchema = z.looseObject({
    period_start: z.string(),
    period_end: z.string(),
    period: nullableString,
    deadline: nullableString,
    rows: z.array(icpRowSchema),
    total: nullableString,
    return_3b: nullableString,
    difference: nullableString,
});

/** Field errors of the update (manual grids). */
export const vatReturnErrorSchema = z.looseObject({
    grid_61: nullableString,
    grid_62: nullableString,
    manual_grids: z.unknown().optional(),
});

export const isVatReturnResponse = schemaGuard(
    successResponseSchema(vatReturnSchema),
);
/** The list, with or without paging. */
export const isVatReturnListResponse = schemaGuard(
    z.looseObject({
        meta: paginatorMetaSchema.nullish(),
        data: z.array(vatReturnSchema),
    }),
);
export const isGridLinesResponse = schemaGuard(
    successResponseSchema(z.array(gridLineSchema)),
);
export const isClientListingResponse = schemaGuard(
    successResponseSchema(z.array(clientListingRowSchema)),
);
export const isIntraListingResponse = schemaGuard(
    successResponseSchema(z.array(intraListingRowSchema)),
);
export const isIcpViewResponse = schemaGuard(
    successResponseSchema(icpViewSchema),
);
export const isVatReturnError = schemaGuard(vatReturnErrorSchema);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type VatReturn = z.infer<typeof vatReturnSchema>;
export type GridLine = z.infer<typeof gridLineSchema>;
export type ClientListingRow = z.infer<typeof clientListingRowSchema>;
export type IntraListingRow = z.infer<typeof intraListingRowSchema>;
export type IcpRow = z.infer<typeof icpRowSchema>;
export type IcpView = z.infer<typeof icpViewSchema>;
export type VatReturnErrors = z.infer<typeof vatReturnErrorSchema>;
