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

export const list = createApiThunk(
    "vat_returns/list",
    (args: { query: string | null }, token, signal) =>
        api.list(args.query, token, signal),
);
export const get = createApiThunk(
    "vat_returns/get",
    (args: { uuid: string }, token, signal) =>
        api.get(args.uuid, token, signal),
);
export const create = createApiThunk(
    "vat_returns/create",
    (args: { period_start: string }, token, signal) =>
        api.create(args.period_start, token, signal),
);
export const update = createApiThunk(
    "vat_returns/update",
    (args: { input: api.ManualGridsInput }, token, signal) =>
        api.update(args.input, token, signal),
);
export const close = createApiThunk(
    "vat_returns/close",
    (args: { id: string; updated_at: string }, token, signal) =>
        api.close(args.id, args.updated_at, token, signal),
);
export const remove = createApiThunk(
    "vat_returns/remove",
    (args: { uuid: string }, token, signal) =>
        api.remove(args.uuid, token, signal),
);
export const lines = createApiThunk(
    "vat_returns/lines",
    (args: { id: string; grid: string }, token, signal) =>
        api.lines(args.id, args.grid, token, signal),
);
export const withoutGrids = createApiThunk(
    "vat_returns/without_grids",
    (args: { id: string }, token, signal) =>
        api.withoutGrids(args.id, token, signal),
);
export const clientListing = createApiThunk(
    "vat_listings/clients",
    (args: { year: string }, token, signal) =>
        api.clientListing(args.year, token, signal),
);
export const intraListing = createApiThunk(
    "vat_listings/intra",
    (args: { period_start: string; period_end: string }, token, signal) =>
        api.intraListing(args.period_start, args.period_end, token, signal),
);
export const icpView = createApiThunk(
    "icp/view",
    (args: { period_start: string; period_end: string }, token, signal) =>
        api.icpView(args.period_start, args.period_end, token, signal),
);
export const download = createApiThunk(
    "vat_returns/download",
    (args: { path: string }, token, signal) =>
        api.downloadFile(args.path, token, signal),
);
