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
let cache: Countries | null = null;
let loading = false;
const subscribers = new Set<() => void>();

function subscribe(listener: () => void) {
    subscribers.add(listener);
    return () => {
        subscribers.delete(listener);
    };
}

/** The countries with a pack (`GET /api/countries`), `null` while unknown. */
export function useCountries(): Countries | null {
    const dispatch = useAppDispatch();
    const { isLoggedIn } = useAuth();
    const snapshot = useSyncExternalStore(subscribe, () => cache);

    useEffect(() => {
        if (!isLoggedIn || snapshot !== null || loading) return;
        loading = true;
        dispatch(fetchCountries({ silent: true }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        cache = data;
                        subscribers.forEach((listener) => listener());
                    },
                }),
            )
            .catch(() => undefined)
            .finally(() => {
                loading = false;
            });
    }, [dispatch, isLoggedIn, snapshot]);

    return snapshot;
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
