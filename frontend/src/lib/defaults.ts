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

import {
    companyCountry,
    companyCurrency,
} from "@/components/modules/countries/lib/use_company_pack";

// Defaults for new records: the country and currency the user chose last,
// so a company outside Hungary does not have to change them every time.

const COUNTRY_KEY = "obvia.country";
const CURRENCY_KEY = "obvia.currency";

function read(key: string, fallback: string): string {
    try {
        return localStorage.getItem(key) ?? fallback;
    } catch {
        return fallback;
    }
}

function remember(key: string, value: string, pattern: RegExp): void {
    try {
        if (pattern.test(value)) {
            localStorage.setItem(key, value);
        }
    } catch {
        // Storage may be unavailable; the defaults then stay as they were.
    }
}

/**
 * The country for a new record: the company's country (decision 5); while it
 * is not known, the one last chosen, otherwise Hungary (as upstream).
 */
export function preferredCountry(): string {
    return companyCountry() ?? read(COUNTRY_KEY, "HU");
}

export function rememberCountry(countryCode: string): void {
    remember(COUNTRY_KEY, countryCode, /^[A-Z]{2}$/);
}

/**
 * The currency for a new record: the company pack's currency; while it is
 * not known, the one last chosen, otherwise forint (as upstream).
 */
export function preferredCurrency(): string {
    return companyCurrency() ?? read(CURRENCY_KEY, "HUF");
}

export function rememberCurrency(currencyCode: string): void {
    remember(CURRENCY_KEY, currencyCode, /^[A-Z]{3}$/);
}
