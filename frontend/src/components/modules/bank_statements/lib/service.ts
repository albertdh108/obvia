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
import type { ApiErrorBody, ApiResult } from "@/lib/api/types";
import {
    type AllocationTarget,
    importedIds,
    isAllocationError,
    isAnySuccessResponse,
    isImportResponse,
    isOpenDocumentsResponse,
    isStatementListResponse,
    isStatementResponse,
    type Suggestion,
} from "./schemas";

const BASE = "/api/bank_statements";

export function get(uuid: string, token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isStatementResponse,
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
        guard: isStatementListResponse,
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

/** Posts a draft statement in its bank journal. */
export function post(
    id: string,
    updated_at: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/post`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        body: { id, updated_at },
    });
}

export interface AllocationInput {
    line_id: string;
    target: AllocationTarget;
    target_id: string;
    /** "123.45", the sign of the line. */
    amount: string;
    /** "" when there is none. */
    customer_id: string;
}

export function allocate(
    input: AllocationInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/lines/allocate`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        formErrorGuard: isAllocationError,
        body: { ...input },
    });
}

export function unallocate(
    allocation_id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/lines/unallocate`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        body: { allocation_id },
    });
}

/**
 * Accepts suggestion `index` of a line. The suggestion goes along: the
 * server refuses (409) when it is no longer the same.
 */
export function acceptSuggestion(
    line_id: string,
    index: number,
    suggestion: Suggestion,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/lines/accept_suggestion`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        // The server reads every field as text.
        body: {
            line_id,
            index: String(index),
            target: suggestion.target,
            target_id: suggestion.target_id ?? "",
            amount: suggestion.amount,
        },
    });
}

/** Open invoices (money in) or purchase invoices (money out). */
export function openDocuments(
    direction: "in" | "out",
    customer_id: string,
    q: string,
    token: string | null,
    signal?: AbortSignal,
) {
    const params = new URLSearchParams({ direction, customer_id, q });
    return apiRequest(`${BASE}/open_documents?${params.toString()}`, {
        method: "GET",
        token,
        signal,
        guard: isOpenDocumentsResponse,
    });
}

/** Import errors come as `fields.file` (wrong file, unknown IBAN, already read). */
interface ImportFieldErrors {
    file?: string;
}

const isImportFieldErrors = (value: unknown): value is ImportFieldErrors =>
    typeof value === "object" &&
    value !== null &&
    ["undefined", "string"].includes(typeof (value as { file?: unknown }).file);

/** Puts the file error in the message, which the toast shows. */
function importErrorBody(body: unknown): ApiErrorBody<never> | undefined {
    if (!isApiErrorBody(body, isImportFieldErrors)) return undefined;
    return {
        error: { message: body.error.fields?.file ?? body.error.message },
    };
}

/**
 * Uploads a CODA file (multipart; apiRequest only sends JSON). Returns the
 * ids of the statements it created.
 */
export async function importCoda(
    file: File,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<string[]>> {
    const form = new FormData();
    form.append("file", file, file.name);
    let response: Response;
    let body: unknown;
    try {
        response = await fetch(`${BASE}/import`, {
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
    try {
        body = await response.json();
    } catch {
        body = undefined;
    }
    if (response.ok) {
        return {
            kind: "success",
            status: response.status,
            data: isImportResponse(body) ? importedIds(body.data) : [],
        };
    }
    return {
        kind: "http_error",
        status: response.status,
        body: importErrorBody(body),
    };
}
