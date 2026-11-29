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
import type { JournalUserInput } from "./schemas";

export const get = createApiThunk(
    "journals/get",
    (args: { uuid: string }, token, signal) =>
        api.get(args.uuid, token, signal),
);
export const list = createApiThunk(
    "journals/list",
    (args: { query: string | null }, token, signal) =>
        api.list(args.query, token, signal),
);
export const save = createApiThunk(
    "journals/save",
    (args: { input: JournalUserInput }, token, signal) =>
        api.save(args.input, token, signal),
);
export const deleteItem = createApiThunk(
    "journals/delete",
    (args: { uuid: string }, token, signal) =>
        api.deleteItem(args.uuid, token, signal),
);
export const create_defaults = createApiThunk(
    "journals/create_defaults",
    (_args: object, token, signal) => api.create_defaults(token, signal),
);
export const select_list = createApiThunk(
    "journals/select_list",
    (_args: object, token, signal) => api.select_list(token, signal),
);
