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

/** A customs declaration as the client sends it; amounts as text. */
export interface ImportDeclarationInput {
    id: string | null;
    updated_at: string | null;
    document_number: string;
    declaration_date: string;
    supplier_id: string;
    paid_to_id: string;
    /** null: the company's setting (licence ET 14.000). */
    deferred: boolean | null;
    customs_value: string;
    duties: string;
    other_costs: string;
    /** "": customs value + duties + other costs. */
    vat_base: string;
    vat_amount: string;
    notes: string;
    purchase_invoice_ids: string[];
}

export const linkedPurchaseSchema = z.looseObject({
    id: z.string(),
    display_number: nullableString,
    supplier_name: nullableString,
    supplier_number: nullableString,
    invoice_date: nullableString,
    total_net: nullableString,
});

export const importDeclarationSchema = z.looseObject({
    id: z.string(),
    document_number: z.string(),
    declaration_date: z.string(),
    supplier_id: nullableString,
    supplier_name: nullableString,
    paid_to_id: nullableString,
    paid_to_name: nullableString,
    deferred: z.boolean(),
    customs_value: z.string(),
    duties: z.string(),
    other_costs: z.string(),
    vat_base: z.string(),
    vat_amount: z.string(),
    notes: nullableString,
    status: z.string(),
    journal_entry_id: nullableString,
    journal_entry_display_number: nullableString,
    booking_date: nullableString,
    purchase_invoices: z.array(linkedPurchaseSchema),
    finalized_at: nullableString,
    created_at: z.string(),
    updated_at: z.string(),
});

export const importDeclarationErrorSchema = z.looseObject({
    document_number: nullableString,
    declaration_date: nullableString,
    supplier_id: nullableString,
    paid_to_id: nullableString,
    customs_value: nullableString,
    duties: nullableString,
    other_costs: nullableString,
    vat_base: nullableString,
    vat_amount: nullableString,
    purchase_invoice_ids: nullableString,
});

export const isImportDeclarationResponse = schemaGuard(
    successResponseSchema(importDeclarationSchema),
);
export const isImportDeclarationListResponse = schemaGuard(
    successResponseSchema(z.array(importDeclarationSchema)),
);
export const isImportDeclarationError = schemaGuard(
    importDeclarationErrorSchema,
);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type ImportDeclaration = z.infer<typeof importDeclarationSchema>;
export type LinkedPurchase = z.infer<typeof linkedPurchaseSchema>;
export type ImportDeclarationError = z.infer<
    typeof importDeclarationErrorSchema
>;
