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
    type FieldErrors,
    isAnnualAccountResponse,
    isCompanySettingsResponse,
    isFieldErrors,
} from "./schemas";

const BASE = "/api/annual_accounts";

const q = encodeURIComponent;

/** A director or auditor as typed; dates YYYY-MM-DD or empty. */
export interface OfficerInput {
    kind: string;
    name: string;
    first_name: string;
    enterprise_number: string;
    function: string;
    mandate_start: string;
    mandate_end: string;
    street: string;
    number: string;
    box: string;
    postal_code: string;
    city: string;
    country: string;
}

export interface CompanyInput {
    legal_form: string;
    court: string;
    last_deed_date: string;
    officers: OfficerInput[];
}

export interface SaveInput {
    fiscal_year_id: string;
    model: string;
    meeting_date: string;
    no_employees: boolean;
    /** Rubric code to value, this year. */
    current: Record<string, string>;
    /** Rubric code to value, last year. */
    previous: Record<string, string>;
    /** Last year's dates when typed in (YYYY-MM-DD or empty). */
    previous_start: string;
    previous_end: string;
    /** `null`: the default (yes when last year comes from its filing). */
    previous_identical: boolean | null;
}

export interface PreviousFilingInput {
    fiscal_year_id: string;
    model: string;
    file_name: string;
    content: string;
}

export function getCompany(token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/company`, {
        method: "GET",
        token,
        signal,
        guard: isCompanySettingsResponse,
    });
}

export function saveCompany(
    input: CompanyInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/company`, {
        method: "PUT",
        token,
        signal,
        guard: isCompanySettingsResponse,
        formErrorGuard: isFieldErrors,
        body: input,
    });
}

/** `model`: show the annual account in another model than the saved one. */
export function getAccount(
    fiscal_year_id: string,
    model: string | undefined,
    token: string | null,
    signal?: AbortSignal,
) {
    const other = model ? `&model=${q(model)}` : "";
    return apiRequest(
        `${BASE}/get?fiscal_year_id=${q(fiscal_year_id)}${other}`,
        {
            method: "GET",
            token,
            signal,
            guard: isAnnualAccountResponse,
        },
    );
}

export function saveAccount(
    input: SaveInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/save`, {
        method: "PUT",
        token,
        signal,
        guard: isAnnualAccountResponse,
        formErrorGuard: isFieldErrors,
        body: input,
    });
}

export function uploadPreviousFiling(
    input: PreviousFilingInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/previous_filing`, {
        method: "POST",
        token,
        signal,
        guard: isAnnualAccountResponse,
        formErrorGuard: isFieldErrors,
        body: input,
    });
}

export function removePreviousFiling(
    fiscal_year_id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        `${BASE}/previous_filing?fiscal_year_id=${q(fiscal_year_id)}`,
        {
            method: "DELETE",
            token,
            signal,
            guard: isAnnualAccountResponse,
        },
    );
}

/** The path of the PDF or the XBRL file of a fiscal year. */
export function filePath(kind: "pdf" | "xbrl", fiscal_year_id: string) {
    return `${BASE}/${kind}?fiscal_year_id=${q(fiscal_year_id)}`;
}

/** Fetches a file as a blob, with the error body when refused. */
export async function downloadFile(
    path: string,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<Blob, FieldErrors>> {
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
        body: isApiErrorBody(body, isFieldErrors) ? body : undefined,
    };
}
