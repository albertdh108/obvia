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

export const overview = createApiThunk(
    "followup/overview",
    (args: { status: string }, token, signal) =>
        api.overview(args.status, token, signal),
);
export const overviewCsv = createApiThunk(
    "followup/overviewCsv",
    (args: { status: string }, token, signal) =>
        api.overviewCsv(args.status, token, signal),
);
export const count = createApiThunk(
    "followup/count",
    (_args: object, token, signal) => api.count(token, signal),
);
export const customer = createApiThunk(
    "followup/customer",
    (args: { id: string }, token, signal) =>
        api.customer(args.id, token, signal),
);
export const preview = createApiThunk(
    "followup/preview",
    (args: { id: string }, token, signal) =>
        api.preview(args.id, token, signal),
);
export const letter = createApiThunk(
    "followup/letter",
    (args: { id: string }, token, signal) => api.letter(args.id, token, signal),
);
export const send = createApiThunk(
    "followup/send",
    (
        args: { customer_id: string; channel: "email" | "letter"; to?: string },
        token,
        signal,
    ) => api.send(args, token, signal),
);
export const postpone = createApiThunk(
    "followup/postpone",
    (args: { customer_id: string; until: string | null }, token, signal) =>
        api.postpone(args, token, signal),
);
export const exclude = createApiThunk(
    "followup/exclude",
    (
        args: { customer_id: string; excluded: boolean; note?: string },
        token,
        signal,
    ) => api.exclude(args, token, signal),
);
export const note = createApiThunk(
    "followup/note",
    (args: { customer_id: string; note: string }, token, signal) =>
        api.note(args, token, signal),
);
export const block = createApiThunk(
    "followup/block",
    (
        args: { target: string; id: string; blocked: boolean; note: string },
        token,
        signal,
    ) => api.block(args, token, signal),
);
export const interestInvoice = createApiThunk(
    "followup/interestInvoice",
    (args: { customer_id: string; tax_id: string }, token, signal) =>
        api.interestInvoice(args, token, signal),
);
export const levels = createApiThunk(
    "followup/levels",
    (_args: object, token, signal) => api.levels(token, signal),
);
export const saveLevels = createApiThunk(
    "followup/saveLevels",
    (args: { levels: api.LevelInput[] }, token, signal) =>
        api.saveLevels(args.levels, token, signal),
);
export const settings = createApiThunk(
    "followup/settings",
    (_args: object, token, signal) => api.settings(token, signal),
);
export const saveSettings = createApiThunk(
    "followup/saveSettings",
    (
        args: {
            automatic: boolean;
            tolerance: string;
            consumer_damages_clause: boolean;
        },
        token,
        signal,
    ) => api.saveSettings(args, token, signal),
);
