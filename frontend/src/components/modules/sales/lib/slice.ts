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

import { createApiThunk } from "@/lib/api/api_thunk";
import * as api from "./service";
import type { DocumentKind } from "./service";
import type {
    InvoiceUserInput,
    InvoicingSettingsInput,
    OrderUserInput,
    QuoteUserInput,
} from "./schemas";

export const getQuote = createApiThunk(
    "sales/getQuote",
    (args: { uuid: string }, token, signal) =>
        api.getQuote(args.uuid, token, signal),
);
export const getInvoice = createApiThunk(
    "sales/getInvoice",
    (args: { uuid: string }, token, signal) =>
        api.getInvoice(args.uuid, token, signal),
);
export const getOrder = createApiThunk(
    "sales/getOrder",
    (args: { uuid: string }, token, signal) =>
        api.getOrder(args.uuid, token, signal),
);
export const listOrders = createApiThunk(
    "sales/listOrders",
    (args: { query: string | null }, token, signal) =>
        api.listOrders(args.query, token, signal),
);
export const confirmQuote = createApiThunk(
    "sales/confirmQuote",
    (args: { id: string }, token, signal) =>
        api.confirmQuote(args.id, token, signal),
);
export const orderToInvoice = createApiThunk(
    "sales/orderToInvoice",
    (args: { id: string }, token, signal) =>
        api.orderToInvoice(args.id, token, signal),
);
export const orderToDelivery = createApiThunk(
    "sales/orderToDelivery",
    (args: { id: string }, token, signal) =>
        api.orderToDelivery(args.id, token, signal),
);
export const cancelOrder = createApiThunk(
    "sales/cancelOrder",
    (args: { id: string }, token, signal) =>
        api.cancelOrder(args.id, token, signal),
);
export const listQuotes = createApiThunk(
    "sales/listQuotes",
    (args: { query: string | null }, token, signal) =>
        api.listQuotes(args.query, token, signal),
);
export const listInvoices = createApiThunk(
    "sales/listInvoices",
    (args: { query: string | null }, token, signal) =>
        api.listInvoices(args.query, token, signal),
);
export const saveDocument = createApiThunk(
    "sales/save",
    (
        args: {
            kind: DocumentKind;
            input: QuoteUserInput | InvoiceUserInput | OrderUserInput;
        },
        token,
        signal,
    ) => api.saveDocument(args.kind, args.input, token, signal),
);
export const deleteDocument = createApiThunk(
    "sales/delete",
    (args: { kind: DocumentKind; uuid: string }, token, signal) =>
        api.deleteDocument(args.kind, args.uuid, token, signal),
);
export const finalizeDocument = createApiThunk(
    "sales/finalize",
    (
        args: {
            kind: DocumentKind;
            id: string;
            updated_at: string;
            send_peppol?: boolean;
        },
        token,
        signal,
    ) =>
        api.finalizeDocument(
            args.kind,
            args.id,
            args.updated_at,
            token,
            signal,
            args.send_peppol,
        ),
);
export const setQuoteStatus = createApiThunk(
    "sales/setQuoteStatus",
    (args: { id: string; status: "accepted" | "rejected" }, token, signal) =>
        api.setQuoteStatus(args.id, args.status, token, signal),
);
export const quoteToInvoice = createApiThunk(
    "sales/quoteToInvoice",
    (args: { id: string }, token, signal) =>
        api.quoteToInvoice(args.id, token, signal),
);
export const creditInvoice = createApiThunk(
    "sales/creditInvoice",
    (args: { id: string }, token, signal) =>
        api.creditInvoice(args.id, token, signal),
);
export const printDocument = createApiThunk(
    "sales/print",
    (args: { kind: DocumentKind; uuid: string }, token, signal) =>
        api.printDocument(args.kind, args.uuid, token, signal),
);
export const sendDocument = createApiThunk(
    "sales/send",
    (args: { kind: DocumentKind; id: string; to: string }, token, signal) =>
        api.sendDocument(args.kind, args.id, args.to, token, signal),
);
export const getSettings = createApiThunk(
    "sales/getSettings",
    (_args: object, token, signal) => api.getSettings(token, signal),
);
export const updateSettings = createApiThunk(
    "sales/updateSettings",
    (args: { input: InvoicingSettingsInput }, token, signal) =>
        api.updateSettings(args.input, token, signal),
);
export const getCustomer = createApiThunk(
    "sales/getCustomer",
    (args: { uuid: string }, token, signal) =>
        api.getCustomer(args.uuid, token, signal),
);
export const getLineSource = createApiThunk(
    "sales/getLineSource",
    (args: { source: "product" | "service"; uuid: string }, token, signal) =>
        api.getLineSource(args.source, args.uuid, token, signal),
);
export const listTaxes = createApiThunk(
    "sales/listTaxes",
    (_args: object, token, signal) => api.listTaxes(token, signal),
);
export const selectProducts = createApiThunk(
    "sales/selectProducts",
    (_args: object, token, signal) => api.selectProducts(token, signal),
);
export const selectServices = createApiThunk(
    "sales/selectServices",
    (_args: object, token, signal) => api.selectServices(token, signal),
);
