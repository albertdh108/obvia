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
import type { DeliveryNoteInput } from "./schemas";

export const getDeliveryNote = createApiThunk(
    "deliveries/get",
    (args: { uuid: string }, token, signal) =>
        api.getDeliveryNote(args.uuid, token, signal),
);
export const listDeliveryNotes = createApiThunk(
    "deliveries/list",
    (args: { query: string | null }, token, signal) =>
        api.listDeliveryNotes(args.query, token, signal),
);
export const updateDeliveryNote = createApiThunk(
    "deliveries/update",
    (args: { input: DeliveryNoteInput }, token, signal) =>
        api.updateDeliveryNote(args.input, token, signal),
);
export const deleteDeliveryNote = createApiThunk(
    "deliveries/delete",
    (args: { uuid: string }, token, signal) =>
        api.deleteDeliveryNote(args.uuid, token, signal),
);
export const validateDeliveryNote = createApiThunk(
    "deliveries/validate",
    (args: { id: string; updated_at: string }, token, signal) =>
        api.validateDeliveryNote(args.id, args.updated_at, token, signal),
);
export const cancelDeliveryNote = createApiThunk(
    "deliveries/cancel",
    (args: { id: string }, token, signal) =>
        api.cancelDeliveryNote(args.id, token, signal),
);
export const printDeliveryNote = createApiThunk(
    "deliveries/print",
    (args: { uuid: string }, token, signal) =>
        api.printDeliveryNote(args.uuid, token, signal),
);
export const listWarehouses = createApiThunk(
    "deliveries/warehouses",
    (_args: object, token, signal) => api.listWarehouses(token, signal),
);
