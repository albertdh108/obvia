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
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DocumentList } from "./DocumentList";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    filterSelect: vi.fn(),
    orderSelect: vi.fn(),
    setPage: vi.fn(),
    setLimit: vi.fn(),
    setTotal: vi.fn(),
    paginatorSelect: vi.fn(),
    filter: { by: "", value: "" },
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/hooks/use_data_display_common.ts", () => ({
    useDataDisplayCommon: () => ({
        rawQuery: mocks.filter.by
            ? `filter:${mocks.filter.by}:${mocks.filter.value}`
            : null,
        page: 1,
        totalPages: 1,
        orderBy: "invoice_date",
        order: "desc",
        filterBy: mocks.filter.by,
        filterValue: mocks.filter.value,
        filterSelect: mocks.filterSelect,
        orderSelect: mocks.orderSelect,
        setPage: mocks.setPage,
        setLimit: mocks.setLimit,
        setTotal: mocks.setTotal,
        paginatorSelect: mocks.paginatorSelect,
    }),
}));
vi.mock("./lib/slice", () => ({
    listQuotes: (payload: unknown) => ({ kind: "listQuotes", payload }),
    listInvoices: (payload: unknown) => ({ kind: "listInvoices", payload }),
    deleteDocument: (payload: unknown) => ({ kind: "delete", payload }),
}));
vi.mock("@/components/modules/customers/lib/slice", () => ({
    select_list: () => ({ kind: "customers" }),
}));
// A native select for the kind filter, so a test can choose a value.
vi.mock("@/components/ui/select.tsx", () => ({
    Select: ({
        value,
        onValueChange,
        children,
    }: {
        value: string;
        onValueChange: (value: string) => void;
        children: React.ReactNode;
    }) => (
        <select
            data-testid="select"
            value={value}
            onChange={(e) => onValueChange(e.target.value)}
        >
            {children}
        </select>
    ),
    SelectTrigger: () => null,
    SelectValue: () => null,
    SelectContent: ({ children }: { children: React.ReactNode }) => (
        <>{children}</>
    ),
    SelectItem: ({
        value,
        children,
    }: {
        value: string;
        children: React.ReactNode;
    }) => <option value={value}>{children}</option>,
}));

const summary = (id: string, kind: string, number: string) => ({
    id,
    kind,
    number: 1,
    year: 2027,
    display_number: number,
    customer_id: "cust-1",
    customer_name: "Voorbeeld bv",
    customer_type: "legal",
    language: "nl",
    status: "final",
    notes: null,
    invoice_date: "2027-03-01",
    due_date: "2027-03-31",
    credited_invoice_id: null,
    credited_invoice_display_number: null,
    quote_id: null,
    structured_reference: null,
    journal_entry_id: null,
    journal_entry_display_number: null,
    finalized_at: null,
    finalized_by: null,
    total_net: "100.00",
    total_vat: "21.00",
    total: "121.00",
    created_by: "Test",
    created_at: "2027-03-01T10:00:00Z",
    updated_at: "2027-03-01T10:00:00Z",
});

function renderList() {
    render(
        <MemoryRouter>
            <DocumentList kind="invoice" />
        </MemoryRouter>,
    );
}

describe("invoice list", () => {
    beforeEach(() => {
        vi.clearAllMocks();
        mocks.filter = { by: "", value: "" };
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => ({
                kind: "success",
                status: 200,
                data:
                    action.kind === "customers"
                        ? { data: [] }
                        : {
                              meta: { page: 1, limit: 25, total: 2 },
                              data: [
                                  {
                                      ...summary(
                                          "inv-1",
                                          "invoice",
                                          "2027/0001",
                                      ),
                                      open_amount: "21.00",
                                      payment_status: "partial",
                                  },
                                  summary("cn-1", "credit_note", "2027/0002"),
                              ],
                          },
            }),
        }));
    });
    afterEach(cleanup);

    it("lists invoices and marks credit notes", async () => {
        renderList();
        const rows = await screen.findAllByTestId("document-row");
        expect(rows).toHaveLength(2);
        expect(rows[0]).not.toHaveTextContent("Jóváírás");
        expect(rows[1]).toHaveTextContent("Jóváírás");
        expect(rows[0]).toHaveTextContent("121,00");
    });

    it("shows only credit notes or all again", async () => {
        renderList();
        await screen.findAllByTestId("document-row");
        const kind = screen.getAllByTestId("select")[0];
        expect(kind).toHaveValue("all");

        fireEvent.change(kind, { target: { value: "credit_note" } });
        expect(mocks.filterSelect).toHaveBeenLastCalledWith(
            "kind",
            "credit_note",
        );
        fireEvent.change(kind, { target: { value: "all" } });
        expect(mocks.filterSelect).toHaveBeenLastCalledWith("kind", "");
    });

    it("asks the server for the chosen kind", async () => {
        mocks.filter = { by: "kind", value: "credit_note" };
        renderList();
        await screen.findAllByTestId("document-row");
        expect(screen.getAllByTestId("select")[0]).toHaveValue("credit_note");
        const list = mocks.dispatch.mock.calls
            .map(([action]) => action)
            .find((action) => action.kind === "listInvoices");
        expect(list.payload).toEqual({ query: "filter:kind:credit_note" });
    });

    it("shows the open amount and payment status of a final invoice", async () => {
        renderList();
        const rows = await screen.findAllByTestId("document-row");
        expect(rows[0]).toHaveTextContent("Részben fizetve");
        expect(
            rows[0].querySelector('[data-testid="open-amount"]'),
        ).toHaveTextContent("21,00");
        // No payment status known: no badge.
        expect(rows[1]).not.toHaveTextContent("Fizetve");
    });

    it("filters on payment status", async () => {
        renderList();
        await screen.findAllByTestId("document-row");
        fireEvent.click(screen.getByRole("button", { name: /Szűrő/ }));
        const selects = await screen.findAllByTestId("select");
        expect(selects.length).toBeGreaterThan(2);
        fireEvent.change(selects[selects.length - 1], {
            target: { value: "open" },
        });
        expect(mocks.filterSelect).toHaveBeenLastCalledWith(
            "payment_status",
            "open",
        );
    });
});
