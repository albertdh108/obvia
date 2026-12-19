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

import { cleanup, render, screen } from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AccessView } from "@/components/modules/access/lib/use_access";

const mocks = vi.hoisted(() => ({
    permissions: [] as string[],
    loggedIn: true,
}));

vi.mock("@/components/modules/access/lib/use_access", async (original) => ({
    ...(await original<
        typeof import("@/components/modules/access/lib/use_access")
    >()),
    useAccess: (): AccessView => ({
        status: "ready",
        data: null,
        can: ({ module, action }) =>
            mocks.permissions.includes(`${module}:${action}`),
    }),
}));
vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({
        isLoggedIn: mocks.loggedIn,
        hasActiveDatabase: true,
    }),
}));
vi.mock("@/components/modules/countries/lib/use_company_pack", () => ({
    useCompanyPack: () => null,
}));
vi.mock("@/hooks/use_theme", () => ({
    useTheme: () => ({ setTheme: () => undefined }),
}));
vi.mock("@/hooks/use_activate_database", () => ({
    useActivateDatabase: () => () => Promise.resolve(true),
}));
vi.mock("@/store/hooks", () => ({
    useAppDispatch: () => () => ({
        unwrap: () =>
            Promise.resolve({
                kind: "success",
                data: { data: [{ id: "t1", name: "Proef BV" }] },
            }),
        abort: () => undefined,
    }),
    useAppSelector: (select: (state: unknown) => unknown) =>
        select({
            auth: {
                login: {
                    claims: { active_tenant: "t1" },
                    user: { first_name: "Ann", email: "ann@example.com" },
                },
            },
        }),
}));

import { TopBar } from "./TopBar";

function open(path: string) {
    render(
        <MemoryRouter initialEntries={[path]}>
            <TopBar />
        </MemoryRouter>,
    );
}

describe("the top bar", () => {
    afterEach(cleanup);

    it("shows the app of the page with the items the role may open", async () => {
        mocks.loggedIn = true;
        mocks.permissions = ["quotes:view", "sales_invoices:view"];
        open("/szamla/reszletek/1");
        expect(screen.getByTestId("app-name")).toHaveTextContent("Értékesítés");
        const menu = screen.getByTestId("app-menu");
        expect(menu).toHaveTextContent("Árajánlatok");
        // The customers need contacts:view.
        expect(menu.querySelectorAll("a")).toHaveLength(2);
        const current = menu.querySelector('[aria-current="page"]');
        expect(current?.getAttribute("href")).toBe("/szamla/lista");
        expect(await screen.findByText("Proef BV")).toBeInTheDocument();
    });

    it("has no app menu on the start page and links back to it elsewhere", () => {
        mocks.loggedIn = true;
        mocks.permissions = [];
        open("/vezerlopult");
        expect(screen.queryByTestId("app-name")).toBeNull();
        expect(screen.queryByTestId("app-menu")).toBeNull();
        cleanup();
        mocks.permissions = ["bank:view"];
        open("/bankkivonat/lista");
        const apps = screen.getAllByRole("link")[0];
        expect(apps.getAttribute("href")).toBe("/vezerlopult");
    });

    it("offers login and registration when logged out", () => {
        mocks.loggedIn = false;
        open("/");
        expect(screen.getByText("Bejelentkezés")).toBeInTheDocument();
        expect(screen.queryByTestId("company-switcher")).toBeNull();
    });
});
