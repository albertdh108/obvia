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

export const payables = createApiThunk(
    "payments/payables",
    (args: api.PayablesFilter, token, signal) =>
        api.payables(args, token, signal),
);
export const register = createApiThunk(
    "payments/register",
    (args: { input: api.RegisterInput }, token, signal) =>
        api.register(args.input, token, signal),
);
export const list = createApiThunk(
    "payments/list",
    (args: api.PaymentsFilter, token, signal) => api.list(args, token, signal),
);
export const get = createApiThunk(
    "payments/get",
    (args: { uuid: string }, token, signal) =>
        api.get(args.uuid, token, signal),
);
export const cancel = createApiThunk(
    "payments/cancel",
    (args: { id: string }, token, signal) => api.cancel(args.id, token, signal),
);
export const vendor = createApiThunk(
    "payments/vendor",
    (args: { uuid: string }, token, signal) =>
        api.vendor(args.uuid, token, signal),
);
export const trust = createApiThunk(
    "payments/trust",
    (
        args: { customer_id: string; trusted: boolean; iban: string | null },
        token,
        signal,
    ) => api.trust(args.customer_id, args.trusted, args.iban, token, signal),
);
export const setMethod = createApiThunk(
    "payments/setMethod",
    (args: { customer_id: string; payment_method: string }, token, signal) =>
        api.setMethod(args.customer_id, args.payment_method, token, signal),
);
export const settings = createApiThunk(
    "payments/settings",
    (_args: object, token, signal) => api.settings(token, signal),
);
export const saveSettings = createApiThunk(
    "payments/saveSettings",
    (args: { batch_approval: boolean }, token, signal) =>
        api.saveSettings(args.batch_approval, token, signal),
);
export const batches = createApiThunk(
    "payments/batches",
    (args: { status: string | null }, token, signal) =>
        api.batches(args.status, token, signal),
);
export const batch = createApiThunk(
    "payments/batch",
    (args: { uuid: string }, token, signal) =>
        api.batch(args.uuid, token, signal),
);
export const createBatch = createApiThunk(
    "payments/createBatch",
    (
        args: {
            journal_id: string;
            execution_date: string;
            payment_ids: string[];
        },
        token,
        signal,
    ) => api.createBatch(args, token, signal),
);
export const updateBatch = createApiThunk(
    "payments/updateBatch",
    (
        args: {
            id: string;
            updated_at: string;
            execution_date: string;
            add: string[];
            remove: string[];
        },
        token,
        signal,
    ) => api.updateBatch(args, token, signal),
);
export const batchStep = createApiThunk(
    "payments/batchStep",
    (args: { step: api.BatchStep; id: string }, token, signal) =>
        api.batchStep(args.step, args.id, token, signal),
);
export const toApprove = createApiThunk(
    "payments/toApprove",
    (_args: object, token, signal) => api.toApprove(token, signal),
);
export const openBankLines = createApiThunk(
    "payments/openBankLines",
    (args: { uuid: string }, token, signal) =>
        api.openBankLines(args.uuid, token, signal),
);
export const reconcile = createApiThunk(
    "payments/reconcile",
    (args: { id: string; line_id: string; exclude: string[] }, token, signal) =>
        api.reconcile(args, token, signal),
);
export const downloadXml = createApiThunk(
    "payments/downloadXml",
    (args: { id: string }, token, signal) =>
        api.downloadXml(args.id, token, signal),
);
