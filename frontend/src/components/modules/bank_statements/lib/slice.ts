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
import type { Suggestion } from "./schemas";

export const get = createApiThunk(
    "bank_statements/get",
    (args: { uuid: string }, token, signal) =>
        api.get(args.uuid, token, signal),
);
export const list = createApiThunk(
    "bank_statements/list",
    (args: { query: string | null }, token, signal) =>
        api.list(args.query, token, signal),
);
export const remove = createApiThunk(
    "bank_statements/remove",
    (args: { uuid: string }, token, signal) =>
        api.remove(args.uuid, token, signal),
);
export const post = createApiThunk(
    "bank_statements/post",
    (args: { id: string; updated_at: string }, token, signal) =>
        api.post(args.id, args.updated_at, token, signal),
);
export const allocate = createApiThunk(
    "bank_statements/allocate",
    (args: { input: api.AllocationInput }, token, signal) =>
        api.allocate(args.input, token, signal),
);
export const unallocate = createApiThunk(
    "bank_statements/unallocate",
    (args: { allocation_id: string }, token, signal) =>
        api.unallocate(args.allocation_id, token, signal),
);
export const acceptSuggestion = createApiThunk(
    "bank_statements/acceptSuggestion",
    (
        args: { line_id: string; index: number; suggestion: Suggestion },
        token,
        signal,
    ) =>
        api.acceptSuggestion(
            args.line_id,
            args.index,
            args.suggestion,
            token,
            signal,
        ),
);
export const openDocuments = createApiThunk(
    "bank_statements/openDocuments",
    (
        args: { direction: "in" | "out"; customer_id: string; q: string },
        token,
        signal,
    ) =>
        api.openDocuments(
            args.direction,
            args.customer_id,
            args.q,
            token,
            signal,
        ),
);
export const importCoda = createApiThunk(
    "bank_statements/importCoda",
    (args: { file: File }, token, signal) =>
        api.importCoda(args.file, token, signal),
);
