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

export const deliveryNoteSummarySchema = z.looseObject({
    id: z.string(),
    number: z.number().nullish(),
    year: z.number().nullish(),
    display_number: nullableString,
    sales_order_id: z.string(),
    order_display_number: nullableString,
    customer_id: z.string(),
    customer_name: z.string(),
    language: z.string(),
    warehouse_id: nullableString,
    warehouse_name: nullableString,
    /** The day the delivery is planned (the agenda). */
    planned_date: z.string(),
    /** The day it was validated; the planned day until then. */
    delivery_date: z.string(),
    /** draft (to ship), validated or cancelled */
    status: z.string(),
    notes: nullableString,
    validated_at: nullableString,
    cancelled_at: nullableString,
    created_by: nullableString,
    created_at: z.string(),
    updated_at: z.string(),
});

export const deliveryNoteLineSchema = z.looseObject({
    id: z.string(),
    line_no: z.number(),
    sales_order_line_id: z.string(),
    product_id: z.string(),
    description: z.string(),
    quantity: z.string(),
    ordered: z.string(),
    delivered_before: z.string(),
});

export const deliveryNoteSchema = deliveryNoteSummarySchema.extend({
    delivery_address: nullableString,
    lines: z.array(deliveryNoteLineSchema),
});

export const deliveryNoteErrorSchema = z.looseObject({
    id: nullableString,
    warehouse_id: nullableString,
    planned_date: nullableString,
    notes: nullableString,
    line_errors: z
        .array(z.looseObject({ quantity: nullableString }).nullable())
        .nullish(),
});

export const warehouseOptionSchema = z.looseObject({
    id: z.string(),
    name: z.string(),
    status: nullableString,
});

export const isDeliveryNoteResponse = schemaGuard(
    successResponseSchema(deliveryNoteSchema),
);
export const isDeliveryNoteListResponse = schemaGuard(
    paginatedSuccessResponseSchema(z.array(deliveryNoteSummarySchema)),
);
export const isDeliveryNoteError = schemaGuard(deliveryNoteErrorSchema);
export const isWarehouseListResponse = schemaGuard(
    paginatedSuccessResponseSchema(z.array(warehouseOptionSchema)),
);
export const isAnySuccessResponse = schemaGuard(anySuccessResponseSchema);

export type DeliveryNoteSummary = z.infer<typeof deliveryNoteSummarySchema>;
export type DeliveryNoteLine = z.infer<typeof deliveryNoteLineSchema>;
export type DeliveryNote = z.infer<typeof deliveryNoteSchema>;
export type DeliveryNoteError = z.infer<typeof deliveryNoteErrorSchema>;
export type WarehouseOption = z.infer<typeof warehouseOptionSchema>;

export interface DeliveryNoteInput {
    id: string;
    updated_at: string;
    warehouse_id: string;
    planned_date: string;
    notes: string;
    lines: { id: string; quantity: string }[];
}
