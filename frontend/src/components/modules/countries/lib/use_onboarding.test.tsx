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

import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    tenant: "tenant-a",
}));

vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({
        isLoggedIn: true,
        hasActiveDatabase: true,
        claims: { active_tenant: mocks.tenant },
    }),
}));
vi.mock("@/store/hooks", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("./slice", () => ({
    onboardingStatus: (payload: unknown) => ({ kind: "status", payload }),
}));

import { onboardingChanged, useOnboarding } from "./use_onboarding";

describe("useOnboarding", () => {
    afterEach(() => {
        cleanup();
        onboardingChanged();
        mocks.dispatch.mockReset();
    });

    it("asks a refused company (403) once, not on every page", async () => {
        mocks.dispatch.mockImplementation(() => ({
            unwrap: async () => ({
                kind: "http_error",
                status: 403,
                body: { error: { message: "Geen toegang" } },
            }),
        }));

        const first = renderHook(() => useOnboarding());
        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalledTimes(1));
        expect(first.result.current).toBeNull();
        first.unmount();
        // The next page mounts the gate again.
        const second = renderHook(() => useOnboarding());
        await new Promise((resolve) => setTimeout(resolve, 20));

        expect(mocks.dispatch).toHaveBeenCalledTimes(1);
        expect(second.result.current).toBeNull();
    });

    it("asks again after another error", async () => {
        mocks.dispatch.mockImplementation(() => ({
            unwrap: async () => ({ kind: "network_error", offline: false }),
        }));

        renderHook(() => useOnboarding()).unmount();
        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalledTimes(1));
        await new Promise((resolve) => setTimeout(resolve, 20));
        renderHook(() => useOnboarding());

        await waitFor(() => expect(mocks.dispatch).toHaveBeenCalledTimes(2));
    });
});
