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

/** An open purchase invoice, credit note or opening item to pay. */
export const payableSchema = z.looseObject({
    target: z.string(),
    id: z.string(),
    kind: z.string(),
    display_number: z.string(),
    supplier_number: z.string(),
    supplier_id: z.string(),
    supplier_name: z.string(),
    invoice_date: z.string(),
    due_date: z.string(),
    open_amount: z.string(),
    in_payment: z.string(),
    available: z.string(),
    communication: z.string(),
    payment_method: z.string(),
    iban: nullableString,
    iban_trusted: z.boolean(),
});

export const paymentSchema = z.looseObject({
    id: z.string(),
    reference: z.string(),
    supplier_id: z.string(),
    supplier_name: z.string(),
    journal_id: z.string(),
    journal_code: z.string(),
    payment_method: z.string(),
    payment_date: z.string(),
    amount: z.string(),
    communication: z.string(),
    creditor_name: z.string(),
    creditor_iban: nullableString,
    creditor_bic: nullableString,
    iban_trusted: z.boolean(),
    status: z.string(),
    batch_id: nullableString,
    batch_reference: nullableString,
    batch_status: nullableString,
    not_executed: z.boolean().nullish(),
    created_by: z.string(),
    created_at: z.string(),
    updated_at: z.string(),
});

export const paymentItemSchema = z.looseObject({
    id: z.string(),
    target: z.string(),
    document_id: z.string(),
    kind: z.string(),
    display_number: z.string(),
    supplier_number: z.string(),
    due_date: z.string(),
    amount: z.string(),
});

export const paymentFullSchema = paymentSchema.extend({
    items: z.array(paymentItemSchema),
});

export const batchSchema = z.looseObject({
    id: z.string(),
    reference: z.string(),
    journal_id: z.string(),
    journal_code: z.string(),
    journal_iban: nullableString,
    payment_method: z.string(),
    execution_date: z.string(),
    status: z.string(),
    payment_count: z.number(),
    paid_count: z.number(),
    total: z.string(),
    message_id: nullableString,
    created_by_id: z.string(),
    created_by: z.string(),
    submitted_by_id: nullableString,
    submitted_by: nullableString,
    approved_by: nullableString,
    approved_at: nullableString,
    validated_by: nullableString,
    validated_at: nullableString,
    created_at: z.string(),
    updated_at: z.string(),
});

export const paymentEventSchema = z.looseObject({
    at: z.string(),
    event: z.string(),
    actor: nullableString,
    payment_reference: nullableString,
});

export const batchFullSchema = batchSchema.extend({
    payments: z.array(paymentSchema),
    events: z.array(paymentEventSchema),
    approval_required: z.boolean(),
});

export const openBankLineSchema = z.looseObject({
    id: z.string(),
    statement_id: z.string(),
    entry_date: z.string(),
    amount: z.string(),
    counterparty_name: z.string(),
    communication: z.string(),
    end_to_end_id: nullableString,
});

export const vendorPaymentSchema = z.looseObject({
    customer_id: z.string(),
    iban: nullableString,
    bic: nullableString,
    payment_method: z.string(),
    iban_trusted: z.boolean(),
    trusted_iban: nullableString,
    iban_trusted_by: nullableString,
    iban_trusted_at: nullableString,
});

export const paymentSettingsSchema = z.looseObject({
    batch_approval: z.boolean(),
});

export const isPayablesResponse = schemaGuard(
    successResponseSchema(z.array(payableSchema)),
);
export const isPaymentListResponse = schemaGuard(
    successResponseSchema(z.array(paymentSchema)),
);
export const isPaymentResponse = schemaGuard(
    successResponseSchema(paymentFullSchema),
);
export const isRegisterResponse = schemaGuard(
    successResponseSchema(z.array(z.string())),
);
export const isBatchListResponse = schemaGuard(
    successResponseSchema(z.array(batchSchema)),
);
export const isBatchResponse = schemaGuard(
    successResponseSchema(batchFullSchema),
);
export const isCountResponse = schemaGuard(successResponseSchema(z.number()));
export const isOpenBankLinesResponse = schemaGuard(
    successResponseSchema(z.array(openBankLineSchema)),
);
export const isVendorResponse = schemaGuard(
    successResponseSchema(vendorPaymentSchema),
);
export const isSettingsResponse = schemaGuard(
    successResponseSchema(paymentSettingsSchema),
);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type Payable = z.infer<typeof payableSchema>;
export type Payment = z.infer<typeof paymentSchema>;
export type PaymentFull = z.infer<typeof paymentFullSchema>;
export type Batch = z.infer<typeof batchSchema>;
export type BatchFull = z.infer<typeof batchFullSchema>;
export type PaymentEvent = z.infer<typeof paymentEventSchema>;
export type OpenBankLine = z.infer<typeof openBankLineSchema>;
export type VendorPayment = z.infer<typeof vendorPaymentSchema>;
