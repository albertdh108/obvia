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

import { apiRequest } from "@/lib/api/request";
import type { AllocationField } from "./allocation";
import {
    isYearEndClosedResponse,
    isYearEndPreviewResponse,
    isYearEndSimulationResponse,
} from "./schemas";

const BASE = "/api/year_end";
const q = encodeURIComponent;

export type AllocationInput = Record<AllocationField, string>;

/** Checks, result and allocation accounts of a fiscal year to close. */
export function preview(
    fiscalYearId: string,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/preview?fiscal_year_id=${q(fiscalYearId)}`, {
        method: "GET",
        token,
        signal,
        guard: isYearEndPreviewResponse,
    });
}

/** The entries the closing would post with this allocation; nothing is saved. */
export function simulate(
    fiscalYearId: string,
    allocation: AllocationInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/simulate`, {
        method: "POST",
        token,
        signal,
        guard: isYearEndSimulationResponse,
        body: { fiscal_year_id: fiscalYearId, allocation },
    });
}

/** Posts the allocation and the opening entry and closes the year: final. */
export function close(
    fiscalYearId: string,
    updatedAt: string,
    resultToAllocate: string,
    allocation: AllocationInput,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(`${BASE}/close`, {
        method: "POST",
        token,
        signal,
        guard: isYearEndClosedResponse,
        body: {
            fiscal_year_id: fiscalYearId,
            updated_at: updatedAt,
            result_to_allocate: resultToAllocate,
            allocation,
        },
    });
}
