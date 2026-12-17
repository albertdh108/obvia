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

// One copy for the whole app, read once per company: the menu, the pages
// and the buttons ask the same permissions.
type Entry =
    | { tenant: string; state: "ready"; data: AccessData }
    | { tenant: string; state: "failed" };

let cache: Entry | null = null;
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

/** Forget the permissions: they are read again (after a role change). */
export function accessChanged() {
    cache = null;
    loading = null;
    publish();
}

function holds(data: AccessData, key: string): boolean {
    return data.all || data.permissions.includes(key);
}

/**
 * A 403 for a permission the cache says the user holds: the roles changed
 * on the server, so the permissions are read again.
 */
export function noteRefusal(permission: string | undefined) {
    if (
        cache?.state === "ready" &&
        permission !== undefined &&
        holds(cache.data, permission)
    ) {
        accessChanged();
    }
}

onRefusal(noteRefusal);

export type AccessStatus = "none" | "loading" | "ready" | "failed";

export interface AccessView {
    /**
     * none: no login or no active company; loading; ready; failed: the
     * permissions could not be read, the screens show everything and the
     * server decides.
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

/** The user's permissions in the active company. */
export function useAccess(): AccessView {
    const dispatch = useAppDispatch();
    const { isLoggedIn, hasActiveDatabase, claims } = useAuth();
    const tenant = claims?.active_tenant ?? null;
    const ready = isLoggedIn && hasActiveDatabase && tenant !== null;
    const snapshot = useSyncExternalStore(subscribe, () => cache);

    useEffect(() => {
        if (!ready || tenant === null) return;
        if (snapshot?.tenant === tenant || loading === tenant) return;
        loading = tenant;
        dispatch(loadAccess({ silent: true }))
            .unwrap()
            .then((result) => {
                if (loading !== tenant) return;
                if (result.kind === "aborted") return;
                cache =
                    result.kind === "success"
                        ? { tenant, state: "ready", data: result.data.data }
                        : { tenant, state: "failed" };
                publish();
            })
            .catch(() => undefined)
            .finally(() => {
                if (loading === tenant) loading = null;
            });
    }, [dispatch, ready, tenant, snapshot]);

    if (!ready) return view("none", null);
    if (snapshot === null || snapshot.tenant !== tenant) {
        return view("loading", null);
    }
    return snapshot.state === "ready"
        ? view("ready", snapshot.data)
        : view("failed", null);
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
