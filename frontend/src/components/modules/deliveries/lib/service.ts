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
    type DeliveryNoteInput,
    isAnySuccessResponse,
    isDeliveryNoteError,
    isDeliveryNoteListResponse,
    isDeliveryNoteResponse,
    isWarehouseListResponse,
} from "./schemas";

const BASE = "/api/delivery_notes";

const isPdf = (data: unknown): data is Uint8Array<ArrayBuffer> =>
    data instanceof Uint8Array;

export function getDeliveryNote(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isDeliveryNoteResponse,
    });
}

export function listDeliveryNotes(
    query: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        query === null ? `${BASE}/list` : `${BASE}/list?q=${query}`,
        { method: "GET", token, signal, guard: isDeliveryNoteListResponse },
    );
}

/** Saves a draft: warehouse, planned day, notes, quantities. */
export function updateDeliveryNote(
    input: DeliveryNoteInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/update`, {
        method: "PUT",
        token,
        signal,
        guard: isDeliveryNoteResponse,
        formErrorGuard: isDeliveryNoteError,
        body: input,
    });
}

export function deleteDeliveryNote(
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

/** Validates exactly the version read: the goods leave the warehouse. */
export function validateDeliveryNote(
    id: string,
    updatedAt: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/validate`, {
        method: "POST",
        token,
        signal,
        guard: isDeliveryNoteResponse,
        formErrorGuard: isDeliveryNoteError,
        body: { id, updated_at: updatedAt },
    });
}

/** Cancels a validated note: the goods go back into the warehouse. */
export function cancelDeliveryNote(
    id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/cancel`, {
        method: "POST",
        token,
        signal,
        guard: isDeliveryNoteResponse,
        body: { id },
    });
}

export function printDeliveryNote(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/print?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isPdf,
    });
}

/** The warehouses to deliver from (one large page). */
export function listWarehouses(token: string | null, signal?: AbortSignal) {
    return apiRequest(`/api/warehouses/list?q=paging:1-500`, {
        method: "GET",
        token,
        signal,
        guard: isWarehouseListResponse,
    });
}
