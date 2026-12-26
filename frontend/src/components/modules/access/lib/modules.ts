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

import type { AccessView } from "./use_access";

/**
 * Modules whose screens this build leaves out (`OBVIA_FEATURES`,
 * docs/build-profiles.md); none in the full build.
 */
const NOT_BUILT: readonly string[] = [
    ...(__OBVIA_PURCHASE_ORDERS__ ? [] : ["purchase_orders"]),
    ...(__OBVIA_APPROVALS__ ? [] : ["approvals"]),
];

/**
 * Whether the module (app) is active for the company (ADR 0017); a module
 * left out of this build never is.
 */
export function moduleActive(access: AccessView, module: string): boolean {
    return (
        !NOT_BUILT.includes(module) &&
        access.data?.inactive_modules?.includes(module) !== true
    );
}

/**
 * Pages of apps that own no permission of their own (ADR 0017): the page
 * needs its app active, besides its permission.
 */
const PAGE_APPS: Record<string, string> = {
    "vevo-korosites": "partner_reports",
    "szallito-korosites": "partner_reports",
    partnerkarton: "partner_reports",
    "vamaru-nyilatkozat": "vat_regimes",
};

/** The app a page needs active, if any. */
export function pageApp(pathname: string): string | undefined {
    return PAGE_APPS[pathname.split(/[?#]/)[0].split("/")[1] ?? ""];
}
