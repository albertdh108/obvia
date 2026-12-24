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

import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.unmock("./use_access");

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    user: "user-1",
    tenant: "tenant-a" as string | null,
}));

vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({
        isLoggedIn: true,
        hasActiveDatabase: mocks.tenant !== null,
        claims: { sub: mocks.user, active_tenant: mocks.tenant },
    }),
}));
vi.mock("@/store/hooks", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("./slice", () => ({
    loadAccess: (payload: unknown) => ({ kind: "access", payload }),
}));

import {
    clearAccess,
    moduleActive,
    noteRefusal,
    noteSession,
    refreshAccess,
    useAccess,
    useCan,
} from "./use_access";

function answer(permissions: string[], all = false, extra: object = {}) {
    mocks.dispatch.mockImplementation(() => ({
        unwrap: async () => ({
            kind: "success",
            status: 200,
            data: {
                data: {
                    tenant: mocks.tenant,
                    all,
                    permissions,
                    roles: [],
                    instance_admin: false,
                    can_create_company: false,
                    ...extra,
                },
            },
        }),
    }));
}

describe("useCan", () => {
    afterEach(() => {
        cleanup();
        clearAccess();
        mocks.dispatch.mockReset();
        mocks.user = "user-1";
        mocks.tenant = "tenant-a";
        vi.useRealTimers();
    });

    it("is false while loading, then follows the permissions", async () => {
        answer(["sales_invoices:view", "sales_invoices:post"]);
        const { result } = renderHook(() => ({
            post: useCan("sales_invoices", "post"),
            close: useCan("vat_returns", "close"),
        }));
        expect(result.current.post).toBe(false);
        await waitFor(() => expect(result.current.post).toBe(true));
        expect(result.current.close).toBe(false);
    });

    it("reads the permissions once per user and company", async () => {
        answer(["contacts:view"]);
        const first = renderHook(() => useCan("contacts", "view"));
        await waitFor(() => expect(first.result.current).toBe(true));
        renderHook(() => useCan("contacts", "view"));
        expect(mocks.dispatch).toHaveBeenCalledTimes(1);

        // Another company.
        mocks.tenant = "tenant-b";
        answer([]);
        const second = renderHook(() => useCan("contacts", "view"));
        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalledTimes(2));
        await waitFor(() =>
            expect(renderHook(() => useAccess()).result.current.status).toBe(
                "ready",
            ),
        );
        expect(second.result.current).toBe(false);

        // Another user in the same company never sees the first one's.
        mocks.user = "user-2";
        answer(["bank:post"]);
        const third = renderHook(() => ({
            contacts: useCan("contacts", "view"),
            bank: useCan("bank", "post"),
        }));
        expect(third.result.current.contacts).toBe(false);
        await waitFor(() => expect(third.result.current.bank).toBe(true));
        expect(mocks.dispatch).toHaveBeenCalledTimes(3);
    });

    it("clears on logout and on another user", async () => {
        answer(["contacts:view"]);
        noteSession("user-1", "tenant-a", "t1");
        const { result } = renderHook(() => useAccess());
        await waitFor(() => expect(result.current.status).toBe("ready"));
        act(() => noteSession(null, null, null));
        expect(result.current.status).toBe("loading");
    });

    it("gives every permission to the bedrijfsbeheerder", async () => {
        answer([], true);
        const { result } = renderHook(() => useCan("year_end", "close"));
        await waitFor(() => expect(result.current).toBe(true));
    });

    it("turns off the permissions of an inactive app, also for the bedrijfsbeheerder", async () => {
        // ADR 0017: role AND module.
        answer([], true, {
            inactive_modules: ["followup"],
            hidden_modules: ["followup"],
        });
        const { result } = renderHook(() => ({
            followup: useCan("followup", "view"),
            invoices: useCan("sales_invoices", "view"),
            access: useAccess(),
        }));
        await waitFor(() => expect(result.current.invoices).toBe(true));
        expect(result.current.followup).toBe(false);
        expect(moduleActive(result.current.access, "followup")).toBe(false);
        expect(moduleActive(result.current.access, "payments")).toBe(true);
    });

    it("reads again after a contradicting refusal, keeping the page", async () => {
        answer(["bank:post"]);
        const { result } = renderHook(() => useAccess());
        await waitFor(() => expect(result.current.status).toBe("ready"));

        // A refusal of a permission the user does not hold changes nothing.
        act(() => noteRefusal("vat_returns:close"));
        expect(mocks.dispatch).toHaveBeenCalledTimes(1);

        let release: () => void = () => undefined;
        mocks.dispatch.mockImplementation(() => ({
            unwrap: () =>
                new Promise((resolve) => {
                    release = () =>
                        resolve({
                            kind: "success",
                            status: 200,
                            data: {
                                data: {
                                    tenant: mocks.tenant,
                                    all: false,
                                    permissions: [],
                                    roles: [],
                                    instance_admin: false,
                                    can_create_company: false,
                                },
                            },
                        });
                }),
        }));
        act(() => noteRefusal("bank:post"));
        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalledTimes(2));
        // While re-reading the page stays, with the previous permissions.
        expect(result.current.status).toBe("ready");
        expect(result.current.can({ module: "bank", action: "post" })).toBe(
            true,
        );
        await act(async () => release());
        await waitFor(() =>
            expect(result.current.can({ module: "bank", action: "post" })).toBe(
                false,
            ),
        );
    });

    it("re-reads on a new token or focus at most once a minute", async () => {
        answer(["contacts:view"]);
        noteSession("user-1", "tenant-a", "t1");
        const { result } = renderHook(() => useAccess());
        await waitFor(() => expect(result.current.status).toBe("ready"));
        act(() => noteSession("user-1", "tenant-a", "t2"));
        act(() => window.dispatchEvent(new Event("focus")));
        expect(mocks.dispatch).toHaveBeenCalledTimes(1);

        const now = Date.now();
        vi.spyOn(Date, "now").mockReturnValue(now + 61_000);
        act(() => window.dispatchEvent(new Event("focus")));
        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalledTimes(2));
        vi.restoreAllMocks();
    });

    it("retries after a failure and leaves the decision to the server meanwhile", async () => {
        mocks.dispatch.mockImplementation(() => ({
            unwrap: async () => ({ kind: "http_error", status: 503 }),
        }));
        const { result } = renderHook(() => useAccess());
        await waitFor(() => expect(result.current.status).toBe("failed"));
        expect(result.current.can({ module: "bank", action: "post" })).toBe(
            true,
        );
        answer(["contacts:view"]);
        // The next focus retries at once.
        act(() => refreshAccess());
        await waitFor(() => expect(result.current.status).toBe("ready"));
        expect(result.current.can({ module: "bank", action: "post" })).toBe(
            false,
        );
    });

    it("does not take permissions of another company", async () => {
        answer(["contacts:view"], false, { tenant: "tenant-other" });
        const { result } = renderHook(() => useAccess());
        await waitFor(() => expect(result.current.status).toBe("failed"));
    });

    it("reads the instance flags without a company", async () => {
        mocks.tenant = null;
        answer([], false, { can_create_company: true });
        const { result } = renderHook(() => useAccess());
        await waitFor(() =>
            expect(result.current.data?.can_create_company).toBe(true),
        );
        expect(result.current.status).toBe("none");
        expect(result.current.can({ module: "contacts", action: "view" })).toBe(
            false,
        );
    });
});
