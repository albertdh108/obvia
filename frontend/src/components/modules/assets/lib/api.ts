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

const isPdf = (data: unknown): data is Uint8Array<ArrayBuffer> =>
    data instanceof Uint8Array;

const isFileAnswer = (value: unknown): value is FileAnswer =>
    typeof value === "object" &&
    value !== null &&
    (value as FileAnswer).blob instanceof Blob;

const B = "/api/assets";
const q = (value: string) => encodeURIComponent(value);

function get<T>(
    path: string,
    guard: Guard<T>,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${B}/${path}`, { token, signal, guard });
}

function send<T>(
    method: "POST" | "PUT",
    path: string,
    body: unknown,
    guard: Guard<T>,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${B}/${path}`, {
        method,
        token,
        signal,
        body,
        guard,
        formErrorGuard: s.isFieldErrors,
    });
}

export const settings = createApiThunk(
    "assets/settings",
    (_a: object, token, signal) => get("settings", s.isSettings, token, signal),
);
export const saveSettings = createApiThunk(
    "assets/saveSettings",
    (
        a: {
            expense_threshold: string;
            auto_post: boolean;
            journal_id: string | null;
            gain_account_id: string | null;
            loss_account_id: string | null;
        },
        token,
        signal,
    ) => send("PUT", "settings", a, s.isSettings, token, signal),
);
export const models = createApiThunk(
    "assets/models",
    (_a: object, token, signal) => get("models", s.isModels, token, signal),
);
export const saveModel = createApiThunk(
    "assets/saveModel",
    (a: { input: s.ModelInput }, token, signal) =>
        send("POST", "models", a.input, s.isModel, token, signal),
);
export const deleteModel = createApiThunk(
    "assets/deleteModel",
    (a: { id: string }, token, signal) =>
        send("POST", "models/delete", a, s.isAny, token, signal),
);
export const modelFromTemplate = createApiThunk(
    "assets/modelFromTemplate",
    (a: { key: string }, token, signal) =>
        send("POST", "models/from_template", a, s.isModel, token, signal),
);
export const list = createApiThunk(
    "assets/list",
    (a: { status: string }, token, signal) =>
        get(`list?status=${q(a.status)}`, s.isAssets, token, signal),
);
export const asset = createApiThunk(
    "assets/get",
    (a: { id: string }, token, signal) =>
        get(`get?uuid=${q(a.id)}`, s.isAsset, token, signal),
);
export const save = createApiThunk(
    "assets/save",
    (a: { input: s.AssetInput }, token, signal) =>
        send("POST", "save", a.input, s.isAsset, token, signal),
);
export const remove = createApiThunk(
    "assets/delete",
    (a: { id: string }, token, signal) =>
        send("POST", "delete", a, s.isAny, token, signal),
);
export const confirm = createApiThunk(
    "assets/confirm",
    (a: { id: string }, token, signal) =>
        send("POST", "confirm", a, s.isAsset, token, signal),
);
export const pause = createApiThunk(
    "assets/pause",
    (a: { id: string; date: string }, token, signal) =>
        send("POST", "pause", a, s.isAsset, token, signal),
);
export const resume = createApiThunk(
    "assets/resume",
    (a: { id: string; date: string }, token, signal) =>
        send("POST", "resume", a, s.isAsset, token, signal),
);
export const postUntil = createApiThunk(
    "assets/postUntil",
    (a: { id: string | null; date: string }, token, signal) =>
        send("POST", "post_until", a, s.isPostResult, token, signal),
);
export const modify = createApiThunk(
    "assets/modify",
    (
        a: {
            id: string;
            date: string;
            new_value: string;
            method_number: number;
            counter_account_id: string | null;
            note: string;
        },
        token,
        signal,
    ) => send("POST", "modify", a, s.isAsset, token, signal),
);
export const dispose = createApiThunk(
    "assets/dispose",
    (
        a: {
            id: string;
            date: string;
            kind: "sold" | "disposed";
            sale_amount: string;
            sale_account_id: string | null;
            sale_invoice_id: string | null;
        },
        token,
        signal,
    ) => send("POST", "dispose", a, s.isAsset, token, signal),
);
export const purchaseLines = createApiThunk(
    "assets/purchaseLines",
    (_a: object, token, signal) =>
        get("purchase_lines", s.isCandidates, token, signal),
);
export const dismissPurchaseLine = createApiThunk(
    "assets/dismissPurchaseLine",
    (a: { line_id: string }, token, signal) =>
        send("POST", "purchase_lines/dismiss", a, s.isAny, token, signal),
);
export const fromPurchase = createApiThunk(
    "assets/fromPurchase",
    (a: { line_id: string; model_id: string | null }, token, signal) =>
        send("POST", "from_purchase", a, s.isAsset, token, signal),
);
const period = (a: { from: string; to: string }) =>
    `date_from=${q(a.from)}&date_to=${q(a.to)}`;
export const register = createApiThunk(
    "assets/register",
    (a: { from: string; to: string }, token, signal) =>
        get(`register?${period(a)}`, s.isRegister, token, signal),
);
export const registerCsv = createApiThunk(
    "assets/registerCsv",
    (a: { from: string; to: string }, token, signal) =>
        apiRequest(`${B}/register_csv?${period(a)}`, {
            token,
            signal,
            file: true,
            guard: isFileAnswer,
        }),
);
export const registerPdf = createApiThunk(
    "assets/registerPdf",
    (a: { from: string; to: string }, token, signal) =>
        apiRequest(`${B}/register_pdf?${period(a)}`, {
            token,
            signal,
            guard: isPdf,
        }),
);
export const count = createApiThunk(
    "assets/count",
    (_a: object, token, signal) => get("count", s.isTodo, token, signal),
);
