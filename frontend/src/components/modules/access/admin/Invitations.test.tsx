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
        listInvitations: action("invitations"),
        listRoles: action("roles"),
        createInvitation: action("invite"),
        resendInvitation: action("resend"),
        revokeInvitation: action("revoke"),
    };
});

import Invitations from "./Invitations";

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

const invitation = (id: string, expired: boolean) => ({
    id,
    email: `${id}@example.com`,
    roles: [{ id: "r-verkoper", key: "verkoper", name: "Verkoper" }],
    invited_by: "me",
    created_at: "2026-12-18T10:00:00Z",
    expires_at: "2026-12-25T10:00:00Z",
    expired,
    sent_count: 2,
});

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

describe("invitations", () => {
    it("lists the open invitations with status and expiry", async () => {
        answer(
            "invitations",
            ok([invitation("new", false), invitation("old", true)]),
        );
        render(<Invitations />);
        const rows = await screen.findAllByTestId("invitation-row");
        expect(rows).toHaveLength(2);
        expect(
            within(rows[0]).getByText(t("access.invitations.open")),
        ).toBeInTheDocument();
        expect(
            within(rows[1]).getByText(t("access.invitations.expired")),
        ).toBeInTheDocument();
        expect(rows[0]).toHaveTextContent(t("access.role_names.verkoper"));
    });

    it("invites an address with the chosen roles", async () => {
        answer(
            "invite",
            ok({
                id: "i-1",
                expires_at: "2026-12-25T10:00:00Z",
                message: "sent",
            }),
        );
        render(<Invitations />);
        const form = within(screen.getByTestId("invite-form"));
        fireEvent.change(form.getByLabelText(t("access.invitations.email")), {
            target: { value: " new@example.com " },
        });
        // The transitional role is not offered.
        await form.findByRole("checkbox", {
            name: t("access.role_names.verkoper"),
        });
        expect(
            form.queryByRole("checkbox", {
                name: t("access.role_names.lid_overgang"),
            }),
        ).toBeNull();
        fireEvent.click(
            form.getByRole("checkbox", {
                name: t("access.role_names.verkoper"),
            }),
        );
        fireEvent.click(
            form.getByRole("button", { name: t("access.invitations.send") }),
        );
        await waitFor(() => expect(calls("invite")).toHaveLength(1));
        expect(calls("invite")[0].payload).toEqual({
            email: "new@example.com",
            role_ids: ["r-verkoper"],
            silent: true,
        });
        await waitFor(() =>
            expect(mocks.toast).toHaveBeenCalledWith(
                expect.objectContaining({
                    title: t("access.invitations.sent"),
                }),
            ),
        );
    });

    it("asks for the address and a role before sending", async () => {
        render(<Invitations />);
        const form = within(screen.getByTestId("invite-form"));
        fireEvent.click(
            form.getByRole("button", { name: t("access.invitations.send") }),
        );
        expect(
            form.getByText(t("access.invitations.email_required")),
        ).toBeInTheDocument();
        fireEvent.change(form.getByLabelText(t("access.invitations.email")), {
            target: { value: "new@example.com" },
        });
        fireEvent.click(
            form.getByRole("button", { name: t("access.invitations.send") }),
        );
        expect(screen.getByTestId("problem")).toHaveTextContent(
            t("access.members.at_least_one_role"),
        );
        expect(calls("invite")).toHaveLength(0);
    });

    it("cannot tick a role with permissions the user lacks", async () => {
        mocks.access = actor([
            "users:view",
            "users:administer",
            "contacts:view",
            "vat_returns:view",
        ]);
        render(<Invitations />);
        const form = within(screen.getByTestId("invite-form"));
        expect(
            await form.findByRole("checkbox", {
                name: t("access.role_names.boekhouder"),
            }),
        ).toBeEnabled();
        expect(
            form.getByRole("checkbox", {
                name: t("access.role_names.verkoper"),
            }),
        ).toBeDisabled();
        expect(
            form.getByRole("checkbox", {
                name: t("access.role_names.bedrijfsbeheerder"),
            }),
        ).toBeDisabled();
    });

    it("resends and revokes", async () => {
        answer("invitations", ok([invitation("new", false)]));
        answer(
            "resend",
            ok({
                id: "new",
                expires_at: "2026-12-26T10:00:00Z",
                message: "sent",
            }),
        );
        answer("revoke", ok({ message: "revoked" }));
        render(<Invitations />);
        const row = within(await screen.findByTestId("invitation-row"));
        fireEvent.click(
            row.getByRole("button", { name: t("access.invitations.resend") }),
        );
        await waitFor(() => expect(calls("resend")).toHaveLength(1));
        expect(calls("resend")[0].payload).toEqual({ id: "new", silent: true });
        await waitFor(() =>
            expect(
                row.getByRole("button", {
                    name: t("access.invitations.revoke"),
                }),
            ).toBeEnabled(),
        );
        fireEvent.click(
            row.getByRole("button", { name: t("access.invitations.revoke") }),
        );
        await waitFor(() => expect(calls("revoke")).toHaveLength(1));
    });

    it("shows only the list without users.administer", async () => {
        mocks.access = actor(["users:view"]);
        answer("invitations", ok([invitation("new", false)]));
        render(<Invitations />);
        await screen.findByTestId("invitation-row");
        expect(screen.queryByTestId("invite-form")).toBeNull();
        expect(screen.queryByRole("button")).toBeNull();
    });
});
