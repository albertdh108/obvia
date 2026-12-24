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
const nullableDate = z.string().nullish();

/** Odoo's statuses: Draft, Running, Paused, Closed, Cancelled. */
export const ASSET_STATUSES = [
    "draft",
    "open",
    "paused",
    "close",
    "cancelled",
] as const;
export const METHODS = [
    "linear",
    "degressive",
    "degressive_then_linear",
] as const;
export const PRORATA = ["daily", "none"] as const;

export const templateSchema = z.looseObject({
    key: z.string(),
    name_nl: z.string(),
    name_fr: z.string(),
    asset: z.string(),
    depreciation: z.string(),
    expense: z.string(),
    years: z.number(),
});

export const settingsSchema = z.looseObject({
    expense_threshold: amount,
    auto_post: z.boolean(),
    journal_id: nullableId,
    gain_account_id: nullableId,
    loss_account_id: nullableId,
    templates: z.array(templateSchema),
});

export const modelSchema = z.looseObject({
    id,
    name: z.string(),
    method: z.string(),
    method_number: z.number(),
    method_period: z.number(),
    degressive_factor: amount,
    prorata: z.string(),
    asset_account_id: id,
    depreciation_account_id: id,
    expense_account_id: id,
    journal_id: nullableId,
    auto_create: z.boolean(),
    active: z.boolean(),
    asset_count: z.number(),
});

export const assetRowSchema = z.looseObject({
    id,
    name: z.string(),
    model_name: z.string().nullish(),
    status: z.string(),
    disposal: z.string().nullish(),
    acquisition_date: z.string(),
    original_value: amount,
    depreciated: amount,
    book_value: amount,
    next_date: nullableDate,
    next_amount: amount.nullish(),
});

export const boardLineSchema = z.looseObject({
    line_no: z.number(),
    period_start: z.string(),
    line_date: z.string(),
    amount,
    cumulative: amount,
    book_value: amount,
    entry_id: nullableId,
    entry_number: z.string().nullish(),
});

export const assetSchema = z.looseObject({
    id,
    name: z.string(),
    model_id: nullableId,
    status: z.string(),
    disposal: z.string().nullish(),
    acquisition_date: z.string(),
    prorata_date: z.string(),
    end_date: nullableDate,
    original_value: amount,
    salvage_value: amount,
    already_depreciated: amount,
    depreciated_until: nullableDate,
    method: z.string(),
    method_number: z.number(),
    method_period: z.number(),
    degressive_factor: amount,
    prorata: z.string(),
    asset_account_id: id,
    depreciation_account_id: id,
    expense_account_id: id,
    journal_id: nullableId,
    purchase_invoice_id: nullableId,
    paused_on: nullableDate,
    disposal_date: nullableDate,
    sale_amount: amount.nullish(),
    sale_invoice_id: nullableId,
    disposal_entry_id: nullableId,
    note: z.string(),
    depreciated: amount,
    book_value: amount,
    lines: z.array(boardLineSchema),
    modifications: z.array(
        z.looseObject({
            modify_date: z.string(),
            kind: z.string(),
            old_value: amount.nullish(),
            new_value: amount.nullish(),
            old_end_date: nullableDate,
            new_end_date: nullableDate,
            note: z.string(),
        }),
    ),
    rule_problems: z.array(z.string()),
});

export const candidateSchema = z.looseObject({
    line_id: id,
    purchase_invoice_id: id,
    supplier_number: z.string(),
    supplier_name: z.string(),
    invoice_date: z.string(),
    description: z.string(),
    value: amount,
    account_code: z.string(),
    model_id: id,
    model_name: z.string(),
    below_threshold: z.boolean(),
});

const registerAmounts = {
    gross_start: amount,
    additions: amount,
    disposals: amount,
    gross_end: amount,
    depreciation_start: amount,
    depreciation_year: amount,
    depreciation_removed: amount,
    depreciation_end: amount,
    book_end: amount,
};

export const registerSchema = z.looseObject({
    date_from: z.string(),
    date_to: z.string(),
    rows: z.array(
        z.looseObject({
            asset_id: id,
            name: z.string(),
            model_name: z.string(),
            acquisition_date: z.string(),
            status: z.string(),
            ...registerAmounts,
        }),
    ),
    total: z.looseObject(registerAmounts),
});

export const todoSchema = z.looseObject({
    to_confirm: z.number(),
    due_lines: z.number(),
    purchase_lines: z.number(),
});

export const postResultSchema = z.looseObject({
    posted: z.number(),
    blocked: z.array(z.string()),
});

const response = <T extends z.ZodType>(data: T) =>
    schemaGuard(successResponseSchema(data));

export const isSettings = response(settingsSchema);
export const isModels = response(z.array(modelSchema));
export const isModel = response(modelSchema);
export const isAssets = response(z.array(assetRowSchema));
export const isAsset = response(assetSchema);
export const isCandidates = response(z.array(candidateSchema));
export const isRegister = response(registerSchema);
export const isTodo = response(todoSchema);
export const isPostResult = response(postResultSchema);
export const isAny = response(z.unknown());
export const isFieldErrors = schemaGuard(z.record(z.string(), z.string()));

export type AssetSettings = z.infer<typeof settingsSchema>;
export type AssetModel = z.infer<typeof modelSchema>;
export type AssetRow = z.infer<typeof assetRowSchema>;
export type Asset = z.infer<typeof assetSchema>;
export type Candidate = z.infer<typeof candidateSchema>;
export type Register = z.infer<typeof registerSchema>;
export type AssetTodo = z.infer<typeof todoSchema>;

export interface ModelInput {
    id: string | null;
    name: string;
    method: string;
    method_number: number;
    method_period: number;
    degressive_factor: string;
    prorata: string;
    asset_account_id: string;
    depreciation_account_id: string;
    expense_account_id: string;
    journal_id: string | null;
    auto_create: boolean;
    active: boolean;
}

export interface AssetInput {
    id: string | null;
    name: string;
    model_id: string | null;
    acquisition_date: string;
    prorata_date: string | null;
    original_value: string;
    salvage_value: string;
    already_depreciated: string;
    depreciated_until: string | null;
    method: string;
    method_number: number;
    method_period: number;
    degressive_factor: string;
    prorata: string;
    asset_account_id: string;
    depreciation_account_id: string;
    expense_account_id: string;
    journal_id: string | null;
    note: string;
}
