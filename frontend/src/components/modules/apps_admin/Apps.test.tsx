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

import {
    cleanup,
    fireEvent,
    render,
    screen,
    waitFor,
} from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    changed: vi.fn(),
    responses: {} as Record<string, unknown>,
    admin: true,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("../access/lib/use_access", () => ({
    useCan: (module: string, action: string) =>
        mocks.admin || !(module === "company" && action === "administer"),
    accessChanged: mocks.changed,
}));
vi.mock("./lib/service", async (original) => {
    const actual = await original<typeof import("./lib/service")>();
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        ...actual,
        listModules: action("list"),
        activateModule: action("activate"),
        deactivateModule: action("deactivate"),
    };
});

import Apps from "./Apps";
import type { ModuleInfo } from "./lib/service";

const names = (en: string) => ({ nl: en, en, fr: en, hu: en });

function module(
    id: string,
    active: boolean,
    extra: Partial<ModuleInfo> = {},
): ModuleInfo {
    return {
        id,
        name: names(`Name ${id}`),
        summary: names(`About ${id}`),
        category: "accounting",
        depends: [],
        country: null,
        default_active: true,
        built: true,
        active,
        available: true,
        effective: active,
        required_by: [],
        ...extra,
    };
}

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const LIST = [
    module("partner_reports", true, { required_by: ["followup"] }),
    module("followup", false, { depends: ["partner_reports"] }),
    module("be_intervat", false, { country: "BE", available: false }),
];

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

beforeEach(() => {
    mocks.admin = true;
    mocks.responses = { list: ok(LIST) };
    mocks.dispatch.mockReset();
    mocks.toast.mockReset();
    mocks.changed.mockReset();
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => mocks.responses[action.kind] ?? ok([]),
    }));
});

afterEach(cleanup);

describe("the Apps screen", () => {
    it("lists the modules with their dependencies and state", async () => {
        render(<Apps />);
        expect(await screen.findByText("Name followup")).toBeInTheDocument();
        expect(
            screen.getByTestId("required-partner_reports"),
        ).toHaveTextContent("Name followup");
        // An active module that another active module needs cannot be
        // deactivated; a module of another country cannot be activated.
        expect(screen.getByTestId("deactivate-partner_reports")).toBeDisabled();
        expect(screen.queryByTestId("activate-be_intervat")).toBeNull();
        expect(screen.queryByTestId("only-admin")).toBeNull();
    });

    it("activates a module with its dependencies and refreshes the menus", async () => {
        mocks.responses.activate = ok([
            module("partner_reports", true, { required_by: ["followup"] }),
            module("followup", true, { depends: ["partner_reports"] }),
            LIST[2],
        ]);
        render(<Apps />);
        fireEvent.click(await screen.findByTestId("activate-followup"));
        await waitFor(() => expect(mocks.changed).toHaveBeenCalled());
        expect(calls("activate")[0].payload).toEqual({
            id: "followup",
            silent: true,
        });
        expect(await screen.findByTestId("deactivate-followup")).toBeEnabled();
        expect(mocks.toast).toHaveBeenCalledWith(
            expect.objectContaining({ type: "success" }),
        );
    });

    it("shows the refusal of the server", async () => {
        mocks.responses.list = ok([
            module("partner_reports", true),
            module("followup", true),
        ]);
        mocks.responses.deactivate = {
            kind: "http_error",
            status: 409,
            body: { error: { message: "Required by an active module" } },
        };
        render(<Apps />);
        fireEvent.click(
            await screen.findByTestId("deactivate-partner_reports"),
        );
        expect(await screen.findByTestId("problem")).toBeInTheDocument();
        expect(mocks.changed).not.toHaveBeenCalled();
    });

    it("only shows the list to a member who is not the bedrijfsbeheerder", async () => {
        mocks.admin = false;
        render(<Apps />);
        expect(await screen.findByText("Name followup")).toBeInTheDocument();
        expect(screen.getByTestId("only-admin")).toBeInTheDocument();
        expect(screen.queryByTestId("activate-followup")).toBeNull();
    });
});
