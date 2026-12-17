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

// Runs before every test file: the country data and the company's pack come
// from fixed test data instead of the server. A test can mock the hooks
// itself to change them.
import { vi } from "vitest";
import { COUNTRIES } from "./countries";

vi.mock(
    "@/components/modules/countries/lib/use_countries",
    async (importOriginal) => ({
        ...(await importOriginal<
            typeof import("@/components/modules/countries/lib/use_countries")
        >()),
        useCountries: () => COUNTRIES,
        useCountriesState: () => ({ data: COUNTRIES, failed: false }),
    }),
);
vi.mock(
    "@/components/modules/countries/lib/use_company_pack",
    async (importOriginal) => ({
        ...(await importOriginal<
            typeof import("@/components/modules/countries/lib/use_company_pack")
        >()),
        // Unknown pack: everything shows, as for a company not yet loaded.
        useCompanyPack: () => null,
    }),
);
// The permissions of the screens: every test user may do everything, as
// before R3; the access tests unmock this.
vi.mock(
    "@/components/modules/access/lib/use_access",
    async (importOriginal) => ({
        ...(await importOriginal<
            typeof import("@/components/modules/access/lib/use_access")
        >()),
        useAccess: () => ({
            status: "ready",
            data: {
                tenant: null,
                all: true,
                permissions: [],
                roles: [],
                instance_admin: false,
                can_create_company: true,
            },
            can: () => true,
        }),
        useCan: () => true,
    }),
);
