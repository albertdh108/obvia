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
import type { ImportDeclarationInput } from "./schemas";

export const get = createApiThunk(
    "importDeclarations/get",
    (args: { uuid: string }, token, signal) =>
        api.get(args.uuid, token, signal),
);
export const list = createApiThunk(
    "importDeclarations/list",
    (args: { purchaseInvoiceId: string | null }, token, signal) =>
        api.list(args.purchaseInvoiceId, token, signal),
);
export const save = createApiThunk(
    "importDeclarations/save",
    (args: { input: ImportDeclarationInput }, token, signal) =>
        api.save(args.input, token, signal),
);
export const remove = createApiThunk(
    "importDeclarations/remove",
    (args: { uuid: string }, token, signal) =>
        api.remove(args.uuid, token, signal),
);
export const finalize = createApiThunk(
    "importDeclarations/finalize",
    (args: { id: string; updated_at: string }, token, signal) =>
        api.finalize(args.id, args.updated_at, token, signal),
);
