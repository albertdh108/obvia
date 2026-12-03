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
import type { PurchaseInvoiceUserInput } from "./schemas";

export const get = createApiThunk(
    "purchases/get",
    (args: { uuid: string }, token, signal) =>
        api.get(args.uuid, token, signal),
);
export const list = createApiThunk(
    "purchases/list",
    (args: { query: string | null }, token, signal) =>
        api.list(args.query, token, signal),
);
export const save = createApiThunk(
    "purchases/save",
    (args: { input: PurchaseInvoiceUserInput }, token, signal) =>
        api.save(args.input, token, signal),
);
export const remove = createApiThunk(
    "purchases/remove",
    (args: { uuid: string }, token, signal) =>
        api.remove(args.uuid, token, signal),
);
export const finalize = createApiThunk(
    "purchases/finalize",
    (args: { id: string; updated_at: string }, token, signal) =>
        api.finalize(args.id, args.updated_at, token, signal),
);
export const credit = createApiThunk(
    "purchases/credit",
    (args: { id: string; supplier_number: string }, token, signal) =>
        api.credit(args.id, args.supplier_number, token, signal),
);
export const getAttachment = createApiThunk(
    "purchases/getAttachment",
    (args: { uuid: string }, token, signal) =>
        api.getAttachment(args.uuid, token, signal),
);
export const uploadAttachment = createApiThunk(
    "purchases/uploadAttachment",
    (args: { purchaseInvoiceId: string; file: File }, token, signal) =>
        api.uploadAttachment(args.purchaseInvoiceId, args.file, token, signal),
);
export const removeAttachment = createApiThunk(
    "purchases/removeAttachment",
    (args: { uuid: string }, token, signal) =>
        api.removeAttachment(args.uuid, token, signal),
);
