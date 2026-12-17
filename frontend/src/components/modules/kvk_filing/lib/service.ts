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
import { isKvkFilingResponse } from "./schemas";

const BASE = "/api/kvk_filing";
const q = encodeURIComponent;

export interface KvkQuery {
    fiscal_year_id: string;
    /** "micro" or "small"; empty: by the size class. */
    model: string;
    employees: string;
    previous_employees: string;
}

/** The query string; empty fields are left out. */
export function kvkQuery(query: KvkQuery): string {
    return (Object.entries(query) as [string, string][])
        .filter(([, value]) => value.trim() !== "")
        .map(([key, value]) => `${key}=${q(value.trim())}`)
        .join("&");
}

export const kvkPath = {
    view: (query: KvkQuery) => `${BASE}/view?${kvkQuery(query)}`,
    pdf: (query: KvkQuery) => `${BASE}/pdf?${kvkQuery(query)}`,
};

export function kvkView(
    query: KvkQuery,
    token: string | null,
    signal?: AbortSignal,
) {
    return apiRequest(kvkPath.view(query), {
        method: "GET",
        token,
        signal,
        guard: isKvkFilingResponse,
    });
}
