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

import { apiRequest } from "@/lib/api/request";
import { createApiThunk } from "@/lib/api/api_thunk";
import * as s from "./schemas";

type Guard<T> = (data: unknown) => data is T;
type Token = string | null;

const isPdf = (data: unknown): data is Uint8Array<ArrayBuffer> =>
    data instanceof Uint8Array;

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

const O = "/api/purchase_orders";
const R = "/api/purchase_receipts";
const P = "/api/supplier_prices";
const q = (value: string) => encodeURIComponent(value);
const listPath = (base: string, query: string | null) =>
    query === null ? `${base}/list` : `${base}/list?q=${query}`;

export const listOrders = createApiThunk(
    "purchaseOrders/list",
    (a: { query: string | null }, token, signal) =>
        get(listPath(O, a.query), s.isOrderPage)(token, signal),
);
export const getOrder = createApiThunk(
    "purchaseOrders/get",
    (a: { uuid: string }, token, signal) =>
        get(`${O}/get?uuid=${q(a.uuid)}`, s.isOrder)(token, signal),
);
export const saveOrder = createApiThunk(
    "purchaseOrders/save",
    (a: { input: s.OrderInput }, token, signal) =>
        a.input.id
            ? send("PUT", `${O}/update`, a.input, s.isOrder)(token, signal)
            : send("POST", `${O}/create`, a.input, s.isOrder)(token, signal),
);

/** The steps of an order that take `{ id }` (or `{ id, updated_at }`). */
export type OrderStep =
    "delete" | "confirm" | "approve" | "cancel" | "draft" | "lock" | "unlock";

export const orderStep = createApiThunk(
    "purchaseOrders/step",
    (a: { step: OrderStep; id: string; updated_at?: string }, token, signal) =>
        send(
            "POST",
            `${O}/${a.step}`,
            { id: a.id, updated_at: a.updated_at },
            a.step === "delete" ? s.isAny : s.isOrder,
        )(token, signal),
);
export const printOrder = createApiThunk(
    "purchaseOrders/print",
    (a: { uuid: string }, token, signal) =>
        apiRequest(`${O}/print?uuid=${q(a.uuid)}`, {
            token,
            signal,
            guard: isPdf,
        }),
);
export const sendOrder = createApiThunk(
    "purchaseOrders/send",
    (a: { id: string; to: string }, token, signal) =>
        send("POST", `${O}/send`, a, s.isOrder)(token, signal),
);
export const toReceipt = createApiThunk(
    "purchaseOrders/toReceipt",
    (a: { id: string }, token, signal) =>
        send("POST", `${O}/to_receipt`, a, s.isReceipt)(token, signal),
);
export const toBill = createApiThunk(
    "purchaseOrders/toBill",
    (a: { id: string }, token, signal) =>
        send("POST", `${O}/to_bill`, a, s.isCreated)(token, signal),
);
export const linkBill = createApiThunk(
    "purchaseOrders/linkBill",
    (
        a: {
            purchase_order_id: string;
            purchase_invoice_id: string;
            lines: { line_id: string; purchase_order_line_id: string | null }[];
        },
        token,
        signal,
    ) => send("POST", `${O}/link_bill`, a, s.isBillMatch)(token, signal),
);
export const unlinkBill = createApiThunk(
    "purchaseOrders/unlinkBill",
    (a: { id: string }, token, signal) =>
        send("POST", `${O}/unlink_bill`, a, s.isBillMatch)(token, signal),
);
export const billMatch = createApiThunk(
    "purchaseOrders/billMatch",
    (a: { uuid: string }, token, signal) =>
        get(`${O}/bill_match?uuid=${q(a.uuid)}`, s.isBillMatch)(token, signal),
);
export const vendorPrice = createApiThunk(
    "purchaseOrders/vendorPrice",
    (
        a: {
            supplier_id: string;
            product_id: string;
            quantity: string;
            date: string;
        },
        token,
        signal,
    ) =>
        get(
            `${O}/vendor_price?supplier_id=${q(a.supplier_id)}&product_id=${q(a.product_id)}&quantity=${q(a.quantity)}&date=${q(a.date)}`,
            s.isPriceProposal,
        )(token, signal),
);
export const orderCounts = createApiThunk(
    "purchaseOrders/count",
    (_a: object, token, signal) => get(`${O}/count`, s.isCounts)(token, signal),
);
export const settings = createApiThunk(
    "purchaseOrders/settings",
    (_a: object, token, signal) =>
        get(`${O}/settings`, s.isSettings)(token, signal),
);
export const saveSettings = createApiThunk(
    "purchaseOrders/saveSettings",
    (a: { input: Omit<s.PurchaseSettings, "updated_at"> }, token, signal) =>
        send("PUT", `${O}/settings`, a.input, s.isSettings)(token, signal),
);

export const listPrices = createApiThunk(
    "purchaseOrders/prices",
    (_a: object, token, signal) =>
        get(`${P}/list`, s.isSupplierPrices)(token, signal),
);
export const savePrice = createApiThunk(
    "purchaseOrders/savePrice",
    (a: { input: Record<string, unknown> }, token, signal) =>
        send("POST", `${P}/save`, a.input, s.isSupplierPrice)(token, signal),
);
export const deletePrice = createApiThunk(
    "purchaseOrders/deletePrice",
    (a: { id: string }, token, signal) =>
        send("POST", `${P}/delete`, a, s.isAny)(token, signal),
);

export const listReceipts = createApiThunk(
    "purchaseReceipts/list",
    (a: { query: string | null }, token, signal) =>
        get(listPath(R, a.query), s.isReceiptPage)(token, signal),
);
export const getReceipt = createApiThunk(
    "purchaseReceipts/get",
    (a: { uuid: string }, token, signal) =>
        get(`${R}/get?uuid=${q(a.uuid)}`, s.isReceipt)(token, signal),
);
export const updateReceipt = createApiThunk(
    "purchaseReceipts/update",
    (
        a: {
            input: {
                id: string;
                updated_at: string;
                warehouse_id: string | null;
                planned_date: string;
                notes: string;
                lines: { id: string; quantity: string }[];
            };
        },
        token,
        signal,
    ) => send("PUT", `${R}/update`, a.input, s.isReceipt)(token, signal),
);
export const validateReceipt = createApiThunk(
    "purchaseReceipts/validate",
    (
        a: { id: string; updated_at: string; backorder: boolean },
        token,
        signal,
    ) => send("POST", `${R}/validate`, a, s.isReceipt)(token, signal),
);
export const returnReceipt = createApiThunk(
    "purchaseReceipts/return",
    (a: { id: string }, token, signal) =>
        send("POST", `${R}/return`, a, s.isReceipt)(token, signal),
);
export const deleteReceipt = createApiThunk(
    "purchaseReceipts/delete",
    (a: { id: string }, token, signal) =>
        send("POST", `${R}/delete`, a, s.isAny)(token, signal),
);
export const printReceipt = createApiThunk(
    "purchaseReceipts/print",
    (a: { uuid: string }, token, signal) =>
        apiRequest(`${R}/print?uuid=${q(a.uuid)}`, {
            token,
            signal,
            guard: isPdf,
        }),
);
export const receiptCounts = createApiThunk(
    "purchaseReceipts/count",
    (_a: object, token, signal) => get(`${R}/count`, s.isAny)(token, signal),
);
