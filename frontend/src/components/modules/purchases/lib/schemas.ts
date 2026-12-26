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
import { paymentSchema } from "@/components/modules/bank_statements/lib/schemas";

const nullableString = z.string().nullish();

export const purchaseLineInputSchema = z.looseObject({
    description: z.string(),
    quantity: z.string(),
    unit_price: z.string(),
    tax_id: z.string(),
    deductible_percent: z.string(),
    expense_account_id: z.string(),
    /** The purchase order line the line bills; null: none (unlinks). */
    purchase_order_line_id: z.string().nullable(),
});

export const purchaseInvoiceUserInputSchema = z.looseObject({
    id: z.string().nullable(),
    supplier_id: z.string(),
    supplier_number: z.string(),
    invoice_date: z.string(),
    due_date: z.string(),
    // null: the server decides (supplier and invoice date).
    reverse_charge: z.boolean().nullable(),
    notes: z.string(),
    /** The structured communication the supplier asks (payments). */
    payment_reference: z.string().optional(),
    /** Empty: the company currency or unchanged (docs/currency.md). */
    currency_code: z.string().optional(),
    currency_rate: z.string().optional(),
    lines: z.array(purchaseLineInputSchema),
});

const lineErrorSchema = z.looseObject({
    description: nullableString,
    quantity: nullableString,
    unit_price: nullableString,
    tax_id: nullableString,
    deductible_percent: nullableString,
    expense_account_id: nullableString,
});

export const purchaseInvoiceErrorSchema = z.looseObject({
    id: nullableString,
    supplier_id: nullableString,
    supplier_number: nullableString,
    invoice_date: nullableString,
    due_date: nullableString,
    reverse_charge: nullableString,
    notes: nullableString,
    payment_reference: nullableString,
    currency_code: nullableString.optional(),
    currency_rate: nullableString.optional(),
    lines: nullableString,
    line_errors: z.array(lineErrorSchema.nullable()).nullish(),
});

export const purchaseLineSchema = z.looseObject({
    id: z.string(),
    line_no: z.number(),
    description: z.string(),
    quantity: z.string(),
    unit_price: z.string(),
    tax_id: z.string(),
    vat_rate: nullableString,
    tax_label: nullableString,
    deductible_percent: z.string(),
    expense_account_id: z.string(),
    expense_account: nullableString,
    net: z.string(),
    /** The purchase order line the line bills (purchase orders). */
    purchase_order_line_id: nullableString,
});

export const purchaseVatSchema = z.looseObject({
    tax_id: z.string(),
    description: nullableString,
    rate: nullableString,
    base: z.string(),
    vat: z.string(),
    deductible_vat: nullableString,
});

export const attachmentSchema = z.looseObject({
    id: z.string(),
    file_name: z.string(),
    content_type: nullableString,
    size: z.number().nullish(),
    created_at: nullableString,
});

export const purchaseInvoiceSummarySchema = z.looseObject({
    id: z.string(),
    kind: z.string(),
    number: z.number().nullish(),
    year: z.number().nullish(),
    display_number: nullableString,
    supplier_id: z.string(),
    supplier_name: nullableString,
    supplier_number: z.string(),
    invoice_date: z.string(),
    due_date: z.string(),
    reverse_charge: z.boolean(),
    status: z.string(),
    credited_invoice_id: nullableString,
    credited_invoice_display_number: nullableString,
    total_net: z.string(),
    total_vat: z.string(),
    total_deductible_vat: nullableString,
    total: z.string(),
    journal_entry_id: nullableString,
    journal_entry_display_number: nullableString,
    booking_date: nullableString,
    notes: nullableString,
    payment_reference: nullableString,
    created_by: nullableString,
    created_at: z.string(),
    updated_at: z.string(),
    finalized_at: nullableString,
    finalized_by: nullableString,
    open_amount: nullableString,
    payment_status: nullableString,
    peppol_received: z.boolean().nullish(),
    peppol_total_difference: nullableString,
    currency_code: z.string().optional(),
    currency_rate: nullableString.optional(),
    currency_rate_date: nullableString.optional(),
    currency_rate_manual: z.boolean().optional(),
    total_company: nullableString.optional(),
});

export const purchaseInvoiceSchema = purchaseInvoiceSummarySchema.extend({
    lines: z.array(purchaseLineSchema),
    vat_breakdown: z.array(purchaseVatSchema).nullish(),
    attachments: z.array(attachmentSchema).nullish(),
    payments: z.array(paymentSchema).nullish(),
});

export const isPurchaseInvoiceResponse = schemaGuard(
    successResponseSchema(purchaseInvoiceSchema),
);
export const isPurchaseInvoiceListResponse = schemaGuard(
    paginatedSuccessResponseSchema(z.array(purchaseInvoiceSummarySchema)),
);
export const isSavedPurchaseResponse = schemaGuard(
    successResponseSchema(
        z.looseObject({ id: z.string(), updated_at: z.string().nullish() }),
    ),
);
export const isPurchaseInvoiceError = schemaGuard(purchaseInvoiceErrorSchema);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type PurchaseLineInput = z.infer<typeof purchaseLineInputSchema>;
export type PurchaseInvoiceUserInput = z.infer<
    typeof purchaseInvoiceUserInputSchema
>;
export type PurchaseInvoiceError = z.infer<typeof purchaseInvoiceErrorSchema>;
export type PurchaseLine = z.infer<typeof purchaseLineSchema>;
export type PurchaseVat = z.infer<typeof purchaseVatSchema>;
export type Attachment = z.infer<typeof attachmentSchema>;
export type PurchaseInvoiceSummary = z.infer<
    typeof purchaseInvoiceSummarySchema
>;
export type PurchaseInvoice = z.infer<typeof purchaseInvoiceSchema>;
