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
import { schemaGuard, successResponseSchema } from "@/lib/api/schemas";

const id = z.string();
const nullableId = z.string().nullish();
const amount = z.string();

export const COST_METHODS = ["fifo", "average", "standard"] as const;
export const VALUATIONS = ["perpetual", "periodic"] as const;
export const SPLIT_METHODS = [
    "equal",
    "by_quantity",
    "by_current_cost",
    "by_weight",
    "by_volume",
] as const;

export const settingsSchema = z.looseObject({
    start_date: z.string().nullish(),
    journal_id: nullableId,
    pending_movements: z.number(),
    waiting_entries: z.number(),
    has_layers: z.boolean(),
});

export const categorySchema = z.looseObject({
    id,
    name: z.string(),
    cost_method: z.string(),
    valuation: z.string(),
    stock_account_id: nullableId,
    input_account_id: nullableId,
    output_account_id: nullableId,
    is_default: z.boolean(),
    product_count: z.number(),
});

export const productSchema = z.looseObject({
    product_id: id,
    product_name: z.string(),
    category_id: nullableId,
    category_name: z.string().nullish(),
    cost_method: z.string().nullish(),
    cost: amount,
    weight: amount,
    volume: amount,
    quantity: amount,
    value: amount,
    on_hand: amount,
});

export const layerSchema = z.looseObject({
    id,
    product_id: id,
    product_name: z.string(),
    warehouse_name: z.string().nullish(),
    kind: z.string(),
    layer_date: z.string(),
    quantity: amount,
    unit_cost: amount,
    value: amount,
    remaining_qty: amount,
    remaining_value: amount,
    description: z.string(),
    needs_entry: z.boolean(),
    entry_id: nullableId,
    entry_number: z.string().nullish(),
});

export const receiptSchema = z.looseObject({
    movement_id: id,
    layer_id: id,
    layer_date: z.string(),
    product_id: id,
    product_name: z.string(),
    warehouse_name: z.string().nullish(),
    quantity: amount,
    remaining_qty: amount,
    value: amount,
    cost_method: z.string(),
});

export const landedCostHeadSchema = z.looseObject({
    id,
    number: z.string().nullish(),
    cost_date: z.string(),
    status: z.string(),
    description: z.string(),
    purchase_invoice_id: nullableId,
    purchase_invoice_number: z.string().nullish(),
    entry_id: nullableId,
    amount_total: amount,
    receipt_count: z.number(),
});

export const landedCostSchema = landedCostHeadSchema.extend({
    lines: z.array(
        z.looseObject({
            id,
            description: z.string(),
            amount,
            split_method: z.string(),
            account_id: nullableId,
        }),
    ),
    receipts: z.array(receiptSchema),
    adjustments: z.array(
        z.looseObject({
            cost_line: z.string(),
            movement_id: id,
            product_name: z.string(),
            quantity: amount,
            former_cost: amount,
            additional_cost: amount,
        }),
    ),
});

export const reportSchema = z.looseObject({
    as_of: z.string(),
    start_date: z.string().nullish(),
    rows: z.array(
        z.looseObject({
            product_id: id,
            product_name: z.string(),
            category_name: z.string(),
            cost_method: z.string(),
            quantity: amount,
            value: amount,
            unit_value: amount,
            stock_quantity: amount,
            locations: z.array(
                z.looseObject({
                    warehouse_name: z.string(),
                    quantity: amount,
                    value: amount,
                }),
            ),
        }),
    ),
    categories: z.array(
        z.looseObject({
            name: z.string(),
            valuation: z.string(),
            value: amount,
        }),
    ),
    total: amount,
    accounts: z.array(
        z.looseObject({
            account_id: id,
            account_code: z.string(),
            account_name: z.string(),
            book_balance: amount,
            valuation: amount,
            difference: amount,
            periodic: z.boolean(),
        }),
    ),
    warnings: z.array(z.string()),
    failures: z.array(
        z.looseObject({
            kind: z.string(),
            product_name: z.string(),
            date: z.string(),
            error: z.string(),
        }),
    ),
});

export const openingSchema = z.looseObject({
    product_id: id,
    product_name: z.string(),
    quantity: amount,
    cost: amount,
    already_opened: z.boolean(),
});

export const closingSchema = z.looseObject({
    closing_date: z.string(),
    stock_value: amount,
    booked_before: amount,
    entry_id: nullableId,
});

export const runResultSchema = z.looseObject({
    valued: z.number(),
    posted: z.number(),
    waiting: z.number(),
});

export const todoCountSchema = z.looseObject({
    pending_movements: z.number(),
    waiting_entries: z.number(),
    failed: z.number(),
});

const response = <T extends z.ZodType>(data: T) =>
    schemaGuard(successResponseSchema(data));

export const isSettings = response(settingsSchema);
export const isCategories = response(z.array(categorySchema));
export const isCategory = response(categorySchema);
export const isProducts = response(z.array(productSchema));
export const isProduct = response(productSchema);
export const isLayers = response(z.array(layerSchema));
export const isReceipts = response(z.array(receiptSchema));
export const isLandedCosts = response(z.array(landedCostHeadSchema));
export const isLandedCost = response(landedCostSchema);
export const isReport = response(reportSchema);
export const isOpening = response(z.array(openingSchema));
export const isClosings = response(z.array(closingSchema));
export const isRunResult = response(runResultSchema);
export const isTodoCount = response(todoCountSchema);
export const isAny = response(z.unknown());
export const isFieldErrors = schemaGuard(z.record(z.string(), z.string()));

export type Settings = z.infer<typeof settingsSchema>;
export type Category = z.infer<typeof categorySchema>;
export type ProductValuation = z.infer<typeof productSchema>;
export type Layer = z.infer<typeof layerSchema>;
export type Receipt = z.infer<typeof receiptSchema>;
export type LandedCostHead = z.infer<typeof landedCostHeadSchema>;
export type LandedCost = z.infer<typeof landedCostSchema>;
export type ValuationReport = z.infer<typeof reportSchema>;
export type OpeningLine = z.infer<typeof openingSchema>;
export type Closing = z.infer<typeof closingSchema>;

export interface CategoryInput {
    id: string | null;
    name: string;
    cost_method: string;
    valuation: string;
    stock_account_id: string | null;
    input_account_id: string | null;
    output_account_id: string | null;
    is_default: boolean;
}

export interface LandedCostLineInput {
    description: string;
    amount: string;
    split_method: string;
    account_id: string | null;
}

export interface LandedCostInput {
    id: string | null;
    cost_date: string;
    description: string;
    purchase_invoice_id: string | null;
    lines: LandedCostLineInput[];
    receipts: string[];
}
