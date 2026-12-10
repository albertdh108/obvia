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

export const preview = createApiThunk(
    "year_end/preview",
    (args: { fiscal_year_id: string }, token, signal) =>
        api.preview(args.fiscal_year_id, token, signal),
);
export const simulate = createApiThunk(
    "year_end/simulate",
    (
        args: { fiscal_year_id: string; allocation: api.AllocationInput },
        token,
        signal,
    ) => api.simulate(args.fiscal_year_id, args.allocation, token, signal),
);
export const close = createApiThunk(
    "year_end/close",
    (
        args: {
            fiscal_year_id: string;
            updated_at: string;
            result_to_allocate: string;
            allocation: api.AllocationInput;
        },
        token,
        signal,
    ) =>
        api.close(
            args.fiscal_year_id,
            args.updated_at,
            args.result_to_allocate,
            args.allocation,
            token,
            signal,
        ),
);
