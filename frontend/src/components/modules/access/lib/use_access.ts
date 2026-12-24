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
import { onRefusal } from "@/lib/api/request";
import { loadAccess } from "./slice";
import type { AccessData } from "./service";
import {
    type AccessAction,
    type AccessModule,
    type Permission,
    pagePermission,
    permissionKey,
} from "./permissions";

// One copy for the whole app, per user and company: the menu, the pages
// and the buttons ask the same permissions. A re-read keeps the previous
// permissions on screen until the new ones arrive, so no page unmounts.
type Entry =
    | { key: string; state: "ready"; data: AccessData }
    | { key: string; state: "failed" };

interface Store {
    entry: Entry | null;
    /** The entry is to be read again (it stays shown meanwhile). */
    stale: boolean;
}

const REREAD_MS = 60_000;
const RETRY_MS = [5_000, 15_000, 60_000, 300_000];

let store: Store = { entry: null, stale: false };
let loading: string | null = null;
let lastRead = 0;
let failures = 0;
let retry: ReturnType<typeof setTimeout> | null = null;
const subscribers = new Set<() => void>();

function subscribe(listener: () => void) {
    subscribers.add(listener);
    return () => {
        subscribers.delete(listener);
    };
}

function set(next: Partial<Store>) {
    store = { ...store, ...next };
    subscribers.forEach((listener) => listener());
}

function stopRetry() {
    if (retry !== null) clearTimeout(retry);
    retry = null;
}

/** Forget the permissions (login, logout, another user or company). */
export function clearAccess() {
    stopRetry();
    loading = null;
    failures = 0;
    lastRead = 0;
    set({ entry: null, stale: false });
}

/**
 * Read the permissions again, showing the current ones meanwhile. Without
 * `force` at most once a minute (token refresh, window focus); a failed
 * read is retried at once.
 */
export function refreshAccess(force = false) {
    if (store.entry === null) return;
    const failed = store.entry.state === "failed";
    if (!force && !failed && Date.now() - lastRead < REREAD_MS) return;
    set({ stale: true });
}

/** Kept for the callers of R3: read the permissions again now. */
export function accessChanged() {
    refreshAccess(true);
}

function holds(data: AccessData, key: string): boolean {
    // Role AND module (ADR 0017): the permissions of an inactive app are
    // off, also for a role with all permissions.
    if (data.hidden_modules?.includes(key.split(":")[0]) === true) {
        return false;
    }
    return data.all || data.permissions.includes(key);
}

/** Whether the module (app) is active for the company (ADR 0017). */
export function moduleActive(access: AccessView, module: string): boolean {
    return access.data?.inactive_modules?.includes(module) !== true;
}

/**
 * A 403 for a permission the cache says the user holds: the roles changed
 * on the server, so the permissions are read again. A 403 for the second
 * factor too: its screen is shown from the permissions.
 */
export function noteRefusal(
    permission: string | undefined,
    code?: string | undefined,
) {
    if (code?.startsWith("two_factor_")) {
        refreshAccess(true);
        return;
    }
    if (
        store.entry?.state === "ready" &&
        permission !== undefined &&
        holds(store.entry.data, permission)
    ) {
        refreshAccess(true);
    }
}

onRefusal(noteRefusal);

if (typeof window !== "undefined") {
    window.addEventListener("focus", () => refreshAccess());
}

// The session as the auth provider last saw it.
let session: { key: string | null; token: string | null } = {
    key: null,
    token: null,
};

function keyOf(user: string, tenant: string | null) {
    return `${user}:${tenant ?? "-"}`;
}

/**
 * Called by the auth provider on every render: another user, company or a
 * logout clears the permissions; a new token (refresh, switch) reads them
 * again, at most once a minute.
 */
export function noteSession(
    user: string | null,
    tenant: string | null,
    token: string | null,
) {
    const key = user === null ? null : keyOf(user, tenant);
    if (key !== session.key) {
        if (session.key !== null || store.entry !== null) clearAccess();
    } else if (token !== session.token && token !== null) {
        refreshAccess();
    }
    session = { key, token };
}

export type AccessStatus = "none" | "loading" | "ready" | "failed";

export interface AccessView {
    /**
     * none: no login or no active company (`data` may still hold the
     * instance-level flags); loading; ready; failed: the permissions could
     * not be read, the screens show everything and the server decides.
     */
    status: AccessStatus;
    data: AccessData | null;
    can: (permission: Permission) => boolean;
}

function view(status: AccessStatus, data: AccessData | null): AccessView {
    return {
        status,
        data,
        can: (permission) =>
            status === "failed" ||
            (status === "ready" &&
                data !== null &&
                holds(data, permissionKey(permission))),
    };
}

function scheduleRetry() {
    stopRetry();
    const delay = RETRY_MS[Math.min(failures - 1, RETRY_MS.length - 1)];
    retry = setTimeout(() => {
        retry = null;
        refreshAccess(true);
    }, delay);
}

/** The user's permissions in the active company. */
export function useAccess(): AccessView {
    const dispatch = useAppDispatch();
    const { isLoggedIn, claims } = useAuth();
    const user = isLoggedIn ? (claims?.sub ?? null) : null;
    const tenant = claims?.active_tenant ?? null;
    const key = user === null ? null : keyOf(user, tenant);
    const snapshot = useSyncExternalStore(subscribe, () => store);

    useEffect(() => {
        if (key === null || loading === key) return;
        const current = snapshot.entry?.key === key;
        if (current && !snapshot.stale) return;
        loading = key;
        dispatch(loadAccess({ silent: true }))
            .unwrap()
            .then((result) => {
                if (loading !== key) return;
                if (result.kind === "aborted") return;
                lastRead = Date.now();
                // The answer must be about the company the user is in.
                if (
                    result.kind === "success" &&
                    result.data.data.tenant === tenant
                ) {
                    failures = 0;
                    stopRetry();
                    set({
                        entry: { key, state: "ready", data: result.data.data },
                        stale: false,
                    });
                    return;
                }
                failures += 1;
                // A failed re-read keeps the permissions already shown.
                const keep =
                    store.entry?.key === key && store.entry.state === "ready";
                set({
                    entry: keep ? store.entry : { key, state: "failed" },
                    stale: false,
                });
                scheduleRetry();
            })
            .catch(() => undefined)
            .finally(() => {
                if (loading === key) loading = null;
            });
    }, [dispatch, key, tenant, snapshot]);

    const entry = snapshot.entry?.key === key ? snapshot.entry : null;
    const data = entry?.state === "ready" ? entry.data : null;
    if (key === null || tenant === null) return view("none", data);
    if (entry === null) return view("loading", null);
    return entry.state === "ready" ? view("ready", data) : view("failed", null);
}

/** Whether the user may do `action` in `module` of the active company. */
export function useCan(module: AccessModule, action: AccessAction): boolean {
    return useAccess().can({ module, action });
}

/** Whether a page may be opened: its permission from the one map. */
export function canOpen(access: AccessView, path: string): boolean {
    const permission = pagePermission(path);
    if (permission === null || permission === undefined) return true;
    if (access.status === "none") return true;
    return access.can(permission);
}
