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
import {
    isCompanyPackResponse,
    isCountriesResponse,
    isLegalMentionsResponse,
} from "./schemas";

/** The pack of the active company: its reports and formats. */
export function companyPack(token: string | null, signal?: AbortSignal) {
    return apiRequest("/api/countries/company", {
        method: "GET",
        token,
        signal,
        guard: isCompanyPackResponse,
    });
}

/** The countries with a pack, their address formats and the EU list. */
export function countries(token: string | null, signal?: AbortSignal) {
    return apiRequest("/api/countries", {
        method: "GET",
        token,
        signal,
        guard: isCountriesResponse,
    });
}

/** The legal mentions of a country on a date (YYYY-MM-DD). */
export function legalMentions(
    country: string,
    date: string,
    token: string | null,
    signal?: AbortSignal,
) {
    const q = encodeURIComponent;
    return apiRequest(
        `/api/countries/legal_mentions?country=${q(country)}&date=${q(date)}`,
        { method: "GET", token, signal, guard: isLegalMentionsResponse },
    );
}
