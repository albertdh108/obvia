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
} from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import View from "./View";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    navigate: vi.fn(),
    toast: vi.fn(),
    note: null as unknown,
    allowed: new Set<string>(),
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useParams: () => ({ id: "note-1" }),
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/components/modules/access/lib/use_access", () => ({
    useCan: (module: string, action: string) =>
        mocks.allowed.has(`${module}:${action}`),
}));
vi.mock("./lib/print", () => ({ openDeliveryPdf: vi.fn() }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        getDeliveryNote: action("get"),
        listWarehouses: action("warehouses"),
        updateDeliveryNote: action("update"),
        validateDeliveryNote: action("validate"),
        cancelDeliveryNote: action("cancel"),
        deleteDeliveryNote: action("delete"),
    };
});

const ok = (data: unknown, meta?: unknown) => ({
    kind: "success",
    status: 200,
    data: { data, meta },
});

const note = (overrides: object) => ({
    id: "note-1",
    number: null,
    year: null,
    display_number: null,
    sales_order_id: "order-1",
    order_display_number: "B2027/00001",
    customer_id: "cust-1",
    customer_name: "Klant BE",
    language: "nl",
    warehouse_id: "wh-1",
    warehouse_name: "Magazijn",
    planned_date: "2027-03-05",
    delivery_date: "2027-03-05",
    status: "draft",
    notes: "",
    validated_at: null,
    cancelled_at: null,
    created_by: "Test",
    created_at: "2027-03-01T10:00:00Z",
    updated_at: "v1",
    delivery_address: "Kerkstraat 1, 9000 Gent",
    lines: [
        {
            id: "dl-1",
            line_no: 1,
            sales_order_line_id: "ol-1",
            product_id: "p-1",
            description: "Oliefilter",
            quantity: "5.00",
            ordered: "5.000",
            delivered_before: "0",
        },
    ],
    ...overrides,
});

function respond(action: { kind: string; payload: unknown }) {
    switch (action.kind) {
        case "get":
            return ok(mocks.note);
        case "warehouses":
            return ok([{ id: "wh-1", name: "Magazijn", status: "active" }], {
                page: 1,
                limit: 500,
                total: 1,
            });
        case "update":
            return ok({ ...(mocks.note as object), updated_at: "v2" });
        case "validate":
            return ok({
                ...(mocks.note as object),
                status: "validated",
                display_number: "L2027/00001",
            });
        default:
            return ok(null);
    }
}

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

const MAGAZIJN = [
    "deliveries:view",
    "deliveries:update",
    "deliveries:post",
    "warehouses:view",
];

describe("delivery note", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.allowed = new Set(MAGAZIJN);
        mocks.note = note({});
        mocks.dispatch.mockImplementation(
            (action: { kind: string; payload: unknown }) => ({
                unwrap: async () => respond(action),
            }),
        );
    });
    afterEach(cleanup);

    it("shows the warehouse what goes where, without prices or the order", async () => {
        render(<View />);
        expect(await screen.findByText("Klant BE")).toBeInTheDocument();
        expect(screen.getByText("Kerkstraat 1, 9000 Gent")).toBeInTheDocument();
        // The order number without a link: no view of the orders.
        expect(screen.getByText("B2027/00001").closest("a")).toBeNull();
        expect(document.body.textContent).not.toMatch(/€|EUR/);
        // No delete without deliveries.delete.
        expect(screen.queryByText("Törlés")).not.toBeInTheDocument();
    });

    it("saves the quantities, then validates that version", async () => {
        render(<View />);
        const input = await screen.findByLabelText(/Oliefilter/);
        fireEvent.change(input, { target: { value: "3" } });
        fireEvent.click(screen.getByRole("button", { name: "Érvényesítés" }));
        await waitFor(() => expect(calls("validate")).toHaveLength(1));
        expect(calls("update")[0].payload.input).toMatchObject({
            id: "note-1",
            updated_at: "v1",
            warehouse_id: "wh-1",
            planned_date: "2027-03-05",
            lines: [{ id: "dl-1", quantity: "3" }],
        });
        expect(calls("validate")[0].payload).toEqual({
            id: "note-1",
            updated_at: "v2",
        });
        expect(await screen.findByText("L2027/00001")).toBeInTheDocument();
    });

    it("links the order for who sees the orders, read-only without update", async () => {
        mocks.allowed = new Set(["deliveries:view", "sales_orders:view"]);
        render(<View />);
        const link = await screen.findByText("B2027/00001");
        expect(link.closest("a")).toHaveAttribute(
            "href",
            "/rendeles/reszletek/order-1",
        );
        expect(screen.queryByLabelText(/Oliefilter/)).not.toBeInTheDocument();
        expect(calls("warehouses")).toHaveLength(0);
    });
});
