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

import { currentLocale } from "@/i18n";
import { apiRequest, isApiErrorBody } from "@/lib/api/request";
import type { ApiResult } from "@/lib/api/types";
import {
    type PurchaseInvoiceUserInput,
    isAnySuccessResponse,
    isPurchaseInvoiceError,
    isPurchaseInvoiceListResponse,
    isPurchaseInvoiceResponse,
    isSavedPurchaseResponse,
} from "./schemas";

const BASE = "/api/purchase_invoices";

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
        // The server reads every field as text, the flag as "true"/"false";
        // empty: the server decides.
        body: {
            ...input,
            reverse_charge:
                input.reverse_charge === null
                    ? ""
                    : String(input.reverse_charge),
        },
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

/** A draft credit note; `supplier_number` is the number of the supplier's credit note. */
export function credit(
    id: string,
    supplier_number: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/credit`, {
        method: "POST",
        token,
        signal,
        guard: isSavedPurchaseResponse,
        formErrorGuard: isPurchaseInvoiceError,
        body: { id, supplier_number },
    });
}

/** The JSON error body of a failed upload or download, if there is one. */
async function errorBody(response: Response) {
    try {
        const body: unknown = await response.json();
        return isApiErrorBody(body, noFieldErrors) ? body : undefined;
    } catch {
        return undefined;
    }
}

const noFieldErrors = (_value: unknown): _value is never => false;

/**
 * Uploads one file to a draft purchase invoice (multipart; apiRequest only
 * sends JSON).
 */
export async function uploadAttachment(
    purchaseInvoiceId: string,
    file: File,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<true>> {
    const form = new FormData();
    form.append("purchase_invoice_id", purchaseInvoiceId);
    form.append("file", file, file.name);
    let response: Response;
    try {
        response = await fetch(`${BASE}/attachments/upload`, {
            method: "POST",
            headers: {
                Accept: "application/json",
                "Accept-Language": currentLocale(),
                ...(token ? { Authorization: `Bearer ${token}` } : {}),
            },
            body: form,
            signal,
        });
    } catch {
        return signal?.aborted
            ? { kind: "aborted" }
            : { kind: "network_error", offline: !navigator.onLine };
    }
    if (response.ok)
        return { kind: "success", status: response.status, data: true };
    return {
        kind: "http_error",
        status: response.status,
        body: await errorBody(response),
    };
}

/** Downloads an attachment as it was uploaded (PDF or image). */
export async function getAttachment(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<Blob>> {
    let response: Response;
    try {
        response = await fetch(`${BASE}/attachments/get?uuid=${uuid}`, {
            method: "GET",
            headers: {
                "Accept-Language": currentLocale(),
                ...(token ? { Authorization: `Bearer ${token}` } : {}),
            },
            signal,
        });
        if (response.ok) {
            return {
                kind: "success",
                status: response.status,
                data: await response.blob(),
            };
        }
    } catch {
        return signal?.aborted
            ? { kind: "aborted" }
            : { kind: "network_error", offline: !navigator.onLine };
    }
    return {
        kind: "http_error",
        status: response.status,
        body: await errorBody(response),
    };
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
