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
    save: vi.fn(),
}));

vi.mock("react-router", () => ({
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/components/modules/vat_returns/lib/helpers", () => ({
    saveBlob: mocks.save,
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
        listAudit: action("audit"),
        listMembers: action("members"),
        listRoles: action("roles"),
        exportAudit: action("export"),
    };
});

import AuditLog from "./AuditLog";

const ok = (data: unknown, meta?: unknown) => ({
    kind: "success",
    status: 200,
    data: meta === undefined ? { data } : { data, meta },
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

const ENTRIES = [
    {
        id: "e-1",
        at: "2026-12-18T10:00:00Z",
        actor_user_id: "me",
        actor_kind: "user",
        event: "role_granted",
        subject_user_id: "bk",
        role_id: "r-boekhouder",
        detail: {},
    },
    {
        id: "e-2",
        at: "2026-12-18T11:00:00Z",
        actor_user_id: "bk",
        actor_kind: "user",
        event: "denied",
        subject_user_id: null,
        role_id: null,
        detail: {
            permission: "vat_returns:close",
            method: "POST",
            route: "/api/vat_returns/close",
        },
    },
    {
        id: "e-3",
        at: "2026-12-17T09:00:00Z",
        actor_user_id: null,
        actor_kind: "migration",
        event: "role_granted",
        subject_user_id: "me",
        role_id: "r-admin",
        detail: {},
    },
];

beforeEach(() => {
    mocks.dispatch.mockReset();
    mocks.toast.mockReset();
    mocks.save.mockReset();
    mocks.responses = {};
    mocks.access = actor("all");
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => mocks.responses[action.kind] ?? ok([]),
    }));
    answer("roles", ok(ROLES));
    answer(
        "members",
        ok([member("me", ["r-admin"]), member("bk", ["r-boekhouder"])]),
    );
    answer("audit", ok(ENTRIES, { page: 1, limit: 50, total: 120 }));
});
afterEach(cleanup);

describe("audit log", () => {
    it("lists the entries in words, with names of members and roles", async () => {
        render(<AuditLog />);
        await waitFor(() =>
            expect(screen.getAllByTestId("audit-row")[0]).toHaveTextContent(
                "bk Test",
            ),
        );
        const rows = screen.getAllByTestId("audit-row");
        expect(rows[0]).toHaveTextContent(t("access.events.role_granted"));
        expect(rows[0]).toHaveTextContent("me Test");
        expect(rows[0]).toHaveTextContent(t("access.role_names.boekhouder"));
        expect(rows[1]).toHaveTextContent(t("access.events.denied"));
        expect(rows[1]).toHaveTextContent(t("access.modules.vat_returns"));
        expect(rows[2]).toHaveTextContent(t("access.audit.system"));
        expect(
            screen.getByText(t("access.audit.page", { page: 1, pages: 3 })),
        ).toBeInTheDocument();
    });

    it("filters by event and user and pages", async () => {
        render(<AuditLog />);
        await screen.findAllByTestId("audit-row");
        fireEvent.change(screen.getByLabelText(t("access.audit.event")), {
            target: { value: "denied" },
        });
        await waitFor(() =>
            expect(calls("audit")[calls("audit").length - 1]?.payload).toEqual({
                event: "denied",
                user_id: "",
                page: 1,
                limit: 50,
            }),
        );
        fireEvent.change(await screen.findByLabelText(t("access.audit.user")), {
            target: { value: "bk" },
        });
        await waitFor(() =>
            expect(
                calls("audit")[calls("audit").length - 1]?.payload.user_id,
            ).toBe("bk"),
        );
        fireEvent.click(
            screen.getByRole("button", { name: t("access.audit.next") }),
        );
        await waitFor(() =>
            expect(
                calls("audit")[calls("audit").length - 1]?.payload.page,
            ).toBe(2),
        );
    });

    it("exports a period and says when the file was cut off", async () => {
        answer(
            "export",
            // The export answers the file itself, not a JSON body.
            {
                kind: "success",
                status: 200,
                data: { blob: new Blob(["a"]), truncated: true, rows: 150000 },
            },
        );
        render(<AuditLog />);
        const form = within(screen.getByTestId("export-form"));
        fireEvent.click(
            form.getByRole("button", { name: t("access.audit.download") }),
        );
        expect(screen.getByTestId("problem")).toHaveTextContent(
            t("access.audit.period_required"),
        );
        expect(calls("export")).toHaveLength(0);
        fireEvent.change(form.getByLabelText(t("access.audit.from")), {
            target: { value: "2026-01-01" },
        });
        fireEvent.change(form.getByLabelText(t("access.audit.to")), {
            target: { value: "2026-12-31" },
        });
        fireEvent.click(
            form.getByRole("button", { name: t("access.audit.download") }),
        );
        await waitFor(() => expect(mocks.save).toHaveBeenCalled());
        expect(calls("export")[0].payload).toEqual({
            from: "2026-01-01",
            to: "2026-12-31",
            event: "",
            user_id: "",
            silent: true,
        });
        expect(screen.getByTestId("truncated")).toBeInTheDocument();
    });

    it("shows the server's refusal of a too long period", async () => {
        answer("export", {
            kind: "http_error",
            status: 422,
            body: { error: { message: "At most one year" } },
        });
        render(<AuditLog />);
        const form = within(screen.getByTestId("export-form"));
        fireEvent.change(form.getByLabelText(t("access.audit.from")), {
            target: { value: "2024-01-01" },
        });
        fireEvent.change(form.getByLabelText(t("access.audit.to")), {
            target: { value: "2026-12-31" },
        });
        fireEvent.click(
            form.getByRole("button", { name: t("access.audit.download") }),
        );
        await waitFor(() =>
            expect(screen.getByTestId("problem")).toHaveTextContent(
                "At most one year",
            ),
        );
        expect(mocks.save).not.toHaveBeenCalled();
    });

    it("without export and users.view: no export and no user filter", async () => {
        mocks.access = actor(["audit_log:view"]);
        render(<AuditLog />);
        await screen.findAllByTestId("audit-row");
        expect(screen.queryByTestId("export-form")).toBeNull();
        expect(screen.queryByLabelText(t("access.audit.user"))).toBeNull();
        expect(calls("members")).toHaveLength(0);
    });

    it("does not say 'no entries' after a failed read", async () => {
        answer("audit", { kind: "http_error", status: 503 });
        render(<AuditLog />);
        expect(await screen.findByTestId("list-failed")).toBeInTheDocument();
        expect(screen.queryByText(t("access.audit.empty"))).toBeNull();
    });
});
