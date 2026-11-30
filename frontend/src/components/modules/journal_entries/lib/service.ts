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
    type EntryUserInput,
    isAnySuccessResponse,
    isEntryError,
    isEntryListResponse,
    isEntryResponse,
    isSavedEntryResponse,
} from "./schemas";

const BASE = "/api/journal_entries";

export function get(uuid: string, token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isEntryResponse,
    });
}

export function list(
    query: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        query === null ? `${BASE}/list` : `${BASE}/list?q=${query}`,
        { method: "GET", token, signal, guard: isEntryListResponse },
    );
}

/** Creates a draft, or replaces a draft (and its lines) when it has an id. */
export function save(
    input: EntryUserInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(input.id ? `${BASE}/update` : `${BASE}/create`, {
        method: input.id ? "PUT" : "POST",
        token,
        signal,
        guard: isSavedEntryResponse,
        formErrorGuard: isEntryError,
        body: input,
    });
}

export function deleteItem(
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

/**
 * Posts a draft. `updatedAt` is the version the user saw: when the draft
 * changed since, the server answers 409 and nothing is posted.
 */
export function post(
    id: string,
    updatedAt: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/post`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        formErrorGuard: isEntryError,
        body: { id, updated_at: updatedAt },
    });
}

export function reverse(
    id: string,
    entryDate: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/reverse`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        formErrorGuard: isEntryError,
        body: { id, entry_date: entryDate },
    });
}
