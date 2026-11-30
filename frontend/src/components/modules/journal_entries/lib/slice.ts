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
import type { EntryUserInput } from "./schemas";

export const get = createApiThunk(
    "journal_entries/get",
    (args: { uuid: string }, token, signal) =>
        api.get(args.uuid, token, signal),
);
export const list = createApiThunk(
    "journal_entries/list",
    (args: { query: string | null }, token, signal) =>
        api.list(args.query, token, signal),
);
export const save = createApiThunk(
    "journal_entries/save",
    (args: { input: EntryUserInput }, token, signal) =>
        api.save(args.input, token, signal),
);
export const deleteItem = createApiThunk(
    "journal_entries/delete",
    (args: { uuid: string }, token, signal) =>
        api.deleteItem(args.uuid, token, signal),
);
export const post = createApiThunk(
    "journal_entries/post",
    (args: { id: string; updated_at: string }, token, signal) =>
        api.post(args.id, args.updated_at, token, signal),
);
export const reverse = createApiThunk(
    "journal_entries/reverse",
    (args: { id: string; entry_date: string }, token, signal) =>
        api.reverse(args.id, args.entry_date, token, signal),
);
