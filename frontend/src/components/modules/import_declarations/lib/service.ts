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
    type ImportDeclarationInput,
    isAnySuccessResponse,
    isImportDeclarationError,
    isImportDeclarationListResponse,
    isImportDeclarationResponse,
} from "./schemas";

const BASE = "/api/import_declarations";

export function get(uuid: string, token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isImportDeclarationResponse,
    });
}

/** All declarations, or those of one purchase invoice. */
export function list(
    purchaseInvoiceId: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    const query = purchaseInvoiceId
        ? `?purchase_invoice_id=${purchaseInvoiceId}`
        : "";
    return apiRequest(`${BASE}/list${query}`, {
        method: "GET",
        token,
        signal,
        guard: isImportDeclarationListResponse,
    });
}

/** Creates a draft (no id) or updates one. */
export function save(
    input: ImportDeclarationInput,
    token: string | null,
    signal?: AbortSignal,
) {
    const { deferred, ...rest } = input;
    return apiRequest(input.id ? `${BASE}/update` : `${BASE}/create`, {
        method: input.id ? "PUT" : "POST",
        token,
        signal,
        guard: isImportDeclarationResponse,
        formErrorGuard: isImportDeclarationError,
        // Left out: the server takes the company's setting.
        body: deferred === null ? rest : { ...rest, deferred },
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
        guard: isImportDeclarationResponse,
        formErrorGuard: isImportDeclarationError,
        body: { id, updated_at },
    });
}
