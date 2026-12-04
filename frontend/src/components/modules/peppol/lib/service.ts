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
    isCustomerPeppolResponse,
    isInboxResponse,
    isPeppolSetupResponse,
    isRegisterCompanyResponse,
} from "./schemas";

const BASE = "/api/peppol";

/** Provider, mode (playground or live) and the company's registration. */
export function status(token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/status`, {
        method: "GET",
        token,
        signal,
        guard: isPeppolSetupResponse,
    });
}

/** Registers the own company at the access point. */
export function registerCompany(token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/register_company`, {
        method: "POST",
        token,
        signal,
        guard: isRegisterCompanyResponse,
        body: {},
    });
}

/** Asks the network whether a customer can receive Peppol documents. */
export function verifyCustomer(
    customer_id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/verify_customer`, {
        method: "POST",
        token,
        signal,
        guard: isCustomerPeppolResponse,
        body: { customer_id },
    });
}

/** Sends a final invoice or credit note. */
export function send(
    invoice_id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/send`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        body: { invoice_id },
    });
}

/** Asks the access point for the status of sent documents. */
export function refresh(token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/refresh`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        body: {},
    });
}

/** Reads the inbox of the access point now. */
export function fetchNow(token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/fetch`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        body: {},
    });
}

/** Received documents that did not become a draft purchase invoice. */
export function inbox(token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BASE}/inbox`, {
        method: "GET",
        token,
        signal,
        guard: isInboxResponse,
    });
}

export function retryImport(
    id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/retry_import`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        body: { id },
    });
}

const noFieldErrors = (_value: unknown): _value is never => false;

/** Downloads the UBL (XML) of a Peppol document. */
export async function downloadXml(
    id: string,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<Blob>> {
    let response: Response;
    try {
        response = await fetch(`${BASE}/xml?id=${encodeURIComponent(id)}`, {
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
