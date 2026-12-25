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
    paginatedSuccessResponseSchema,
    schemaGuard,
    successResponseSchema,
} from "@/lib/api/schemas";

const id = z.string();
const nullableId = z.string().nullish();
const amount = z.string();

/** Odoo 18 purchase.order states. */
export const ORDER_STATUSES = [
    "draft",
    "sent",
    "to_approve",
    "purchase",
    "done",
    "cancel",
] as const;
/** Odoo invoice_status: Nothing to Bill, Waiting Bills, Fully Billed. */
export const BILLING_STATUSES = ["no", "to_bill", "billed"] as const;
export const RECEIPT_STATUSES = ["pending", "partial", "full"] as const;
export const BILL_POLICIES = ["received", "ordered"] as const;

export const orderHeadSchema = z.looseObject({
    id,
    display_number: z.string(),
    supplier_id: id,
    supplier_name: z.string(),
    supplier_email: z.string().nullish(),
    order_date: z.string(),
    planned_date: z.string(),
    vendor_reference: z.string(),
    payment_days: z.number().nullish(),
    currency_code: z.string(),
    language: z.string(),
    warehouse_id: nullableId,
    warehouse_name: z.string().nullish(),
    status: z.string(),
    stage: z.string(),
    receipt_status: z.string().nullish(),
    billing_status: z.string(),
    notes: z.string(),
    updated_at: z.string(),
    total_net: amount,
    total_vat: amount,
    total: amount,
});

export const orderLineSchema = z.looseObject({
    id,
    line_no: z.number(),
    product_id: nullableId,
    description: z.string(),
    quantity: amount,
    unit_price: amount,
    discount_percent: amount,
    tax_id: id,
    tax_label: z.string(),
    vat_rate: z.string().nullish(),
    net: amount,
    planned_date: z.string(),
    bill_policy: z.string(),
    received: amount,
    billed: amount,
    to_bill: amount,
});

export const linkedSchema = z.looseObject({
    id,
    kind: z.string(),
    display_number: z.string().nullish(),
    status: z.string(),
    date: z.string(),
});

export const orderSchema = orderHeadSchema.extend({
    lines: z.array(orderLineSchema),
    vat_breakdown: z.array(
        z.looseObject({ description: z.string(), base: amount, vat: amount }),
    ),
    receipts: z.array(linkedSchema),
    bills: z.array(linkedSchema),
    approval_needed: z.boolean(),
});

export const receiptHeadSchema = z.looseObject({
    id,
    kind: z.string(),
    display_number: z.string().nullish(),
    purchase_order_id: id,
    order_display_number: z.string(),
    supplier_name: z.string(),
    origin_display_number: z.string().nullish(),
    warehouse_id: nullableId,
    warehouse_name: z.string().nullish(),
    planned_date: z.string(),
    done_date: z.string(),
    status: z.string(),
    notes: z.string(),
    updated_at: z.string(),
});

export const receiptSchema = receiptHeadSchema.extend({
    lines: z.array(
        z.looseObject({
            id,
            line_no: z.number(),
            description: z.string(),
            quantity: amount,
            ordered: amount,
            open: amount,
        }),
    ),
});

export const supplierPriceSchema = z.looseObject({
    id,
    supplier_id: id,
    supplier_name: z.string(),
    product_id: id,
    product_name: z.string(),
    vendor_code: z.string(),
    vendor_name: z.string(),
    min_qty: amount,
    price: amount,
    discount_percent: amount,
    date_start: z.string().nullish(),
    date_end: z.string().nullish(),
    delay_days: z.number(),
});

export const priceProposalSchema = z.looseObject({
    unit_price: amount,
    discount_percent: amount,
    planned_date: z.string(),
    description: z.string().nullish(),
});

export const settingsSchema = z.looseObject({
    bill_policy: z.string(),
    lock_confirmed: z.boolean(),
    approval_enabled: z.boolean(),
    approval_amount: amount,
    price_tolerance_percent: amount,
    price_tolerance_block: z.boolean(),
    expense_account_id: nullableId,
});

export const billMatchSchema = z.looseObject({
    purchase_invoice_id: id,
    purchase_order_id: nullableId,
    purchase_order_display_number: z.string().nullish(),
    lines: z.array(
        z.looseObject({
            line_id: id,
            line_no: z.number(),
            description: z.string(),
            purchase_order_line_id: nullableId,
            billed_quantity: amount,
            billed_price: amount,
            ordered: z.string().nullish(),
            received: z.string().nullish(),
            order_price: z.string().nullish(),
            bill_policy: z.string().nullish(),
            over_received: z.boolean(),
            price_off: z.boolean(),
            /** Why its price difference is not booked yet (retried). */
            difference_error: z.string().nullish(),
        }),
    ),
});

export const countsSchema = z.looseObject({
    to_bill: z.number(),
    to_approve: z.number(),
    /** Bill lines whose price difference could not be booked. */
    price_differences: z.number().nullish(),
});

const response = <T extends z.ZodType>(data: T) =>
    schemaGuard(successResponseSchema(data));

export const isOrder = response(orderSchema);
export const isOrderPage = schemaGuard(
    paginatedSuccessResponseSchema(z.array(orderHeadSchema)),
);
export const isReceipt = response(receiptSchema);
export const isReceiptPage = schemaGuard(
    paginatedSuccessResponseSchema(z.array(receiptHeadSchema)),
);
export const isSupplierPrices = response(z.array(supplierPriceSchema));
export const isSupplierPrice = response(supplierPriceSchema);
export const isPriceProposal = response(priceProposalSchema);
export const isSettings = response(settingsSchema);
export const isBillMatch = response(billMatchSchema);
export const isCounts = response(countsSchema);
export const isCreated = response(z.looseObject({ id }));
export const isAny = response(z.unknown());
export const isFieldErrors = schemaGuard(z.record(z.string(), z.unknown()));

export type OrderHead = z.infer<typeof orderHeadSchema>;
export type OrderLine = z.infer<typeof orderLineSchema>;
export type Order = z.infer<typeof orderSchema>;
export type ReceiptHead = z.infer<typeof receiptHeadSchema>;
export type Receipt = z.infer<typeof receiptSchema>;
export type SupplierPrice = z.infer<typeof supplierPriceSchema>;
export type PurchaseSettings = z.infer<typeof settingsSchema>;
export type BillMatch = z.infer<typeof billMatchSchema>;
export type FieldErrors = Record<string, unknown>;

export interface OrderLineInput {
    product_id: string | null;
    description: string;
    quantity: string;
    unit_price: string;
    discount_percent: string;
    tax_id: string | null;
    planned_date: string | null;
    bill_policy: string;
}

export interface OrderInput {
    id?: string;
    supplier_id: string;
    order_date: string | null;
    planned_date: string | null;
    vendor_reference: string;
    notes: string;
    lines: OrderLineInput[];
}
