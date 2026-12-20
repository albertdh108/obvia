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
import { OrderView } from "./OrderView";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    navigate: vi.fn(),
    order: null as unknown,
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useParams: () => ({ id: "order-1" }),
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: vi.fn() } }));
vi.mock("@/hooks/use_auth", () => ({
    useAuth: () => ({ claims: { tz: "Europe/Brussels" } }),
}));
vi.mock("./print", () => ({ openDocumentPdf: vi.fn() }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        getOrder: action("get"),
        finalizeDocument: action("finalize"),
        cancelOrder: action("cancel"),
        orderToDelivery: action("toDelivery"),
        orderToInvoice: action("toInvoice"),
        deleteDocument: action("delete"),
        getCustomer: action("customer"),
        sendDocument: action("send"),
    };
});

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const line = (overrides: object) => ({
    id: "l1",
    line_no: 1,
    product_id: "p1",
    service_id: null,
    description: "Oliefilter",
    quantity: "5.000",
    unit_price: "10.0000",
    discount_type: "none",
    discount_value: "0",
    tax_id: "t21",
    net: "50.00",
    vat_rate: "21",
    is_goods: true,
    delivered: "3",
    invoiced: "0",
    to_deliver: "2",
    to_invoice: "3",
    ...overrides,
});

const order = (overrides: object) => ({
    id: "order-1",
    number: 1,
    year: 2027,
    display_number: "B2027/00001",
    customer_id: "c1",
    customer_name: "Klant BE",
    customer_type: "legal",
    language: "nl",
    status: "confirmed",
    order_date: "2027-03-01",
    delivery_date: "2027-03-05",
    delivery_status: "partial",
    invoice_status: "to_invoice",
    notes: "",
    total_net: "150.00",
    total_vat: "31.50",
    total: "181.50",
    created_by: "Test",
    created_at: "2027-03-01T10:00:00Z",
    updated_at: "v1",
    quote_id: null,
    lines: [
        line({}),
        line({
            id: "l2",
            product_id: null,
            service_id: "s1",
            description: "Montage",
            quantity: "2",
            is_goods: false,
            delivered: "0",
            to_deliver: "0",
            to_invoice: "2",
            net: "100.00",
        }),
    ],
    vat_breakdown: [],
    delivery_notes: [
        {
            id: "n1",
            kind: "delivery_note",
            display_number: "L2027/00001",
            status: "validated",
            date: "2027-03-05",
        },
        {
            id: "n2",
            kind: "delivery_note",
            display_number: null,
            status: "draft",
            date: "2027-03-05",
        },
    ],
    invoices: [],
    ...overrides,
});

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

describe("order view", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.order = order({});
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "get"
                    ? ok(mocks.order)
                    : action.kind === "toInvoice"
                      ? ok({ id: "inv-1" })
                      : ok(null),
        }));
    });
    afterEach(cleanup);

    it("shows per line what is delivered and still to invoice", async () => {
        render(<OrderView />);
        const rows = await screen.findAllByTestId("order-line");
        // Ordered, delivered, invoiced, to deliver, to invoice.
        expect(rows[0]).toHaveTextContent(/Oliefilter\s*5\s*3\s*0\s*2\s*3/);
        // A service has no delivery.
        expect(rows[1]).toHaveTextContent(/Montage\s*2\s*–\s*0\s*–\s*2/);
        expect(screen.getAllByTestId("linked-document")).toHaveLength(2);
    });

    it("makes the invoice of what can be invoiced", async () => {
        render(<OrderView />);
        fireEvent.click(
            await screen.findByRole("button", { name: "Számla készítése" }),
        );
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/szamla/modositas/inv-1",
            ),
        );
        expect(calls("toInvoice")[0].payload).toEqual({ id: "order-1" });
        // The open goods are on the draft note: no second one offered.
        expect(
            screen.queryByRole("button", { name: "Szállítólevél készítése" }),
        ).not.toBeInTheDocument();
    });

    it("confirms a draft with the version it shows", async () => {
        mocks.order = order({
            status: "draft",
            display_number: null,
            delivery_notes: [],
        });
        render(<OrderView />);
        const buttons = await screen.findAllByRole("button", {
            name: "Visszaigazolás",
        });
        fireEvent.click(buttons[0]);
        const confirm = await screen.findAllByRole("button", {
            name: "Visszaigazolás",
        });
        fireEvent.click(confirm[confirm.length - 1]);
        await waitFor(() => expect(calls("finalize")).toHaveLength(1));
        expect(calls("finalize")[0].payload).toEqual({
            kind: "order",
            id: "order-1",
            updated_at: "v1",
        });
    });
});
