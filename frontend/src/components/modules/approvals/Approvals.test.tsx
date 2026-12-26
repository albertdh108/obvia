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
import { MemoryRouter, Route, Routes } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    responses: {} as Record<string, unknown>,
    approves: true,
    active: true,
    administers: true,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("../access/lib/use_access", () => ({
    useCan: (module: string, action: string) =>
        module === "approvals"
            ? mocks.approves
            : action === "administer"
              ? mocks.administers
              : true,
    useAccess: () => ({}),
    moduleActive: (_access: unknown, module: string) =>
        module === "approvals" && mocks.active,
}));
vi.mock("./lib/api", async (original) => {
    const actual = await original<typeof import("./lib/api")>();
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        ...actual,
        listApprovals: action("list"),
        getApproval: action("get"),
        decide: action("decide"),
        getPolicy: action("policy"),
        savePolicy: action("save_policy"),
    };
});

import ApprovalList from "./ApprovalList";
import ApprovalView from "./ApprovalView";
import ApprovalPolicy from "./Policy";
import type { Approval, Policy } from "./lib/api";

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const PENDING: Approval = {
    id: "a1",
    integration_id: "i1",
    integration_name: "Shop",
    key_id: "k1",
    channel: "mcp",
    operation: "POST /invoices/finalize",
    summary: {
        document: "invoice",
        contact: "Klant BV",
        amount_net: "100.00",
    },
    body: '{"id":"inv-1","updated_at":"t"}',
    body_sha256: "abcd",
    idempotency_key: "finalize-1",
    reason: "policy",
    status: "pending",
    requested_at: "2026-12-26T10:00:00Z",
    expires_at: "2999-01-01T00:00:00Z",
    decision_note: "",
};

const POLICY: Policy = {
    expiry_days: 7,
    operations: [
        {
            operation: "POST /invoices/finalize",
            permission: "sales_invoices:post",
            required: true,
            default_required: true,
            has_amount: true,
            min_amount: null,
        },
    ],
    integrations: [
        {
            integration_id: "i1",
            integration_name: "Shop",
            active: true,
            mode: "company",
        },
    ],
};

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

beforeEach(() => {
    mocks.approves = true;
    mocks.active = true;
    mocks.administers = true;
    mocks.responses = {
        list: ok([PENDING]),
        get: ok(PENDING),
        policy: ok(POLICY),
    };
    mocks.dispatch.mockReset();
    mocks.toast.mockReset();
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => mocks.responses[action.kind],
        abort: () => undefined,
    }));
});

afterEach(cleanup);

function view() {
    render(
        <MemoryRouter initialEntries={["/jovahagyas/reszletek/a1"]}>
            <Routes>
                <Route
                    path="/jovahagyas/reszletek/:id"
                    element={<ApprovalView />}
                />
            </Routes>
        </MemoryRouter>,
    );
}

describe("Goedkeuringen: the list", () => {
    it("shows the waiting requests and reads another tab", async () => {
        render(
            <MemoryRouter initialEntries={["/jovahagyas/lista"]}>
                <ApprovalList />
            </MemoryRouter>,
        );
        expect(await screen.findAllByTestId("approval-row")).toHaveLength(1);
        expect(screen.getByText("Shop")).toBeInTheDocument();
        expect(calls("list")[0].payload).toMatchObject({ status: "pending" });
        mocks.responses.list = ok([]);
        fireEvent.click(screen.getByTestId("approvals-filter-expired"));
        await waitFor(() =>
            expect(screen.queryByTestId("approval-row")).toBeNull(),
        );
        expect(calls("list")[calls("list").length - 1].payload).toMatchObject({
            status: "expired",
        });
    });
});

describe("Goedkeuringen: one request", () => {
    it("shows the summary and the body exactly as received", async () => {
        view();
        expect(await screen.findByTestId("approval-body")).toHaveTextContent(
            '{"id":"inv-1","updated_at":"t"}',
        );
        expect(screen.getByText("Klant BV")).toBeInTheDocument();
        expect(screen.getByText("100.00")).toBeInTheDocument();
        expect(screen.getByText("finalize-1")).toBeInTheDocument();
        expect(calls("get")[0].payload).toMatchObject({ uuid: "a1" });
    });

    it("approves with the note after a confirmation", async () => {
        mocks.responses.decide = ok({
            ...PENDING,
            status: "executed",
            decided_at: "2026-12-26T11:00:00Z",
            decided_by_name: "Ann Een",
            result_status: 200,
            result_body: { data: { status: "final" } },
        });
        const confirm = vi.fn(() => true);
        window.confirm = confirm;
        view();
        fireEvent.change(await screen.findByTestId("approval-note"), {
            target: { value: "ok" },
        });
        fireEvent.click(screen.getByTestId("approval-approve"));
        await waitFor(() => expect(calls("decide")).toHaveLength(1));
        expect(confirm).toHaveBeenCalled();
        expect(calls("decide")[0].payload).toMatchObject({
            decision: "approve",
            id: "a1",
            note: "ok",
        });
        expect(await screen.findByTestId("approval-result")).toHaveTextContent(
            "final",
        );
        expect(screen.queryByTestId("approval-approve")).toBeNull();
    });

    it("does not approve when the confirmation is cancelled", async () => {
        window.confirm = vi.fn(() => false);
        view();
        fireEvent.click(await screen.findByTestId("approval-approve"));
        expect(calls("decide")).toHaveLength(0);
    });

    it("rejects without a confirmation", async () => {
        mocks.responses.decide = ok({ ...PENDING, status: "rejected" });
        view();
        fireEvent.click(await screen.findByTestId("approval-reject"));
        await waitFor(() => expect(calls("decide")).toHaveLength(1));
        expect(calls("decide")[0].payload).toMatchObject({
            decision: "reject",
        });
    });

    it("has no buttons without the right or once decided or expired", async () => {
        mocks.approves = false;
        view();
        await screen.findByTestId("approval-body");
        expect(screen.queryByTestId("approval-approve")).toBeNull();
        cleanup();
        mocks.approves = true;
        mocks.responses.get = ok({
            ...PENDING,
            expires_at: "2000-01-01T00:00:00Z",
        });
        view();
        await screen.findByTestId("approval-body");
        expect(screen.queryByTestId("approval-approve")).toBeNull();
    });
});

describe("Settings > Integrations > Approval", () => {
    it("is not shown while the app is off", () => {
        mocks.active = false;
        render(<ApprovalPolicy />);
        expect(screen.queryByTestId("approval-policy")).toBeNull();
        expect(calls("policy")).toHaveLength(0);
    });

    it("saves the threshold and the mode of an integration", async () => {
        mocks.responses.save_policy = ok(POLICY);
        render(<ApprovalPolicy />);
        fireEvent.change(
            await screen.findByTestId("policy-amount-invoices_finalize"),
            { target: { value: "1000" } },
        );
        fireEvent.click(screen.getByTestId("policy-always-Shop"));
        fireEvent.click(screen.getByTestId("policy-save"));
        await waitFor(() => expect(calls("save_policy")).toHaveLength(1));
        expect(calls("save_policy")[0].payload).toMatchObject({
            input: {
                expiry_days: 7,
                operations: [
                    {
                        operation: "POST /invoices/finalize",
                        required: true,
                        min_amount: "1000",
                    },
                ],
                integrations: [{ integration_id: "i1", mode: "always" }],
            },
        });
        await waitFor(() => expect(mocks.toast).toHaveBeenCalled());
    });

    it("lets others only look", async () => {
        mocks.administers = false;
        render(<ApprovalPolicy />);
        expect(
            await screen.findByTestId("policy-required-invoices_finalize"),
        ).toBeDisabled();
        expect(screen.queryByTestId("policy-save")).toBeNull();
    });
});
