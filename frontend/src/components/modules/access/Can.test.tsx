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
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AccessView } from "./lib/use_access";

const mocks = vi.hoisted(() => ({
    access: null as unknown as AccessView,
}));

vi.mock("./lib/use_access", async (importOriginal) => ({
    ...(await importOriginal<typeof import("./lib/use_access")>()),
    useAccess: () => mocks.access,
}));

import { AppOn } from "./Can";

function inactive(modules: string[]) {
    mocks.access = {
        status: "ready",
        data: {
            tenant: "t",
            all: true,
            permissions: [],
            roles: [],
            instance_admin: false,
            can_create_company: false,
            inactive_modules: modules,
        },
        can: () => true,
    };
}

describe("AppOn (ADR 0017)", () => {
    afterEach(cleanup);

    it("hides the Intervat XML download while be_intervat is off", () => {
        inactive(["be_intervat"]);
        render(
            <AppOn app="be_intervat">
                <button>XML</button>
            </AppOn>,
        );
        expect(screen.queryByText("XML")).toBeNull();
    });

    it("shows it while the app is active", () => {
        inactive(["followup"]);
        render(
            <AppOn app="be_intervat">
                <button>XML</button>
            </AppOn>,
        );
        expect(screen.getByText("XML")).toBeInTheDocument();
    });
});
