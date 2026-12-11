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
    isBeneficiaryError,
    isBeneficiaryResponse,
    isJsonlError,
    isReportResponse,
    type JsonlErrors,
} from "./schemas";

const BASE = "/api/fiches_28150";

const q = encodeURIComponent;

/** The 281.50 part of a supplier's form, as typed. */
export interface BeneficiaryInput {
    customer_id: string;
    is_beneficiary: boolean;
    first_name: string;
    last_name: string;
    national_number: string;
    birth_date: string;
    birth_place: string;
    profession: string;
}

/** `full`: with the whole national register number (edit form only). */
export function getBeneficiary(
    customer_id: string,
    full: boolean,
    token: string | null,
    signal?: AbortSignal,
) {
    const query = `customer_id=${q(customer_id)}${full ? "&full=true" : ""}`;
    return apiRequest(`${BASE}/beneficiary?${query}`, {
        method: "GET",
        token,
        signal,
        guard: isBeneficiaryResponse,
    });
}

export function saveBeneficiary(
    input: BeneficiaryInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/beneficiary`, {
        method: "PUT",
        token,
        signal,
        guard: isBeneficiaryResponse,
        formErrorGuard: isBeneficiaryError,
        body: input,
    });
}

/** Checks the 281.50 data before the contact is saved. */
export function checkBeneficiary(
    input: BeneficiaryInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/beneficiary/check`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        formErrorGuard: isBeneficiaryError,
        body: input,
    });
}

export function report(
    year: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/report?year=${q(year)}`, {
        method: "GET",
        token,
        signal,
        guard: isReportResponse,
    });
}

/** The path of the JSON Lines file, with the contact person. */
export function jsonlPath(year: string, email: string, phone: string) {
    return `${BASE}/jsonl?year=${q(year)}&email=${q(email)}&phone=${q(phone)}`;
}

/** Fetches the JSON Lines file as a blob, with the error body when refused. */
export async function downloadJsonl(
    path: string,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<Blob, JsonlErrors>> {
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
        body: isApiErrorBody(body, isJsonlError) ? body : undefined,
    };
}
