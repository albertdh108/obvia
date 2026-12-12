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
import { companyPack } from "./slice";
import type { CompanyPack } from "./schemas";

// One copy for the whole app: the menu, the forms and the defaults read the
// same pack, fetched once per company.
let cache: { tenant: string; pack: CompanyPack } | null = null;
let loading: string | null = null;
const subscribers = new Set<() => void>();

function subscribe(listener: () => void) {
    subscribers.add(listener);
    return () => {
        subscribers.delete(listener);
    };
}

function publish() {
    subscribers.forEach((listener) => listener());
}

/** Call after the owner profile is saved: the pack is read again. */
export function companyChanged() {
    cache = null;
    loading = null;
    publish();
}

// The active company, noted by the auth provider on every render: the
// defaults of a new record are read outside React.
let activeTenant: string | null = null;

/** The auth provider notes the active company (or none). */
export function noteActiveTenant(tenant: string | null) {
    activeTenant = tenant;
}

/**
 * The pack in the cache when it belongs to the active company: after a
 * switch to another company, a new record must not take the previous one's
 * country or currency.
 */
function activePack(): CompanyPack | null {
    return cache !== null && cache.tenant === activeTenant ? cache.pack : null;
}

/** The company's country once its pack is known, else `null`. */
export function companyCountry(): string | null {
    return activePack()?.country ?? null;
}

/** The default currency of the company's pack once known, else `null`. */
export function companyCurrency(): string | null {
    return activePack()?.currency ?? null;
}

/**
 * The pack of the active company, `null` while unknown (no company, still
 * loading or the request failed). Read again when the company changes.
 */
export function useCompanyPack(): CompanyPack | null {
    const dispatch = useAppDispatch();
    const { isLoggedIn, hasActiveDatabase, claims } = useAuth();
    const tenant = claims?.active_tenant ?? null;
    const ready = isLoggedIn && hasActiveDatabase && tenant !== null;
    const snapshot = useSyncExternalStore(subscribe, () => cache);

    useEffect(() => {
        if (!ready || tenant === null) return;
        if (snapshot?.tenant === tenant || loading === tenant) return;
        loading = tenant;
        dispatch(companyPack({ silent: true }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (loading !== tenant) return;
                        cache = { tenant, pack: data };
                        publish();
                    },
                }),
            )
            .catch(() => undefined)
            .finally(() => {
                if (loading === tenant) loading = null;
            });
    }, [dispatch, ready, tenant, snapshot]);

    return ready && snapshot?.tenant === tenant ? snapshot.pack : null;
}
