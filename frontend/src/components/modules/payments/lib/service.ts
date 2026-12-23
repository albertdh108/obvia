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
    isBatchListResponse,
    isBatchResponse,
    isCountResponse,
    isOpenBankLinesResponse,
    isPayablesResponse,
    isPaymentListResponse,
    isPaymentResponse,
    isRegisterResponse,
    isSettingsResponse,
    isVendorResponse,
} from "./schemas";

const PAYMENTS = "/api/payments";
const BATCHES = "/api/batch_payments";

function query(params: Record<string, string | boolean | null | undefined>) {
    const search = new URLSearchParams();
    for (const [key, value] of Object.entries(params)) {
        if (value === null || value === undefined || value === "") continue;
        search.set(key, String(value));
    }
    const text = search.toString();
    return text ? `?${text}` : "";
}

export interface PayablesFilter {
    supplier_id?: string | null;
    due_until?: string | null;
    all?: boolean;
}

/** Open bills, credit notes and opening items still to pay. */
export function payables(
    filter: PayablesFilter,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${PAYMENTS}/payables${query({ ...filter })}`, {
        method: "GET",
        token,
        signal,
        guard: isPayablesResponse,
    });
}

export interface RegisterInput {
    documents: { target: string; id: string }[];
    journal_id: string;
    payment_date: string;
    group: boolean;
    /** "" pays the balance. */
    amount: string;
    communication: string;
    payment_method: string;
}

/** Pay (Betalen): creates one payment per bill or per vendor. */
export function register(
    input: RegisterInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${PAYMENTS}/register`, {
        method: "POST",
        token,
        signal,
        guard: isRegisterResponse,
        body: { ...input },
    });
}

export interface PaymentsFilter {
    status?: string | null;
    batch_id?: string | null;
    unbatched?: boolean;
    payment_method?: string | null;
}

export function list(
    filter: PaymentsFilter,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${PAYMENTS}/list${query({ ...filter })}`, {
        method: "GET",
        token,
        signal,
        guard: isPaymentListResponse,
    });
}

export function get(uuid: string, token: string | null, signal?: AbortSignal) {
    return apiRequest(`${PAYMENTS}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isPaymentResponse,
    });
}

export function cancel(id: string, token: string | null, signal?: AbortSignal) {
    return apiRequest(`${PAYMENTS}/cancel`, {
        method: "POST",
        token,
        signal,
        guard: isPaymentResponse,
        body: { id },
    });
}

export function vendor(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${PAYMENTS}/vendor?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isVendorResponse,
    });
}

/**
 * Marks the vendor's IBAN trusted (Vertrouwd) or not. `iban` is the IBAN
 * the user sees: the server refuses when it changed in between.
 */
export function trust(
    customer_id: string,
    trusted: boolean,
    iban: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${PAYMENTS}/vendor/trust`, {
        method: "POST",
        token,
        signal,
        guard: isVendorResponse,
        body: { customer_id, trusted, iban },
    });
}

export function setMethod(
    customer_id: string,
    payment_method: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${PAYMENTS}/vendor/method`, {
        method: "POST",
        token,
        signal,
        guard: isVendorResponse,
        body: { customer_id, payment_method },
    });
}

export function settings(token: string | null, signal?: AbortSignal) {
    return apiRequest(`${PAYMENTS}/settings`, {
        method: "GET",
        token,
        signal,
        guard: isSettingsResponse,
    });
}

export function saveSettings(
    batch_approval: boolean,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${PAYMENTS}/settings`, {
        method: "PUT",
        token,
        signal,
        guard: isSettingsResponse,
        body: { batch_approval },
    });
}

export function batches(
    status: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BATCHES}/list${query({ status })}`, {
        method: "GET",
        token,
        signal,
        guard: isBatchListResponse,
    });
}

export function batch(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BATCHES}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isBatchResponse,
    });
}

export function createBatch(
    input: {
        journal_id: string;
        execution_date: string;
        payment_ids: string[];
    },
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BATCHES}/create`, {
        method: "POST",
        token,
        signal,
        guard: isBatchResponse,
        body: { ...input },
    });
}

export function updateBatch(
    input: {
        id: string;
        updated_at: string;
        execution_date: string;
        add: string[];
        remove: string[];
    },
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BATCHES}/update`, {
        method: "POST",
        token,
        signal,
        guard: isBatchResponse,
        body: { ...input },
    });
}

export type BatchStep = "submit" | "approve" | "validate" | "cancel";

/** Submit, approve (Goedkeuren), validate (Valideren) or cancel a batch. */
export function batchStep(
    step: BatchStep,
    id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BATCHES}/${step}`, {
        method: "POST",
        token,
        signal,
        guard: isBatchResponse,
        body: { id },
    });
}

export function toApprove(token: string | null, signal?: AbortSignal) {
    return apiRequest(`${BATCHES}/to_approve`, {
        method: "GET",
        token,
        signal,
        guard: isCountResponse,
    });
}

export function openBankLines(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BATCHES}/open_bank_lines?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isOpenBankLinesResponse,
    });
}

/** Reconciles a bank line with the batch, without the payments in `exclude`. */
export function reconcile(
    input: { id: string; line_id: string; exclude: string[] },
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BATCHES}/reconcile`, {
        method: "POST",
        token,
        signal,
        guard: isBatchResponse,
        body: { ...input },
    });
}

const noFieldErrors = (_value: unknown): _value is never => false;

/** The SEPA credit transfer file (pain.001) of a validated batch. */
export async function downloadXml(
    id: string,
    token: string | null,
    signal?: AbortSignal,
): Promise<ApiResult<Blob>> {
    let response: Response;
    try {
        response = await fetch(
            `${BATCHES}/xml?uuid=${encodeURIComponent(id)}`,
            {
                method: "GET",
                headers: {
                    "Accept-Language": currentLocale(),
                    ...(token ? { Authorization: `Bearer ${token}` } : {}),
                },
                signal,
            },
        );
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
