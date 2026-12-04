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

export const peppolStatus = createApiThunk(
    "peppol/status",
    (_args: object, token, signal) => api.status(token, signal),
);
export const registerCompany = createApiThunk(
    "peppol/registerCompany",
    (_args: object, token, signal) => api.registerCompany(token, signal),
);
export const verifyCustomer = createApiThunk(
    "peppol/verifyCustomer",
    (args: { customer_id: string }, token, signal) =>
        api.verifyCustomer(args.customer_id, token, signal),
);
export const sendPeppol = createApiThunk(
    "peppol/send",
    (args: { invoice_id: string }, token, signal) =>
        api.send(args.invoice_id, token, signal),
);
export const refreshPeppol = createApiThunk(
    "peppol/refresh",
    (_args: object, token, signal) => api.refresh(token, signal),
);
export const fetchPeppol = createApiThunk(
    "peppol/fetch",
    (_args: object, token, signal) => api.fetchNow(token, signal),
);
export const peppolInbox = createApiThunk(
    "peppol/inbox",
    (_args: object, token, signal) => api.inbox(token, signal),
);
export const retryImport = createApiThunk(
    "peppol/retryImport",
    (args: { id: string }, token, signal) =>
        api.retryImport(args.id, token, signal),
);
export const downloadXml = createApiThunk(
    "peppol/downloadXml",
    (args: { id: string }, token, signal) =>
        api.downloadXml(args.id, token, signal),
);
