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
import { schemaGuard, selectOptionListResponseSchema } from "@/lib/api/schemas";
import {
    type InvoiceUserInput,
    type InvoicingSettingsInput,
    type OrderUserInput,
    type QuoteUserInput,
    isAnySuccessResponse,
    isDocumentCustomerResponse,
    isDocumentError,
    isDocumentTaxListResponse,
    isInvoiceListResponse,
    isInvoiceResponse,
    isInvoicingSettingsError,
    isInvoicingSettingsResponse,
    isLineSourceResponse,
    isOrderListResponse,
    isOrderResponse,
    isQuoteListResponse,
    isQuoteResponse,
    isSavedDocumentResponse,
} from "./schemas";

export type DocumentKind = "quote" | "invoice" | "order";

const BASE: Record<DocumentKind, string> = {
    quote: "/api/quotes",
    invoice: "/api/invoices",
    order: "/api/sales_orders",
};

/** Issue a quote, make an invoice final, confirm an order. */
const FINALIZE_ACTION: Record<DocumentKind, string> = {
    quote: "issue",
    invoice: "finalize",
    order: "confirm",
};

const isSelectListResponse = schemaGuard(selectOptionListResponseSchema);
const isPdf = (data: unknown): data is Uint8Array<ArrayBuffer> =>
    data instanceof Uint8Array;

export function getQuote(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE.quote}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isQuoteResponse,
    });
}

export function getInvoice(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE.invoice}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isInvoiceResponse,
    });
}

export function getOrder(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE.order}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isOrderResponse,
    });
}

export function listOrders(
    query: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        query === null ? `${BASE.order}/list` : `${BASE.order}/list?q=${query}`,
        { method: "GET", token, signal, guard: isOrderListResponse },
    );
}

/** Confirms a quote: makes the confirmed order; answers with it. */
export function confirmQuote(
    id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE.quote}/confirm`, {
        method: "POST",
        token,
        signal,
        guard: isSavedDocumentResponse,
        body: { id },
    });
}

/** A draft invoice of what can be invoiced of the order; answers with it. */
export function orderToInvoice(
    id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE.order}/to_invoice`, {
        method: "POST",
        token,
        signal,
        guard: isSavedDocumentResponse,
        body: { id },
    });
}

/** A draft delivery note of the goods still to deliver; answers with it. */
export function orderToDelivery(
    id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE.order}/to_delivery`, {
        method: "POST",
        token,
        signal,
        guard: isSavedDocumentResponse,
        body: { id },
    });
}

export function cancelOrder(
    id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE.order}/cancel`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        body: { id },
    });
}

export function listQuotes(
    query: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        query === null ? `${BASE.quote}/list` : `${BASE.quote}/list?q=${query}`,
        { method: "GET", token, signal, guard: isQuoteListResponse },
    );
}

export function listInvoices(
    query: string | null,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        query === null
            ? `${BASE.invoice}/list`
            : `${BASE.invoice}/list?q=${query}`,
        { method: "GET", token, signal, guard: isInvoiceListResponse },
    );
}

/** Creates a draft, or replaces a draft and its lines when it has an id. */
export function saveDocument(
    kind: DocumentKind,
    input: QuoteUserInput | InvoiceUserInput | OrderUserInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(
        input.id ? `${BASE[kind]}/update` : `${BASE[kind]}/create`,
        {
            method: input.id ? "PUT" : "POST",
            token,
            signal,
            guard: isSavedDocumentResponse,
            formErrorGuard: isDocumentError,
            body: input,
        },
    );
}

export function deleteDocument(
    kind: DocumentKind,
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE[kind]}/delete?uuid=${uuid}`, {
        method: "DELETE",
        token,
        signal,
        guard: isAnySuccessResponse,
    });
}

/**
 * Issues a quote or makes an invoice final. `updatedAt` is the version the
 * user saw: when the draft changed since, the server answers 409.
 */
export function finalizeDocument(
    kind: DocumentKind,
    id: string,
    updatedAt: string,
    token: string | null,
    signal?: AbortSignal,
    sendPeppol?: boolean,
) {
    const action = FINALIZE_ACTION[kind];
    // Invoices and credit notes: also send via Peppol (text, as all input).
    const peppol =
        kind === "invoice" && sendPeppol !== undefined
            ? { send_peppol: String(sendPeppol) }
            : {};
    return apiRequest(`${BASE[kind]}/${action}`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        formErrorGuard: isDocumentError,
        body: { id, updated_at: updatedAt, ...peppol },
    });
}

export function setQuoteStatus(
    id: string,
    status: "accepted" | "rejected",
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE.quote}/set_status`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        body: { id, status },
    });
}

/** Creates a draft invoice from a quote; answers with the new invoice. */
export function quoteToInvoice(
    id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE.quote}/to_invoice`, {
        method: "POST",
        token,
        signal,
        guard: isSavedDocumentResponse,
        body: { id },
    });
}

/** Creates a draft credit note for a final invoice; answers with it. */
export function creditInvoice(
    id: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE.invoice}/credit`, {
        method: "POST",
        token,
        signal,
        guard: isSavedDocumentResponse,
        body: { id },
    });
}

export function printDocument(
    kind: DocumentKind,
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE[kind]}/print?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isPdf,
    });
}

export function sendDocument(
    kind: DocumentKind,
    id: string,
    to: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE[kind]}/send`, {
        method: "POST",
        token,
        signal,
        guard: isAnySuccessResponse,
        body: { id, to },
    });
}

export function getSettings(token: string | null, signal?: AbortSignal) {
    return apiRequest(`/api/invoicing_settings/get`, {
        method: "GET",
        token,
        signal,
        guard: isInvoicingSettingsResponse,
    });
}

export function updateSettings(
    input: InvoicingSettingsInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`/api/invoicing_settings/update`, {
        method: "PUT",
        token,
        signal,
        guard: isAnySuccessResponse,
        formErrorGuard: isInvoicingSettingsError,
        // The server reads the numbers as text.
        body: {
            ...input,
            payment_days: String(input.payment_days),
            quote_validity_days: String(input.quote_validity_days),
            ...(input.peppol_enabled === undefined
                ? {}
                : { peppol_enabled: String(input.peppol_enabled) }),
            ...(input.import_vat_deferral === undefined
                ? {}
                : { import_vat_deferral: String(input.import_vat_deferral) }),
        },
    });
}

/** The customer fields a document needs (language, term, type, e-mail). */
export function getCustomer(
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`/api/customers/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isDocumentCustomerResponse,
    });
}

/** A product or service with its price and VAT rate. */
export function getLineSource(
    source: "product" | "service",
    uuid: string,
    token: string | null,
    signal?: AbortSignal,
) {
    const path = source === "product" ? "/api/products" : "/api/services";
    return apiRequest(`${path}/get?uuid=${uuid}`, {
        method: "GET",
        token,
        signal,
        guard: isLineSourceResponse,
    });
}

/** All VAT rates (one large page). */
export function listTaxes(token: string | null, signal?: AbortSignal) {
    return apiRequest(`/api/taxes/list?q=paging:1-500`, {
        method: "GET",
        token,
        signal,
        guard: isDocumentTaxListResponse,
    });
}

export function selectProducts(token: string | null, signal?: AbortSignal) {
    return apiRequest(`/api/inventory/select_list?list=products`, {
        method: "GET",
        token,
        signal,
        guard: isSelectListResponse,
    });
}

export function selectServices(token: string | null, signal?: AbortSignal) {
    return apiRequest(`/api/tasks/select_list?list=services`, {
        method: "GET",
        token,
        signal,
        guard: isSelectListResponse,
    });
}
