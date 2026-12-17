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
    tenant: "tenant-a" as string | null,
}));

vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({
        isLoggedIn: true,
        hasActiveDatabase: mocks.tenant !== null,
        claims: { active_tenant: mocks.tenant },
    }),
}));
vi.mock("@/store/hooks", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("./slice", () => ({
    loadAccess: (payload: unknown) => ({ kind: "access", payload }),
}));

import { accessChanged, noteRefusal, useAccess, useCan } from "./use_access";

function answer(permissions: string[], all = false) {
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
                },
            },
        }),
    }));
}

describe("useCan", () => {
    afterEach(() => {
        cleanup();
        accessChanged();
        mocks.dispatch.mockReset();
        mocks.tenant = "tenant-a";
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

    it("reads the permissions once per company and again after a switch", async () => {
        answer(["contacts:view"]);
        const first = renderHook(() => useCan("contacts", "view"));
        await waitFor(() => expect(first.result.current).toBe(true));
        renderHook(() => useCan("contacts", "view"));
        expect(mocks.dispatch).toHaveBeenCalledTimes(1);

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
    });

    it("gives every permission to the bedrijfsbeheerder", async () => {
        answer([], true);
        const { result } = renderHook(() => useCan("year_end", "close"));
        await waitFor(() => expect(result.current).toBe(true));
    });

    it("reads again after a refusal that contradicts the cache", async () => {
        answer(["bank:post"]);
        const { result } = renderHook(() => useCan("bank", "post"));
        await waitFor(() => expect(result.current).toBe(true));

        // A refusal of a permission the user does not hold changes nothing.
        act(() => noteRefusal("vat_returns:close"));
        expect(mocks.dispatch).toHaveBeenCalledTimes(1);

        answer([]);
        act(() => noteRefusal("bank:post"));
        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalledTimes(2));
        await waitFor(() => expect(result.current).toBe(false));
    });

    it("leaves the decision to the server when the permissions cannot be read", async () => {
        mocks.dispatch.mockImplementation(() => ({
            unwrap: async () => ({ kind: "http_error", status: 503 }),
        }));
        const { result } = renderHook(() => useAccess());
        await waitFor(() => expect(result.current.status).toBe("failed"));
        expect(result.current.can({ module: "bank", action: "post" })).toBe(
            true,
        );
    });

    it("has no permissions without a company", () => {
        mocks.tenant = null;
        const { result } = renderHook(() => useAccess());
        expect(result.current.status).toBe("none");
        expect(mocks.dispatch).not.toHaveBeenCalled();
    });
});
