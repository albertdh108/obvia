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

export const get = createApiThunk(
    "opening_balances/get",
    (args: { fiscal_year_id: string }, token, signal) =>
        api.get(args.fiscal_year_id, token, signal),
);
export const openItems = createApiThunk(
    "opening_balances/open_items",
    (args: { contact_id: string }, token, signal) =>
        api.openItems(args.contact_id, token, signal),
);
export const save = createApiThunk(
    "opening_balances/save",
    (
        args: {
            fiscal_year_id: string;
            updated_at: string;
            lines: api.OpeningLineInput[];
        },
        token,
        signal,
    ) =>
        api.save(
            args.fiscal_year_id,
            args.updated_at,
            args.lines,
            token,
            signal,
        ),
);
export const post = createApiThunk(
    "opening_balances/post",
    (args: { fiscal_year_id: string; updated_at: string }, token, signal) =>
        api.post(args.fiscal_year_id, args.updated_at, token, signal),
);
export const remove = createApiThunk(
    "opening_balances/remove",
    (args: { fiscal_year_id: string }, token, signal) =>
        api.remove(args.fiscal_year_id, token, signal),
);
export const importCsv = createApiThunk(
    "opening_balances/import",
    (
        args: { fiscal_year_id: string; file: File; options?: api.CsvOptions },
        token,
        signal,
    ) =>
        api.importCsv(
            args.fiscal_year_id,
            args.file,
            token,
            signal,
            args.options,
        ),
);
