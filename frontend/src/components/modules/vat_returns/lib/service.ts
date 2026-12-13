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
    isAnySuccessResponse,
    isClientListingResponse,
    isGridLinesResponse,
    isIcpViewResponse,
    isIntraListingResponse,
    isVatReturnError,
    isVatReturnListResponse,
    isVatReturnResponse,
} from "./schemas";

const BASE = "/api/vat_returns";
const LISTINGS = "/api/vat_listings";
const ICP = "/api/icp";

const q = encodeURIComponent;

export function list(
    query: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(query ? `${BASE}/list?q=${query}` : `${BASE}/list`, {
        method: "GET",
        token,
        signal,
        guard: isVatReturnListResponse,
    });
}

export function get(uuid: string, token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/get?uuid=${q(uuid)}`, {
        method: "GET",
        token,
        signal,
        guard: isVatReturnResponse,
    });
}

/** A draft return for `period_start`, or for the next open period when "". */
export function create(
    period_start: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/create`, {
        method: "POST",
        token,
        signal,
        guard: isVatReturnResponse,
        body: { period_start },
    });
}

/** The grids entered by hand, as text; "" clears a grid. */
export interface ManualGridsInput {
    id: string;
    updated_at: string;
    grid_61: string;
    grid_62: string;
    grid_91: string;
    /** The manual grids of a form with a layout ("1d_btw"). */
    grids?: Record<string, string>;
}

export function update(
    input: ManualGridsInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/update`, {
        method: "PUT",
        token,
        signal,
        guard: isVatReturnResponse,
        formErrorGuard: isVatReturnError,
        body: {
            ...input,
            manual_grids: {
                "61": input.grid_61,
                "62": input.grid_62,
                "91": input.grid_91,
            },
        },
    });
}

/** Closes the return: freezes it, posts the settlement and locks the period. */
export function close(
    id: string,
    updated_at: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/close`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        body: { id, updated_at },
    });
}

export function remove(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/delete?uuid=${q(uuid)}`, {
        method: "DELETE",
        token,
        signal,
        guard: isAnySuccessResponse,
    });
}

/** The lines behind one grid. */
export function lines(
    id: string,
    grid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/lines?id=${q(id)}&grid=${q(grid)}`, {
        method: "GET",
        token,
        signal,
        guard: isGridLinesResponse,
    });
}

/** The posted documents of the period without grids. */
export function withoutGrids(
    id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/without_grids?id=${q(id)}`, {
        method: "GET",
        token,
        signal,
        guard: isGridLinesResponse,
    });
}

export function clientListing(
    year: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${LISTINGS}/clients?year=${q(year)}`, {
        method: "GET",
        token,
        signal,
        guard: isClientListingResponse,
    });
}

export function intraListing(
    period_start: string,
    period_end: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        `${LISTINGS}/intra?period_start=${q(period_start)}&period_end=${q(period_end)}`,
        { method: "GET", token, signal, guard: isIntraListingResponse },
    );
}

/** The Dutch ICP listing (opgaaf ICP) of a period. */
export function icpView(
    period_start: string,
    period_end: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        `${ICP}/view?period_start=${q(period_start)}&period_end=${q(period_end)}`,
        { method: "GET", token, signal, guard: isIcpViewResponse },
    );
}

const noFieldErrors = (_value: unknown): _value is never => false;

/** Fetches a file (the XML) as a blob, with the error body when refused. */
export async function downloadFile(
    path: string,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<Blob>> {
    let response: Response;
    try {
        response = await fetch(path, {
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
    let body: unknown;
    try {
        body = await response.json();
    } catch {
        body = undefined;
    }
    return {
        kind: "http_error",
        status: response.status,
        body: isApiErrorBody(body, noFieldErrors) ? body : undefined,
    };
}

/** The paths of the XML files. */
export const xmlPath = {
    vatReturn: (id: string) => `${BASE}/xml?id=${q(id)}`,
    /** The PDF of a return with a form layout (the Netherlands). */
    vatReturnPdf: (id: string) => `${BASE}/pdf?id=${q(id)}`,
    clients: (year: string) => `${LISTINGS}/clients_xml?year=${q(year)}`,
    intra: (period_start: string, period_end: string) =>
        `${LISTINGS}/intra_xml?period_start=${q(period_start)}&period_end=${q(period_end)}`,
    /** The PDF of the Dutch ICP listing. */
    icpPdf: (period_start: string, period_end: string) =>
        `${ICP}/pdf?period_start=${q(period_start)}&period_end=${q(period_end)}`,
};
