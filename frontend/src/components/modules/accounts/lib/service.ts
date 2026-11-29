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
    type AccountUserInput,
    isAccountError,
    isAccountListResponse,
    isAccountResponse,
    isAnySuccessResponse,
    isLoadTemplateResponse,
    isSelectListResponse,
} from "./schemas";

const BASE = "/api/accounts";

export function get(uuid: string, token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isAccountResponse,
    });
}

export function list(
    query: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        query === null ? `${BASE}/list` : `${BASE}/list?q=${query}`,
        { method: "GET", token, signal, guard: isAccountListResponse },
    );
}

export function save(
    input: AccountUserInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(input.id ? `${BASE}/update` : `${BASE}/create`, {
        method: input.id ? "PUT" : "POST",
        token,
        signal,
        guard: isAccountResponse,
        formErrorGuard: isAccountError,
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

export function select_list(token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/select_list`, {
        method: "GET",
        token,
        signal,
        guard: isSelectListResponse,
    });
}

export function load_template(
    template: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/load_template`, {
        method: "POST",
        token,
        signal,
        guard: isLoadTemplateResponse,
        body: { template },
    });
}
