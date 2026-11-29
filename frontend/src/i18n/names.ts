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

import i18n, { DEFAULT_LANGUAGE, currentLocale } from "@/i18n";

// The server stores country and currency names in Hungarian. In Hungarian
// they are shown as they are; in other languages the browser supplies them.
function displayName(
    type: "region" | "currency",
    code: string,
    serverName: string,
): string {
    if ((i18n.resolvedLanguage ?? i18n.language) === DEFAULT_LANGUAGE) {
        return serverName;
    }
    try {
        return (
            new Intl.DisplayNames([currentLocale()], { type }).of(code) ??
            serverName
        );
    } catch {
        return serverName;
    }
}

/** Name of a country (ISO 3166 code) in the interface language. */
export function countryName(code: string, serverName: string): string {
    return displayName("region", code, serverName);
}

/** Name of a currency (ISO 4217 code) in the interface language. */
export function currencyName(code: string, serverName: string): string {
    return displayName("currency", code, serverName);
}
