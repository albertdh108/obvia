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
import {
    type PurchaseInvoiceUserInput,
    isAnySuccessResponse,
    isPurchaseInvoiceError,
    isPurchaseInvoiceListResponse,
    isPurchaseInvoiceResponse,
    isSavedPurchaseResponse,
} from "./schemas";

const BASE = "/api/purchase_invoices";

const isFile = (data: unknown): data is Uint8Array<ArrayBuffer> =>
    data instanceof Uint8Array;

export function get(uuid: string, token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isPurchaseInvoiceResponse,
    });
}

export function list(
    query: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(query ? `${BASE}/list?q=${query}` : `${BASE}/list`, {
        method: "GET",
        token,
        signal,
        guard: isPurchaseInvoiceListResponse,
    });
}

/** Creates a draft (no id) or updates one. */
export function save(
    input: PurchaseInvoiceUserInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(input.id ? `${BASE}/update` : `${BASE}/create`, {
        method: input.id ? "PUT" : "POST",
        token,
        signal,
        guard: isSavedPurchaseResponse,
        formErrorGuard: isPurchaseInvoiceError,
        body: input,
    });
}

export function remove(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/delete?uuid=${uuid}`, {
        method: "DELETE",
        token,
        signal,
        guard: isAnySuccessResponse,
    });
}

export function finalize(
    id: string,
    updated_at: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/finalize`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        formErrorGuard: isPurchaseInvoiceError,
        body: { id, updated_at },
    });
}

export function credit(id: string, token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/credit`, {
        method: "POST",
        token,
        signal,
        guard: isSavedPurchaseResponse,
        body: { id },
    });
}

/** Uploads one file to a draft purchase invoice (multipart). */
export async function uploadAttachment(
    purchaseInvoiceId: string,
    file: File,
    token: string | null,
): Promise<{ ok: boolean; message: string | null }> {
    const form = new FormData();
    form.append("purchase_invoice_id", purchaseInvoiceId);
    form.append("file", file, file.name);
    const response = await fetch(`${BASE}/attachments/upload`, {
        method: "POST",
        headers: token ? { Authorization: `Bearer ${token}` } : {},
        body: form,
    });
    if (response.ok) return { ok: true, message: null };
    try {
        const body = (await response.json()) as {
            error?: { message?: string };
        };
        return { ok: false, message: body.error?.message ?? null };
    } catch {
        return { ok: false, message: null };
    }
}

export function getAttachment(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/attachments/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isFile,
    });
}

export function removeAttachment(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/attachments/delete?uuid=${uuid}`, {
        method: "DELETE",
        token,
        signal,
        guard: isAnySuccessResponse,
    });
}
