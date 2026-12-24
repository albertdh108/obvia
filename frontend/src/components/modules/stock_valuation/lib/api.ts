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

import { apiRequest, type FileAnswer } from "@/lib/api/request";
import { createApiThunk } from "@/lib/api/api_thunk";
import * as s from "./schemas";

type Guard<T> = (data: unknown) => data is T;

type Token = string | null;

const isPdf = (data: unknown): data is Uint8Array<ArrayBuffer> =>
    data instanceof Uint8Array;

const isFileAnswer = (value: unknown): value is FileAnswer =>
    typeof value === "object" &&
    value !== null &&
    (value as FileAnswer).blob instanceof Blob;

function get<T>(path: string, guard: Guard<T>) {
    return (token: Token, signal?: AbortSignal) =>
        apiRequest(path, { token, signal, guard });
}

function send<T>(
    method: "POST" | "PUT",
    path: string,
    body: unknown,
    guard: Guard<T>,
) {
    return (token: Token, signal?: AbortSignal) =>
        apiRequest(path, {
            method,
            token,
            signal,
            body,
            guard,
            formErrorGuard: s.isFieldErrors,
        });
}

const V = "/api/stock_valuation";
const L = "/api/landed_costs";
const q = (value: string) => encodeURIComponent(value);

export const settings = createApiThunk(
    "stockValuation/settings",
    (_a: object, token, signal) =>
        get(`${V}/settings`, s.isSettings)(token, signal),
);
export const saveSettings = createApiThunk(
    "stockValuation/saveSettings",
    (
        a: { start_date: string | null; journal_id: string | null },
        token,
        signal,
    ) => send("PUT", `${V}/settings`, a, s.isSettings)(token, signal),
);
export const categories = createApiThunk(
    "stockValuation/categories",
    (_a: object, token, signal) =>
        get(`${V}/categories`, s.isCategories)(token, signal),
);
export const saveCategory = createApiThunk(
    "stockValuation/saveCategory",
    (a: { input: s.CategoryInput }, token, signal) =>
        send("POST", `${V}/categories`, a.input, s.isCategory)(token, signal),
);
export const deleteCategory = createApiThunk(
    "stockValuation/deleteCategory",
    (a: { id: string }, token, signal) =>
        send("POST", `${V}/categories/delete`, a, s.isAny)(token, signal),
);
export const products = createApiThunk(
    "stockValuation/products",
    (_a: object, token, signal) =>
        get(`${V}/products`, s.isProducts)(token, signal),
);
export const saveProduct = createApiThunk(
    "stockValuation/saveProduct",
    (
        a: {
            product_id: string;
            category_id: string | null;
            cost: string;
            weight: string;
            volume: string;
        },
        token,
        signal,
    ) => send("PUT", `${V}/products`, a, s.isProduct)(token, signal),
);
export const layers = createApiThunk(
    "stockValuation/layers",
    (a: { productId: string }, token, signal) =>
        get(`${V}/layers?product_id=${q(a.productId)}`, s.isLayers)(
            token,
            signal,
        ),
);
export const runNow = createApiThunk(
    "stockValuation/run",
    (_a: object, token, signal) =>
        send("POST", `${V}/run`, {}, s.isRunResult)(token, signal),
);
export const openingProposal = createApiThunk(
    "stockValuation/openingProposal",
    (_a: object, token, signal) =>
        get(`${V}/opening`, s.isOpening)(token, signal),
);
export const opening = createApiThunk(
    "stockValuation/opening",
    (
        a: {
            lines: {
                product_id: string;
                quantity: string;
                unit_cost: string;
            }[];
            book: boolean;
        },
        token,
        signal,
    ) => send("POST", `${V}/opening`, a, s.isAny)(token, signal),
);
export const priceDifference = createApiThunk(
    "stockValuation/priceDifference",
    (
        a: {
            layer_id: string;
            unit_cost: string;
            purchase_invoice_id: string | null;
            date: string;
        },
        token,
        signal,
    ) => send("POST", `${V}/price_difference`, a, s.isAny)(token, signal),
);
export const report = createApiThunk(
    "stockValuation/report",
    (a: { date: string }, token, signal) =>
        get(`${V}/report?date=${q(a.date)}`, s.isReport)(token, signal),
);
export const reportCsv = createApiThunk(
    "stockValuation/reportCsv",
    (a: { date: string }, token, signal) =>
        apiRequest(`${V}/report_csv?date=${q(a.date)}`, {
            token,
            signal,
            file: true,
            guard: isFileAnswer,
        }),
);
export const reportPdf = createApiThunk(
    "stockValuation/reportPdf",
    (a: { date: string }, token, signal) =>
        apiRequest(`${V}/report_pdf?date=${q(a.date)}`, {
            token,
            signal,
            guard: isPdf,
        }),
);
export const closings = createApiThunk(
    "stockValuation/closings",
    (_a: object, token, signal) =>
        get(`${V}/closings`, s.isClosings)(token, signal),
);
export const closing = createApiThunk(
    "stockValuation/closing",
    (a: { date: string }, token, signal) =>
        send("POST", `${V}/closing`, a, s.isAny)(token, signal),
);
export const count = createApiThunk(
    "stockValuation/count",
    (_a: object, token, signal) =>
        get(`${V}/count`, s.isTodoCount)(token, signal),
);
export const landedCosts = createApiThunk(
    "landedCosts/list",
    (_a: object, token, signal) =>
        get(`${L}/list`, s.isLandedCosts)(token, signal),
);
export const landedCost = createApiThunk(
    "landedCosts/get",
    (a: { id: string }, token, signal) =>
        get(`${L}/get?uuid=${q(a.id)}`, s.isLandedCost)(token, signal),
);
export const landedCostReceipts = createApiThunk(
    "landedCosts/receipts",
    (_a: object, token, signal) =>
        get(`${L}/receipts`, s.isReceipts)(token, signal),
);
export const saveLandedCost = createApiThunk(
    "landedCosts/save",
    (a: { input: s.LandedCostInput }, token, signal) =>
        send("POST", `${L}/save`, a.input, s.isLandedCost)(token, signal),
);
const landedAction = (action: "delete" | "cancel" | "validate") =>
    createApiThunk(
        `landedCosts/${action}`,
        (a: { id: string }, token, signal) =>
            send("POST", `${L}/${action}`, a, s.isAny)(token, signal),
    );
export const deleteLandedCost = landedAction("delete");
export const cancelLandedCost = landedAction("cancel");
export const validateLandedCost = landedAction("validate");
