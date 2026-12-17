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
import { isRefused } from "@/lib/api/notifyApiErrors";
import { onboardingStatus } from "./slice";
import type { OnboardingStatus } from "./schemas";

// One copy for the whole app, fetched once per company.
let cache: { tenant: string; status: OnboardingStatus } | null = null;
let loading: string | null = null;
// The company whose state the user may not read (403): not asked again on
// every page; the app then works as before.
let refused: string | null = null;
const subscribers = new Set<() => void>();

function subscribe(listener: () => void) {
    subscribers.add(listener);
    return () => {
        subscribers.delete(listener);
    };
}

/** Call after onboarding or the confirmation: the state is read again. */
export function onboardingChanged() {
    cache = null;
    loading = null;
    refused = null;
    subscribers.forEach((listener) => listener());
}

/**
 * The onboarding state of the active company; `null` while unknown (no
 * company, loading, or the request failed: the app then works as before).
 */
export function useOnboarding(): OnboardingStatus | null {
    const dispatch = useAppDispatch();
    const { isLoggedIn, hasActiveDatabase, claims } = useAuth();
    const tenant = claims?.active_tenant ?? null;
    const ready = isLoggedIn && hasActiveDatabase && tenant !== null;
    const snapshot = useSyncExternalStore(subscribe, () => cache);

    useEffect(() => {
        if (!ready || tenant === null) return;
        if (snapshot?.tenant === tenant || loading === tenant) return;
        if (refused === tenant) return;
        loading = tenant;
        dispatch(onboardingStatus({ silent: true }))
            .unwrap()
            .then((result) => {
                if (isRefused(result) && loading === tenant) refused = tenant;
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (loading !== tenant) return;
                        cache = { tenant, status: data };
                        subscribers.forEach((listener) => listener());
                    },
                });
            })
            .catch(() => undefined)
            .finally(() => {
                if (loading === tenant) loading = null;
            });
    }, [dispatch, ready, tenant, snapshot]);

    return ready && snapshot?.tenant === tenant ? snapshot.status : null;
}
