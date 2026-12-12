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

import { useEffect, useSyncExternalStore } from "react";
import { useAuth } from "@/hooks/use_auth";
import { useAppDispatch } from "@/store/hooks";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { countries as fetchCountries } from "./slice";
import type { AddressFormat, Countries, NationalTaxCategory } from "./schemas";

// Fetched once for the whole app: the data changes only with a new server.
// After a failure the screens offer to load it again (`reloadCountries`).
interface CountriesState {
    data: Countries | null;
    failed: boolean;
}
let state: CountriesState = { data: null, failed: false };
let loading = false;
const subscribers = new Set<() => void>();

function subscribe(listener: () => void) {
    subscribers.add(listener);
    return () => {
        subscribers.delete(listener);
    };
}

function publish(next: CountriesState) {
    state = next;
    subscribers.forEach((listener) => listener());
}

/** Load the countries again after a failure. */
export function reloadCountries() {
    if (loading) return;
    publish({ data: state.data, failed: false });
}

/**
 * The countries with a pack (`GET /api/countries`) and whether loading
 * them failed; `data` is `null` while unknown.
 */
export function useCountriesState(): CountriesState {
    const dispatch = useAppDispatch();
    const { isLoggedIn } = useAuth();
    const snapshot = useSyncExternalStore(subscribe, () => state);

    useEffect(() => {
        if (!isLoggedIn || snapshot.data !== null || snapshot.failed) return;
        if (loading) return;
        loading = true;
        dispatch(fetchCountries({ silent: true }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => publish({ data, failed: false }),
                    onError: () => publish({ data: null, failed: true }),
                }),
            )
            .catch(() => publish({ data: null, failed: true }))
            .finally(() => {
                loading = false;
            });
    }, [dispatch, isLoggedIn, snapshot]);

    return snapshot;
}

/** The countries with a pack (`GET /api/countries`), `null` while unknown. */
export function useCountries(): Countries | null {
    return useCountriesState().data;
}

/** The address format of a country: its pack's, else the international one. */
export function addressFormatFor(
    data: Countries | null,
    country: string | null | undefined,
): AddressFormat | null {
    if (data === null) return null;
    const code = (country ?? "").trim().toUpperCase();
    const found = data.countries.find((c) => c.country === code);
    return found?.address_format ?? data.international_address_format;
}

/**
 * The international format built into the screens (a copy of
 * `countries/address.json`, checked by a test): the address form uses it
 * until the formats of the packs are loaded, or when loading them failed.
 */
export const BUILT_IN_INTERNATIONAL_FORMAT: AddressFormat = {
    line_style: "street_first",
    types: ["full_address"],
    postal_code_lookup: false,
    fields: [
        { field: "postal_code", label: "address.postal_code", required: true },
        {
            field: "settlement",
            label: "address.city",
            required: true,
            placeholder_key: "address.example_city",
        },
        {
            field: "name_of_public_space",
            label: "address.street",
            required: true,
            types: ["full_address"],
            placeholder_key: "address.example_full_street",
        },
        {
            field: "house_number",
            label: "address.house_number",
            required: true,
            types: ["full_address"],
        },
        {
            field: "door",
            label: "address.box",
            required: false,
            types: ["full_address"],
        },
    ],
};

/** The format for the address form: as `addressFormatFor`, else built in. */
export function addressFormatForForm(
    data: Countries | null,
    country: string | null | undefined,
): AddressFormat {
    return addressFormatFor(data, country) ?? BUILT_IN_INTERNATIONAL_FORMAT;
}

/**
 * The national VAT categories of a country's pack (Hungary); `null`: the
 * European ones.
 */
export function taxCategoriesFor(
    data: Countries | null,
    country: string | null | undefined,
): NationalTaxCategory[] | null {
    if (data === null) return null;
    const code = (country ?? "").trim().toUpperCase();
    return (
        data.countries.find((c) => c.country === code)?.tax_categories ?? null
    );
}

/** Whether a country can be the company's country. */
export function selectableForCompany(
    data: Countries | null,
    country: string,
): boolean {
    return (
        data?.countries.some((c) => c.country === country && c.selectable) ??
        true
    );
}
