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
import {
    isAnyResponse,
    isCountResponse,
    isCustomerDetailResponse,
    isFieldErrors,
    isLevelsResponse,
    isOverviewResponse,
    isSentResponse,
    isSettingsResponse,
} from "./schemas";

const BASE = "/api/followup";

type Token = string | null;

const isPdf = (data: unknown): data is Uint8Array<ArrayBuffer> =>
    data instanceof Uint8Array;

const isFileAnswer = (value: unknown): value is FileAnswer =>
    typeof value === "object" &&
    value !== null &&
    (value as FileAnswer).blob instanceof Blob;

/** The customers with overdue items; `status` "all" lists every one. */
export function overview(status: string, token: Token, signal?: AbortSignal) {
    const query = status === "" ? "" : `?status=${encodeURIComponent(status)}`;
    return apiRequest(`${BASE}/overview${query}`, {
        token,
        signal,
        guard: isOverviewResponse,
    });
}

export function overviewCsv(
    status: string,
    token: Token,
    signal?: AbortSignal,
) {
    const query = status === "" ? "" : `?status=${encodeURIComponent(status)}`;
    return apiRequest(`${BASE}/overview_csv${query}`, {
        token,
        signal,
        file: true,
        guard: isFileAnswer,
    });
}

export function count(token: Token, signal?: AbortSignal) {
    return apiRequest(`${BASE}/count`, {
        token,
        signal,
        guard: isCountResponse,
    });
}

export function customer(id: string, token: Token, signal?: AbortSignal) {
    return apiRequest(`${BASE}/customer?uuid=${encodeURIComponent(id)}`, {
        token,
        signal,
        guard: isCustomerDetailResponse,
    });
}

/** The report as it would be sent now. */
export function preview(id: string, token: Token, signal?: AbortSignal) {
    return apiRequest(`${BASE}/preview?uuid=${encodeURIComponent(id)}`, {
        token,
        signal,
        guard: isPdf,
    });
}

/** The letter of a follow-up sent earlier. */
export function letter(id: string, token: Token, signal?: AbortSignal) {
    return apiRequest(`${BASE}/pdf?uuid=${encodeURIComponent(id)}`, {
        token,
        signal,
        guard: isPdf,
    });
}

export function send(
    input: { customer_id: string; channel: "email" | "letter"; to?: string },
    token: Token,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/send`, {
        method: "POST",
        token,
        signal,
        body: input,
        guard: isSentResponse,
        formErrorGuard: isFieldErrors,
    });
}

function post(path: string, body: unknown, token: Token, signal?: AbortSignal) {
    return apiRequest(`${BASE}/${path}`, {
        method: "POST",
        token,
        signal,
        body,
        guard: isAnyResponse,
        formErrorGuard: isFieldErrors,
    });
}

export const postpone = (
    input: { customer_id: string; until: string | null },
    token: Token,
    signal?: AbortSignal,
) => post("postpone", input, token, signal);

export const exclude = (
    input: { customer_id: string; excluded: boolean; note?: string },
    token: Token,
    signal?: AbortSignal,
) => post("exclude", input, token, signal);

export const note = (
    input: { customer_id: string; note: string },
    token: Token,
    signal?: AbortSignal,
) => post("note", input, token, signal);

export const block = (
    input: { target: string; id: string; blocked: boolean; note: string },
    token: Token,
    signal?: AbortSignal,
) => post("block", input, token, signal);

export const interestInvoice = (
    input: { customer_id: string; tax_id: string },
    token: Token,
    signal?: AbortSignal,
) => post("interest_invoice", input, token, signal);

export function levels(token: Token, signal?: AbortSignal) {
    return apiRequest(`${BASE}/levels`, {
        token,
        signal,
        guard: isLevelsResponse,
    });
}

export interface LevelInput {
    id: string | null;
    days: number;
    send_email: boolean;
    print_letter: boolean;
    automatic: boolean;
    add_interest: boolean;
    names: Record<string, string>;
    texts: Record<string, string>;
}

export function saveLevels(
    levels: LevelInput[],
    token: Token,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/levels`, {
        method: "PUT",
        token,
        signal,
        body: { levels },
        guard: isLevelsResponse,
        formErrorGuard: isFieldErrors,
    });
}

export function settings(token: Token, signal?: AbortSignal) {
    return apiRequest(`${BASE}/settings`, {
        token,
        signal,
        guard: isSettingsResponse,
    });
}

export function saveSettings(
    input: {
        automatic: boolean;
        tolerance: string;
        consumer_damages_clause: boolean;
    },
    token: Token,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/settings`, {
        method: "PUT",
        token,
        signal,
        body: input,
        guard: isSettingsResponse,
        formErrorGuard: isFieldErrors,
    });
}
