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

import type React from "react";
import {
    cleanup,
    fireEvent,
    render,
    screen,
    waitFor,
    within,
} from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import type { AccessData } from "../lib/service";
import { ROLES, actor } from "./admin_fixtures";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    responses: {} as Record<string, unknown>,
    access: null as unknown as AccessData,
    me: "me",
}));

vi.mock("react-router", () => ({
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({ claims: { sub: mocks.me }, hasActiveDatabase: true }),
}));
vi.mock("@/components/modules/access/lib/use_access", () => ({
    useAccess: () => ({
        status: "ready",
        data: mocks.access,
        can: ({ module, action }: { module: string; action: string }) =>
            mocks.access.all ||
            mocks.access.permissions.includes(`${module}:${action}`),
    }),
    useCan: (module: string, action: string) =>
        mocks.access.all ||
        mocks.access.permissions.includes(`${module}:${action}`),
    refreshAccess: vi.fn(),
}));
vi.mock("../lib/admin_slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        listRoles: action("roles"),
        createRole: action("create"),
        updateRole: action("update"),
        deleteRole: action("delete"),
    };
});

import Roles from "./Roles";

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

function answer(kind: string, result: unknown) {
    mocks.responses[kind] = result;
}

// Any key of the screens, checked by the screens' own types.
const t = i18n.t.bind(i18n) as unknown as (
    key: string,
    options?: Record<string, unknown>,
) => string;

beforeEach(() => {
    mocks.dispatch.mockReset();
    mocks.toast.mockReset();
    mocks.responses = {};
    mocks.access = actor("all");
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => mocks.responses[action.kind] ?? ok([]),
    }));
    answer("roles", ok(ROLES));
});
afterEach(cleanup);

async function roleRow(name: string) {
    const rows = await screen.findAllByTestId("role-row");
    const found = rows.find((r) => r.textContent?.includes(name));
    if (found === undefined) throw new Error(name);
    return within(found);
}

const cell = (module: string, action: string) =>
    `${t(`access.modules.${module}`)}: ${t(`access.actions.${action}`)}`;

describe("roles", () => {
    it("lists standard and custom roles; only custom ones can be changed", async () => {
        render(<Roles />);
        const standard = await roleRow(t("access.role_names.boekhouder"));
        expect(
            standard.getByText(t("access.roles.standard")),
        ).toBeInTheDocument();
        expect(
            standard.queryByRole("button", { name: t("access.roles.edit") }),
        ).toBeNull();
        expect(
            standard.queryByRole("button", { name: t("access.roles.delete") }),
        ).toBeNull();
        const custom = await roleRow("Kassa");
        expect(custom.getByText(t("access.roles.custom"))).toBeInTheDocument();
        expect(
            custom.getByRole("button", { name: t("access.roles.edit") }),
        ).toBeInTheDocument();
    });

    it("shows the permissions as a grid of areas and actions", async () => {
        render(<Roles />);
        const row = await roleRow(t("access.role_names.boekhouder"));
        fireEvent.click(
            row.getByRole("button", { name: t("access.roles.view") }),
        );
        const grid = within(screen.getByTestId("permission-grid"));
        expect(
            grid.getByText(t("access.modules.vat_returns")),
        ).toBeInTheDocument();
        expect(grid.getByText(t("access.actions.close"))).toBeInTheDocument();
        expect(
            grid.getByLabelText(cell("vat_returns", "view")),
        ).toBeInTheDocument();
        expect(grid.queryByLabelText(cell("vat_returns", "close"))).toBeNull();
        expect(
            screen.getByText(t("access.roles.standard_readonly")),
        ).toBeInTheDocument();
        expect(screen.queryByRole("checkbox")).toBeNull();
    });

    it("creates a role from scratch with the ticked permissions", async () => {
        answer("create", ok({ id: "r-new" }));
        render(<Roles />);
        fireEvent.click(
            await screen.findByRole("button", { name: t("access.roles.new") }),
        );
        const editor = within(screen.getByTestId("role-editor"));
        fireEvent.change(editor.getByLabelText(t("access.roles.name")), {
            target: { value: "Balie" },
        });
        const boxes = editor.getAllByRole("checkbox");
        fireEvent.click(boxes[0]);
        fireEvent.click(editor.getByRole("button", { name: t("access.save") }));
        await waitFor(() => expect(calls("create")).toHaveLength(1));
        expect(calls("create")[0].payload).toEqual({
            input: {
                name: "Balie",
                description: "",
                copy_from: null,
                permissions: ["users:view"],
            },
            silent: true,
        });
    });

    it("copies a role with only the permissions the user holds", async () => {
        mocks.access = actor([
            "users:view",
            "users:administer",
            "contacts:view",
            "contacts:create",
            "sales_invoices:view",
        ]);
        answer("create", ok({ id: "r-new" }));
        render(<Roles />);
        const row = await roleRow(t("access.role_names.verkoper"));
        fireEvent.click(
            row.getByRole("button", { name: t("access.roles.copy") }),
        );
        const editor = within(screen.getByTestId("role-editor"));
        expect(editor.getByLabelText(t("access.roles.name"))).toHaveValue(
            t("access.roles.copy_of", {
                name: t("access.role_names.verkoper"),
            }),
        );
        fireEvent.click(editor.getByRole("button", { name: t("access.save") }));
        await waitFor(() => expect(calls("create")).toHaveLength(1));
        expect(calls("create")[0].payload.input.permissions).toEqual([
            "contacts:view",
            "contacts:create",
            "sales_invoices:view",
        ]);
    });

    it("needs a name", async () => {
        render(<Roles />);
        fireEvent.click(
            await screen.findByRole("button", { name: t("access.roles.new") }),
        );
        const editor = within(screen.getByTestId("role-editor"));
        fireEvent.click(editor.getByRole("button", { name: t("access.save") }));
        expect(
            editor.getByText(t("access.roles.name_required")),
        ).toBeInTheDocument();
        expect(calls("create")).toHaveLength(0);
    });

    it("edits a custom role and shows the server's refusal", async () => {
        answer("update", {
            kind: "http_error",
            status: 403,
            body: { error: { message: "Held by a member you may not change" } },
        });
        render(<Roles />);
        const row = await roleRow("Kassa");
        fireEvent.click(
            row.getByRole("button", { name: t("access.roles.edit") }),
        );
        const editor = within(screen.getByTestId("role-editor"));
        const box = editor
            .getAllByRole("checkbox")
            .find((b) => b.getAttribute("data-state") === "checked");
        if (box === undefined) throw new Error("no ticked permission");
        fireEvent.click(box);
        fireEvent.click(editor.getByRole("button", { name: t("access.save") }));
        await waitFor(() =>
            expect(screen.getByTestId("problem")).toHaveTextContent(
                "Held by a member you may not change",
            ),
        );
        expect(calls("update")[0].payload.input).toEqual({
            id: "r-kassa",
            name: "Kassa",
            description: "Counter sales",
            permissions: [],
        });
    });

    it("deletes a custom role after a confirmation", async () => {
        answer("delete", ok({ message: "deleted" }));
        render(<Roles />);
        const row = await roleRow("Kassa");
        fireEvent.click(
            row.getByRole("button", { name: t("access.roles.delete") }),
        );
        fireEvent.click(
            within(screen.getByTestId("confirm")).getByRole("button", {
                name: t("access.members.confirm"),
            }),
        );
        await waitFor(() => expect(calls("delete")).toHaveLength(1));
        expect(calls("delete")[0].payload).toEqual({
            id: "r-kassa",
            silent: true,
        });
    });

    it("cannot tick a permission the user does not hold", async () => {
        mocks.access = actor([
            "users:view",
            "users:administer",
            "contacts:view",
        ]);
        render(<Roles />);
        fireEvent.click(
            await screen.findByRole("button", { name: t("access.roles.new") }),
        );
        const editor = within(screen.getByTestId("role-editor"));
        expect(
            editor.getByRole("checkbox", { name: cell("contacts", "view") }),
        ).toBeEnabled();
        expect(
            editor.getByRole("checkbox", {
                name: cell("vat_returns", "close"),
            }),
        ).toBeDisabled();
    });

    it("offers no changes without users.administer", async () => {
        mocks.access = actor(["users:view"]);
        render(<Roles />);
        const row = await roleRow("Kassa");
        expect(row.getAllByRole("button")).toHaveLength(1);
        expect(
            screen.queryByRole("button", { name: t("access.roles.new") }),
        ).toBeNull();
    });
});
