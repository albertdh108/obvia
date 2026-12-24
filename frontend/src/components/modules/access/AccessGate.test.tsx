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
import type { AccessView } from "./lib/use_access";

const mocks = vi.hoisted(() => ({
    access: null as unknown as AccessView,
}));

vi.mock("./lib/use_access", async (importOriginal) => ({
    ...(await importOriginal<typeof import("./lib/use_access")>()),
    useAccess: () => mocks.access,
}));

import { AccessGate } from "./AccessGate";

function access(status: AccessView["status"], permissions: string[]) {
    mocks.access = {
        status,
        data: null,
        can: ({ module, action }) =>
            status === "failed" || permissions.includes(`${module}:${action}`),
    };
}

function open(path: string) {
    render(
        <MemoryRouter initialEntries={[path]}>
            <AccessGate>
                <div>page</div>
            </AccessGate>
        </MemoryRouter>,
    );
}

describe("AccessGate", () => {
    afterEach(cleanup);

    it("opens a page with its permission", () => {
        access("ready", ["journal_entries:view"]);
        open("/konyveles/lista");
        expect(screen.getByText("page")).toBeInTheDocument();
    });

    it("shows the no access page without it", () => {
        access("ready", ["journal_entries:view"]);
        open("/konyveles/letrehozas");
        expect(screen.getByTestId("no-access")).toBeInTheDocument();
        expect(screen.queryByText("page")).toBeNull();
    });

    it("says so when the app of the page is not active (ADR 0017)", () => {
        access("ready", []);
        mocks.access = {
            ...mocks.access,
            data: {
                tenant: "t",
                all: true,
                permissions: [],
                roles: [],
                instance_admin: false,
                can_create_company: false,
                inactive_modules: ["followup"],
                hidden_modules: ["followup"],
            },
        };
        open("/fizetesi-felszolitas/lista");
        expect(screen.getByTestId("module-inactive")).toBeInTheDocument();
        cleanup();
        open("/konyveles/lista");
        expect(screen.queryByTestId("module-inactive")).toBeNull();
    });

    it("closes a page of an app without permissions of its own when it is off", () => {
        access("ready", ["accounting_reports:view", "purchase_invoices:view"]);
        mocks.access = {
            ...mocks.access,
            data: {
                tenant: "t",
                all: false,
                permissions: [],
                roles: [],
                instance_admin: false,
                can_create_company: false,
                inactive_modules: ["partner_reports"],
                hidden_modules: [],
            },
        };
        open("/partnerkarton");
        expect(screen.getByTestId("module-inactive")).toBeInTheDocument();
        cleanup();
        open("/vamaru-nyilatkozat/lista");
        expect(screen.getByText("page")).toBeInTheDocument();
    });

    it("waits while the permissions load and opens free pages at once", () => {
        access("loading", []);
        open("/bankkivonat/lista");
        expect(screen.queryByText("page")).toBeNull();
        expect(screen.queryByTestId("no-access")).toBeNull();
        open("/felhasznalo/beallitasok");
        expect(screen.getByText("page")).toBeInTheDocument();
    });
});
