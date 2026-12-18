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
import { ROLES, actor, member } from "./admin_fixtures";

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
        listMembers: action("members"),
        listRoles: action("roles"),
        setMemberRoles: action("set_roles"),
        suspendMember: action("suspend"),
        reactivateMember: action("reactivate"),
        removeMember: action("remove"),
    };
});

import Members from "./Members";

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});
const refused = (message: string) => ({
    kind: "http_error",
    status: 409,
    body: { error: { message } },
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
    mocks.me = "me";
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => mocks.responses[action.kind] ?? ok([]),
    }));
    answer("roles", ok(ROLES));
});
afterEach(cleanup);

async function rows() {
    return screen.findAllByTestId("member-row");
}

function row(all: HTMLElement[], name: string) {
    const found = all.find((r) => r.textContent?.includes(name));
    if (found === undefined) throw new Error(name);
    return within(found);
}

describe("members", () => {
    it("lists the members with roles and status, and marks the own row", async () => {
        answer(
            "members",
            ok([
                member("me", ["r-admin"]),
                member("bk", ["r-boekhouder"], "suspended"),
            ]),
        );
        render(<Members />);
        const all = await rows();
        expect(all).toHaveLength(2);
        const own = row(all, "me@example.com");
        expect(own.getByText(t("access.you"))).toBeInTheDocument();
        expect(own.getByTestId("refusal")).toHaveTextContent(
            t("access.refusals.self"),
        );
        const bk = row(all, "bk@example.com");
        expect(
            bk.getByText(t("access.role_names.boekhouder")),
        ).toBeInTheDocument();
        expect(bk.getByText(t("access.status_suspended"))).toBeInTheDocument();
        expect(
            bk.getByRole("button", { name: t("access.members.reactivate") }),
        ).toBeInTheDocument();
    });

    it("explains why a member with more permissions cannot be changed", async () => {
        mocks.access = actor([
            "users:view",
            "users:administer",
            "contacts:view",
            "vat_returns:view",
        ]);
        answer(
            "members",
            ok([
                member("me", ["r-boekhouder"]),
                member("boss", ["r-admin"]),
                member("bk", ["r-boekhouder"]),
            ]),
        );
        render(<Members />);
        const all = await rows();
        expect(row(all, "boss@").getByTestId("refusal")).toHaveTextContent(
            t("access.refusals.escalation"),
        );
        expect(
            row(all, "bk@").getByRole("button", {
                name: t("access.members.edit_roles"),
            }),
        ).toBeInTheDocument();
    });

    it("keeps the last administrator: no suspend or remove", async () => {
        mocks.me = "other";
        answer(
            "members",
            ok([
                member("admin", ["r-admin"]),
                member("other", ["r-boekhouder"]),
            ]),
        );
        render(<Members />);
        const admin = row(await rows(), "admin@");
        expect(
            admin.getByRole("button", { name: t("access.members.suspend") }),
        ).toBeDisabled();
        expect(
            admin.getByRole("button", { name: t("access.members.remove") }),
        ).toBeDisabled();
        expect(admin.getByTestId("refusal")).toHaveTextContent(
            t("access.refusals.last_admin"),
        );
    });

    it("changes the roles of a member", async () => {
        answer(
            "members",
            ok([member("me", ["r-admin"]), member("bk", ["r-boekhouder"])]),
        );
        answer("set_roles", ok({ message: "saved" }));
        render(<Members />);
        const bk = row(await rows(), "bk@");
        fireEvent.click(
            bk.getByRole("button", { name: t("access.members.edit_roles") }),
        );
        const editor = within(screen.getByTestId("role-editor"));
        // The transitional role is not offered to a member without it.
        expect(
            editor.queryByLabelText(t("access.role_names.lid_overgang")),
        ).toBeNull();
        fireEvent.click(
            editor.getByRole("checkbox", {
                name: t("access.role_names.verkoper"),
            }),
        );
        fireEvent.click(editor.getByRole("button", { name: t("access.save") }));
        await waitFor(() => expect(calls("set_roles")).toHaveLength(1));
        expect(calls("set_roles")[0].payload).toEqual({
            user_id: "bk",
            role_ids: ["r-boekhouder", "r-verkoper"],
            silent: true,
        });
        await waitFor(() => expect(mocks.toast).toHaveBeenCalled());
    });

    it("refuses an empty role list before asking the server", async () => {
        answer(
            "members",
            ok([member("me", ["r-admin"]), member("bk", ["r-boekhouder"])]),
        );
        render(<Members />);
        const bk = row(await rows(), "bk@");
        fireEvent.click(
            bk.getByRole("button", { name: t("access.members.edit_roles") }),
        );
        const editor = within(screen.getByTestId("role-editor"));
        fireEvent.click(
            editor.getByRole("checkbox", {
                name: t("access.role_names.boekhouder"),
            }),
        );
        fireEvent.click(editor.getByRole("button", { name: t("access.save") }));
        expect(screen.getByTestId("problem")).toHaveTextContent(
            t("access.members.at_least_one_role"),
        );
        expect(calls("set_roles")).toHaveLength(0);
    });

    it("suspends after a confirmation and shows the server's refusal", async () => {
        answer(
            "members",
            ok([member("me", ["r-admin"]), member("other", ["r-admin"])]),
        );
        answer("suspend", refused("The last administrator stays"));
        render(<Members />);
        const other = row(await rows(), "other@");
        fireEvent.click(
            other.getByRole("button", { name: t("access.members.suspend") }),
        );
        const confirm = within(screen.getByTestId("confirm"));
        fireEvent.click(
            confirm.getByRole("button", { name: t("access.members.confirm") }),
        );
        await waitFor(() =>
            expect(screen.getByTestId("problem")).toHaveTextContent(
                "The last administrator stays",
            ),
        );
        expect(calls("suspend")[0].payload).toEqual({
            id: "other",
            silent: true,
        });
    });

    it("removes a member after a confirmation", async () => {
        answer(
            "members",
            ok([member("me", ["r-admin"]), member("bk", ["r-boekhouder"])]),
        );
        answer("remove", ok({ message: "removed" }));
        render(<Members />);
        const bk = row(await rows(), "bk@");
        fireEvent.click(
            bk.getByRole("button", { name: t("access.members.remove") }),
        );
        fireEvent.click(
            within(screen.getByTestId("confirm")).getByRole("button", {
                name: t("access.members.confirm"),
            }),
        );
        await waitFor(() => expect(calls("remove")).toHaveLength(1));
        expect(calls("remove")[0].payload).toEqual({ id: "bk", silent: true });
    });

    it("shows the transitional role notice to who administers users", async () => {
        answer(
            "members",
            ok([member("me", ["r-admin"]), member("lid", ["r-lid"])]),
        );
        render(<Members />);
        expect(
            await screen.findByTestId("transition-notice"),
        ).toHaveTextContent(t("access.transition.text", { count: 1 }));
    });

    it("hides the buttons without users.administer", async () => {
        mocks.access = actor(["users:view"]);
        answer(
            "members",
            ok([member("me", ["r-boekhouder"]), member("lid", ["r-lid"])]),
        );
        render(<Members />);
        await rows();
        expect(screen.queryByRole("button")).toBeNull();
        expect(screen.queryByTestId("transition-notice")).toBeNull();
    });

    it("says it is loading, or that loading failed, instead of no members", async () => {
        mocks.dispatch.mockImplementation(() => ({
            unwrap: () => new Promise(() => undefined),
        }));
        render(<Members />);
        expect(screen.getByTestId("list-loading")).toBeInTheDocument();
        expect(screen.queryByText(t("access.members.empty"))).toBeNull();
        cleanup();
        mocks.dispatch.mockImplementation(() => ({
            unwrap: async () => ({ kind: "http_error", status: 500 }),
        }));
        render(<Members />);
        expect(await screen.findByTestId("list-failed")).toHaveTextContent(
            t("access.load_failed"),
        );
        expect(screen.queryByText(t("access.members.empty"))).toBeNull();
    });
});
