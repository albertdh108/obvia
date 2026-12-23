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
    isOpeningBalanceResponse,
    isOpeningError,
    isOpeningImportResponse,
    isOpenItemsResponse,
    type OpeningImport,
} from "./schemas";

const BASE = "/api/opening_balances";
const q = encodeURIComponent;

export interface OpeningLineInput {
    account_id: string;
    account_code: string;
    contact_id: string;
    debit: string;
    credit: string;
    document_number: string;
    document_date: string;
    due_date: string;
    payment_reference: string;
}

export function get(
    fiscalYearId: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/get?fiscal_year_id=${q(fiscalYearId)}`, {
        method: "GET",
        token,
        signal,
        guard: isOpeningBalanceResponse,
    });
}

/** The open items of the opening balance of a contact (only open ones). */
export function openItems(
    contactId: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        `${BASE}/open_items?customer_id=${q(contactId)}&open_only=true`,
        { method: "GET", token, signal, guard: isOpenItemsResponse },
    );
}

/** Saves the draft opening balance; it is not posted yet. */
export function save(
    fiscalYearId: string,
    updatedAt: string,
    lines: OpeningLineInput[],
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/save`, {
        method: "PUT",
        token,
        signal,
        guard: isOpeningBalanceResponse,
        formErrorGuard: isOpeningError,
        body: { fiscal_year_id: fiscalYearId, updated_at: updatedAt, lines },
    });
}

/** Posts the opening balance as the opening entry: final. */
export function post(
    fiscalYearId: string,
    updatedAt: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/post`, {
        method: "POST",
        token,
        signal,
        guard: isOpeningBalanceResponse,
        body: { fiscal_year_id: fiscalYearId, updated_at: updatedAt },
    });
}

export function remove(
    fiscalYearId: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/delete?fiscal_year_id=${q(fiscalYearId)}`, {
        method: "DELETE",
        token,
        signal,
        guard: isAnySuccessResponse,
    });
}

const noFieldErrors = (_value: unknown): _value is never => false;

/** How to read the file; left out, the server detects it. */
export interface CsvOptions {
    /** ";", "," or "tab". */
    separator?: string;
    header?: boolean;
}

/** Reads a CSV file into lines with errors per line; nothing is saved. */
export async function importCsv(
    fiscalYearId: string,
    file: File,
    token: string | null,
    signal?: AbortSignal,
    options: CsvOptions = {},
): Promise<ApiResult<{ data: OpeningImport }>> {
    const form = new FormData();
    form.append("fiscal_year_id", fiscalYearId);
    if (options.separator !== undefined)
        form.append("separator", options.separator);
    if (options.header !== undefined)
        form.append("header", options.header ? "true" : "false");
    form.append("file", file, file.name);
    let response: Response;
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
    let body: unknown;
    try {
        body = await response.json();
    } catch {
        body = undefined;
    }
    if (response.ok) {
        return isOpeningImportResponse(body)
            ? { kind: "success", status: response.status, data: body }
            : { kind: "invalid_response", status: response.status };
    }
    return {
        kind: "http_error",
        status: response.status,
        body: isApiErrorBody(body, noFieldErrors) ? body : undefined,
    };
}
