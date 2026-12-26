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
    responses: {} as Record<string, unknown>,
    admin: true,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("../access/lib/use_access", () => ({
    useCan: (module: string, action: string) =>
        mocks.admin || !(module === "integrations" && action === "administer"),
    useAccess: () => ({}),
    // The MCP card has its own tests (Mcp.test.tsx).
    moduleActive: () => false,
}));
vi.mock("./lib/service", async (original) => {
    const actual = await original<typeof import("./lib/service")>();
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        ...actual,
        listIntegrations: action("list"),
        integrationOptions: action("options"),
        listWebhooks: action("webhooks"),
        saveIntegration: action("save"),
        createKey: action("create_key"),
        revokeKey: action("revoke"),
        saveWebhook: action("save_webhook"),
        deleteWebhook: action("delete_webhook"),
        listDeliveries: action("deliveries"),
        resendDelivery: action("resend"),
    };
});

import Integrations from "./Integrations";
import type { Integration, Webhook } from "./lib/service";

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const SHOP: Integration = {
    id: "i1",
    name: "Shop",
    description: "The web shop",
    active: true,
    roles: [{ id: "r1", key: "verkoper", name: "Verkoper" }],
    permissions: ["contacts:view", "contacts:create", "sales_invoices:view"],
    keys: [
        {
            id: "k1",
            name: "main",
            shown: "obv_…_abcdef012345_…",
            scopes: ["contacts:view"],
            ip_allowlist: [],
            expires_at: null,
            revoked_at: null,
            last_used_at: null,
            created_at: "2026-12-25T10:00:00Z",
        },
    ],
    created_at: "2026-12-25T10:00:00Z",
};

const HOOK: Webhook = {
    id: "w1",
    integration_id: "i1",
    integration_name: "Shop",
    name: "orders",
    url: "https://shop.example.com/hook",
    events: ["invoice.finalized"],
    active: true,
    pending: 1,
    dead: 2,
    last_delivered_at: null,
    created_at: "2026-12-25T10:00:00Z",
};

const OPTIONS = {
    roles: [{ id: "r1", key: "verkoper", name: "Verkoper" }],
    scopes: ["contacts:view"],
    events: [
        { name: "invoice.finalized", permission: "sales_invoices:view" },
        { name: "receipt.done", permission: "receipts:view" },
    ],
};

const byId = (id: string) => {
    const element = document.getElementById(id);
    if (element === null) throw new Error(`no #${id}`);
    return element;
};

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

beforeEach(() => {
    mocks.admin = true;
    mocks.responses = {
        list: ok([SHOP]),
        options: ok(OPTIONS),
        webhooks: ok([HOOK]),
    };
    mocks.dispatch.mockReset();
    mocks.toast.mockReset();
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => mocks.responses[action.kind] ?? ok([]),
    }));
    window.confirm = vi.fn(() => true);
});

afterEach(cleanup);

describe("Settings > Integrations", () => {
    it("lists integrations with roles and keys, never a secret", async () => {
        render(<Integrations />);
        const row = await screen.findByTestId("integration-Shop");
        expect(row).toHaveTextContent("The web shop");
        expect(row).toHaveTextContent("obv_…_abcdef012345_…");
        expect(screen.getByTestId("webhook-orders")).toHaveTextContent(
            "https://shop.example.com/hook",
        );
        expect(screen.queryByTestId("shown-secret")).toBeNull();
    });

    it("shows a new key once, with only the integration's permissions", async () => {
        mocks.responses.create_key = ok({
            key: SHOP.keys[0],
            token: "obv_0123_abcdef012345_secret",
        });
        render(<Integrations />);
        fireEvent.click(await screen.findByTestId("new-key-Shop"));
        // The scopes offered are those of the integration's roles.
        expect(screen.getByTestId("scope-contacts:create")).toBeInTheDocument();
        expect(screen.queryByTestId("scope-users:view")).toBeNull();
        fireEvent.change(byId("key-name"), {
            target: { value: "erp" },
        });
        fireEvent.click(screen.getByTestId("scope-contacts:view"));
        fireEvent.change(byId("key-addresses"), {
            target: { value: "203.0.113.7, 198.51.100.0/24" },
        });
        fireEvent.click(screen.getByTestId("save-key"));
        expect(await screen.findByTestId("shown-secret")).toHaveTextContent(
            "obv_0123_abcdef012345_secret",
        );
        expect(calls("create_key")[0].payload).toMatchObject({
            integration_id: "i1",
            name: "erp",
            scopes: ["contacts:view"],
            ip_allowlist: ["203.0.113.7", "198.51.100.0/24"],
            expires_at: null,
        });
        fireEvent.click(screen.getByText("Elmentettem"));
        expect(screen.queryByTestId("shown-secret")).toBeNull();
    });

    it("revokes a key after confirmation", async () => {
        mocks.responses.revoke = ok([
            {
                ...SHOP,
                keys: [{ ...SHOP.keys[0], revoked_at: "2026-12-25T11:00:00Z" }],
            },
        ]);
        render(<Integrations />);
        fireEvent.click(await screen.findByTestId("revoke-main"));
        await waitFor(() =>
            expect(screen.getByTestId("key-main")).toHaveTextContent(
                "Visszavonva",
            ),
        );
        expect(calls("revoke")[0].payload).toMatchObject({ id: "k1" });
    });

    it("offers only the events the integration may see", async () => {
        mocks.responses.save_webhook = ok({
            webhook: HOOK,
            secret: "whsec_abc",
        });
        render(<Integrations />);
        fireEvent.click(await screen.findByTestId("new-webhook"));
        expect(screen.getByTestId("event-receipt.done")).toBeDisabled();
        expect(
            screen.getByTestId("event-invoice.finalized"),
        ).not.toBeDisabled();
        fireEvent.change(byId("webhook-name"), {
            target: { value: "invoices" },
        });
        fireEvent.change(byId("webhook-url"), {
            target: { value: "https://erp.example.com/obvia" },
        });
        fireEvent.click(screen.getByTestId("event-invoice.finalized"));
        fireEvent.click(screen.getByTestId("save-webhook"));
        expect(await screen.findByTestId("shown-secret")).toHaveTextContent(
            "whsec_abc",
        );
        expect(calls("save_webhook")[0].payload).toMatchObject({
            integration_id: "i1",
            name: "invoices",
            url: "https://erp.example.com/obvia",
            events: ["invoice.finalized"],
        });
    });

    it("shows the deliveries and resends a failed one", async () => {
        mocks.responses.deliveries = ok([
            {
                id: "d1",
                event_id: "e1",
                event_type: "invoice.finalized",
                status: "dead",
                attempts: 8,
                next_attempt_at: "2026-12-25T10:00:00Z",
                response_status: 500,
                last_error: "HTTP 500: oops",
                created_at: "2026-12-25T10:00:00Z",
            },
        ]);
        mocks.responses.resend = ok({});
        render(<Integrations />);
        fireEvent.click(await screen.findByTestId("deliveries-orders"));
        const row = await screen.findByTestId("delivery-row");
        expect(row).toHaveTextContent("HTTP 500: oops");
        fireEvent.click(screen.getByTestId("resend"));
        await waitFor(() => expect(calls("resend")).toHaveLength(1));
        expect(calls("resend")[0].payload).toMatchObject({ id: "d1" });
    });

    it("lets others only look", async () => {
        mocks.admin = false;
        render(<Integrations />);
        expect(await screen.findByTestId("only-admin")).toBeInTheDocument();
        await screen.findByTestId("integration-Shop");
        expect(screen.queryByTestId("new-integration")).toBeNull();
        expect(screen.queryByTestId("new-key-Shop")).toBeNull();
        expect(screen.queryByTestId("revoke-main")).toBeNull();
        expect(screen.queryByTestId("new-webhook")).toBeNull();
    });
});
