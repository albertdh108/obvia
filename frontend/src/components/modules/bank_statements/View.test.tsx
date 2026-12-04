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
import View from "./View";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    navigate: vi.fn(),
    toast: vi.fn(),
    statement: null as unknown,
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useParams: () => ({ id: "st-1" }),
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        get: action("get"),
        remove: action("remove"),
        post: action("post"),
        allocate: action("allocate"),
        unallocate: action("unallocate"),
        acceptSuggestion: action("accept"),
        openDocuments: action("openDocuments"),
    };
});
vi.mock("@/components/modules/accounts/lib/slice", () => ({
    select_list: () => ({ kind: "accounts" }),
}));
vi.mock("@/components/modules/customers/lib/slice", () => ({
    select_list: () => ({ kind: "customers" }),
}));

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const statement = (overrides: object) => ({
    id: "st-1",
    journal_id: "jr-bnk",
    journal_code: "BNK",
    display_number: "BNK/2027/001",
    sequence: 1,
    year: 2027,
    old_balance: "1000.00",
    old_balance_date: "2027-01-19",
    new_balance: "1181.50",
    new_balance_date: "2027-01-20",
    previous_gap: false,
    status: "draft",
    journal_entry_id: null,
    journal_entry_display_number: null,
    file_name: "uittreksel.cod",
    updated_at: "v1",
    lines: [
        {
            id: "l-1",
            line_no: 1,
            entry_date: "2027-01-20",
            value_date: "2027-01-20",
            amount: "363.00",
            counterparty_name: "Klant nv",
            counterparty_iban: "BE68539007547034",
            counterparty_bic: null,
            communication: "",
            structured_reference: "000000070970",
            allocations: [
                {
                    id: "a-1",
                    target: "invoice",
                    invoice_id: "inv-1",
                    purchase_invoice_id: null,
                    account_id: null,
                    customer_id: "cus-1",
                    amount: "363.00",
                    auto: true,
                    document_display_number: "2027/00001",
                    account_label: null,
                },
            ],
            suggestions: [],
            open_amount: "0.00",
        },
        {
            id: "l-2",
            line_no: 2,
            entry_date: "2027-01-20",
            value_date: null,
            amount: "-181.50",
            counterparty_name: "Leverancier nv",
            counterparty_iban: "BE71096123456769",
            counterparty_bic: null,
            communication: "Factuur F-12",
            structured_reference: null,
            allocations: [],
            suggestions: [
                {
                    target: "purchase_invoice",
                    target_id: "p-1",
                    amount: "-181.50",
                    label: "AAN/2027/00001",
                    auto: false,
                },
            ],
            open_amount: "-181.50",
        },
    ],
    ...overrides,
});

const openDocuments = [
    {
        id: "p-1",
        target: "purchase_invoice",
        display_number: "AAN/2027/00001",
        supplier_name: "Leverancier nv",
        supplier_number: "F-12",
        due_date: "2027-02-14",
        open_amount: "200.00",
    },
];

function respond(action: { kind: string }) {
    switch (action.kind) {
        case "get":
            return ok(mocks.statement);
        case "openDocuments":
            return ok(openDocuments);
        case "accounts":
        case "customers":
            return ok([]);
        default:
            return ok(null);
    }
}

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

describe("bank statement view", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.toast.mockReset();
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => respond(action),
        }));
    });
    afterEach(cleanup);

    it("shows the lines with their matching and suggestions", async () => {
        mocks.statement = statement({});
        render(<View />);
        expect(await screen.findAllByText("BNK/2027/001")).not.toHaveLength(0);
        const [paid, open] = screen.getAllByTestId("statement-line");
        expect(paid).toHaveTextContent("+++000/0000/70970+++");
        expect(
            within(paid).getByRole("link", { name: "2027/00001" }),
        ).toHaveAttribute("href", "/szamla/reszletek/inv-1");
        expect(within(paid).getByText("automatikus")).toBeInTheDocument();
        expect(
            within(paid).queryByRole("button", { name: "Párosítás" }),
        ).not.toBeInTheDocument();
        expect(open).toHaveTextContent("Factuur F-12");
        expect(open).toHaveTextContent("-181,50");
        expect(screen.queryByTestId("gap-warning")).not.toBeInTheDocument();

        fireEvent.click(
            within(open).getByRole("button", { name: "Elfogadás" }),
        );
        await waitFor(() =>
            expect(calls("accept")[0]?.payload).toEqual({
                line_id: "l-2",
                index: 0,
                suggestion: expect.objectContaining({
                    target: "purchase_invoice",
                    target_id: "p-1",
                }),
            }),
        );
        await waitFor(() => expect(calls("get")).toHaveLength(2));
    });

    it("matches money out with a purchase invoice for at most the rest", async () => {
        mocks.statement = statement({});
        render(<View />);
        const lines = await screen.findAllByTestId("statement-line");
        fireEvent.click(
            within(lines[1]).getByRole("button", { name: "Párosítás" }),
        );
        const dialog = await screen.findByRole("dialog");
        fireEvent.click(await within(dialog).findByText("AAN/2027/00001"));
        fireEvent.click(
            within(dialog).getByRole("button", { name: "Párosítás" }),
        );
        await waitFor(() =>
            expect(calls("allocate")[0]?.payload).toEqual({
                input: {
                    line_id: "l-2",
                    target: "purchase_invoice",
                    target_id: "p-1",
                    amount: "181.50",
                    customer_id: "",
                },
            }),
        );
        expect(calls("openDocuments")[0]?.payload).toMatchObject({
            direction: "out",
        });
    });

    it("undoes a match and posts after confirmation", async () => {
        mocks.statement = statement({});
        render(<View />);
        const lines = await screen.findAllByTestId("statement-line");
        fireEvent.click(
            within(lines[0]).getByRole("button", {
                name: "Párosítás visszavonása",
            }),
        );
        await waitFor(() =>
            expect(calls("unallocate")[0]?.payload).toEqual({
                allocation_id: "a-1",
            }),
        );
        fireEvent.click(screen.getByRole("button", { name: "Könyvelés" }));
        const confirm = await screen.findByRole("alertdialog");
        // One line is not matched: it goes to the suspense account.
        expect(confirm).toHaveTextContent("1");
        fireEvent.click(
            within(confirm).getByRole("button", { name: "Könyvelés" }),
        );
        await waitFor(() =>
            expect(calls("post")[0]?.payload).toEqual({
                id: "st-1",
                updated_at: "v1",
            }),
        );
    });

    it("shows a posted statement read-only with its entry and gap warning", async () => {
        mocks.statement = statement({
            status: "posted",
            previous_gap: true,
            journal_entry_id: "je-1",
            journal_entry_display_number: "BNK/2027/00001",
        });
        render(<View />);
        expect(await screen.findByTestId("gap-warning")).toBeInTheDocument();
        expect(
            screen.getByRole("link", { name: "BNK/2027/00001" }),
        ).toHaveAttribute("href", "/konyveles/reszletek/je-1");
        expect(
            screen.queryByRole("button", { name: "Könyvelés" }),
        ).not.toBeInTheDocument();
        expect(
            screen.queryByRole("button", { name: "Párosítás visszavonása" }),
        ).not.toBeInTheDocument();
        // A line left on the suspense account can still be matched.
        const lines = screen.getAllByTestId("statement-line");
        expect(
            within(lines[1]).getByRole("button", { name: "Párosítás" }),
        ).toBeInTheDocument();
    });
});
