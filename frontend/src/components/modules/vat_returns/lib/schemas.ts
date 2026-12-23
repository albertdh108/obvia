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

export const VAT_RETURN_STATUSES = ["draft", "closed"] as const;

export const vatReturnSchema = z.looseObject({
    id: z.string(),
    period_start: z.string(),
    period_end: z.string(),
    status: z.string(),
    grids: gridMap,
    manual_grids: gridMap,
    /** The pack whose grids the return follows ("BE"). */
    country: nullableString,
    /** The grids typed in on the form of the return's period. */
    manual_fields: z
        .array(
            z.looseObject({
                code: z.string(),
                label: z.record(z.string(), z.string()).nullish(),
                editable: z.boolean(),
                signed: z.boolean().nullish(),
            }),
        )
        .nullish(),
    total_due: amount,
    total_refund: amount,
    ledger_balance: amount,
    return_balance: amount,
    balance_difference: amount,
    entries_without_grids: z.number().nullish(),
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
export const isVatReturnError = schemaGuard(vatReturnErrorSchema);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type VatReturn = z.infer<typeof vatReturnSchema>;
export type GridLine = z.infer<typeof gridLineSchema>;
export type ClientListingRow = z.infer<typeof clientListingRowSchema>;
export type IntraListingRow = z.infer<typeof intraListingRowSchema>;
export type VatReturnErrors = z.infer<typeof vatReturnErrorSchema>;
