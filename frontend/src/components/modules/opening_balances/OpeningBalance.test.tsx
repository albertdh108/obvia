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
import OpeningBalance from "./OpeningBalance";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    balance: null as unknown,
    saveResult: null as unknown,
    imported: null as unknown,
}));

vi.mock("react-router", () => ({
    useParams: () => ({ id: "fy-1" }),
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/components/modules/accounting_shared/use_select_options", () => ({
    useSelectOptions: () => [
        { value: "a-400", title: "400 Handelsdebiteuren" },
        { value: "a-440", title: "440 Leveranciers" },
        { value: "a-550", title: "550 Bank" },
    ],
}));
vi.mock("@/components/modules/accounts/lib/slice", () => ({
    select_list: () => ({ kind: "accounts" }),
}));
vi.mock("@/components/modules/customers/lib/slice", () => ({
    select_list: () => ({ kind: "contacts" }),
}));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        get: action("get"),
        save: action("save"),
        post: action("post"),
        remove: action("remove"),
        importCsv: action("import"),
    };
});

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const draftLines = [
    {
        id: "l-1",
        account_id: "a-400",
        account_code: "400",
        account_name: "Handelsdebiteuren",
        contact_id: "c-1",
        contact_name: "Klant nv",
        debit: "121.00",
        credit: "0.00",
        document_number: "2026/0042",
        document_date: "2026-12-01",
        due_date: "2026-12-31",
        payment_reference: null,
    },
    {
        id: "l-2",
        account_id: "a-550",
        account_code: "550",
        account_name: "Bank",
        contact_id: null,
        contact_name: null,
        debit: "0.00",
        credit: "100.00",
        document_number: null,
        document_date: null,
        due_date: null,
        payment_reference: null,
    },
];

const balance = (overrides: object) => ({
    id: "ob-1",
    status: "draft",
    entry_id: null,
    entry_display_number: null,
    allowed: true,
    reason: null,
    lines: draftLines,
    total_debit: "121.00",
    total_credit: "100.00",
    updated_at: "v1",
    ...overrides,
});

function respond(action: { kind: string }) {
    switch (action.kind) {
        case "get":
            return ok(mocks.balance);
        case "save":
            return mocks.saveResult ?? ok(mocks.balance);
        case "import":
            return ok(mocks.imported);
        case "post":
            return ok(mocks.balance);
        default:
            return ok([]);
    }
}

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

const button = (name: RegExp) => screen.getByRole("button", { name });

describe("opening balance", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.toast.mockReset();
        mocks.balance = balance({});
        mocks.saveResult = null;
        mocks.imported = null;
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => respond(action),
        }));
    });
    afterEach(cleanup);

    it("shows the draft with totals and refuses to post when unbalanced", async () => {
        render(<OpeningBalance />);
        expect(await screen.findByTestId("total-debit")).toHaveTextContent(
            "121,00",
        );
        expect(screen.getByTestId("total-credit")).toHaveTextContent("100,00");
        expect(screen.getByTestId("difference")).toHaveTextContent("21,00");
        expect(button(/^Könyvelés/)).toBeDisabled();

        fireEvent.change(screen.getByLabelText("2. sor követel"), {
            target: { value: "121" },
        });
        expect(screen.queryByTestId("difference")).toBeNull();
        // Changed lines must be saved before posting.
        expect(button(/^Könyvelés/)).toBeDisabled();
        fireEvent.click(button(/^Mentés/));
        await waitFor(() => expect(calls("save")).toHaveLength(1));
        expect(calls("save")[0].payload).toMatchObject({
            fiscal_year_id: "fy-1",
            updated_at: "v1",
            lines: [
                {
                    account_code: "400",
                    contact_id: "c-1",
                    debit: "121.00",
                    credit: "0.00",
                    document_number: "2026/0042",
                },
                { account_code: "550", debit: "0.00", credit: "121.00" },
            ],
        });
    });

    it("posts a balanced draft after confirmation", async () => {
        mocks.balance = balance({
            lines: [draftLines[0], { ...draftLines[1], credit: "121.00" }],
            total_credit: "121.00",
        });
        render(<OpeningBalance />);
        await screen.findByTestId("total-debit");
        await waitFor(() => expect(button(/^Könyvelés/)).toBeEnabled());
        fireEvent.click(button(/^Könyvelés/));
        fireEvent.click(
            await screen.findByRole("button", { name: "Könyvelés" }),
        );
        await waitFor(() => expect(calls("post")).toHaveLength(1));
        expect(calls("post")[0].payload).toEqual({
            fiscal_year_id: "fy-1",
            updated_at: "v1",
        });
    });

    it("shows the server errors under the line they belong to", async () => {
        mocks.saveResult = {
            kind: "http_error",
            status: 422,
            body: {
                error: {
                    message: "Hibás adatok",
                    fields: {
                        lines: { "1": { account_code: "Nem könyvelhető" } },
                    },
                },
            },
        };
        render(<OpeningBalance />);
        await screen.findByTestId("total-debit");
        fireEvent.click(button(/^Mentés/));
        expect(await screen.findByText("Nem könyvelhető")).toBeInTheDocument();
    });

    it("fills the lines from a CSV file and lists the bad lines", async () => {
        mocks.imported = {
            lines: [
                {
                    account_code: "440",
                    contact_id: "c-2",
                    contact_name: "Leverancier bv",
                    debit: "0.00",
                    credit: "50.00",
                    document_number: "A-7",
                    document_date: "2026-11-30",
                    due_date: null,
                    payment_reference: null,
                },
            ],
            errors: [{ line: 3, message: "Ismeretlen számla" }],
        };
        render(<OpeningBalance />);
        await screen.findByTestId("total-debit");
        const file = new File(["440;Leverancier bv;;50"], "open.csv", {
            type: "text/csv",
        });
        fireEvent.change(screen.getByTestId("opening-csv"), {
            target: { files: [file] },
        });
        expect(await screen.findByTestId("import-errors")).toHaveTextContent(
            "3. sor: Ismeretlen számla",
        );
        expect(calls("import")[0].payload).toMatchObject({
            fiscal_year_id: "fy-1",
            file,
        });
        expect(screen.getByTestId("total-credit")).toHaveTextContent("50,00");
        expect(screen.getByLabelText("1. sor követel")).toHaveValue("50,00");
    });

    it("shows how the file was read and reads it again with other settings", async () => {
        mocks.imported = {
            lines: [],
            errors: [{ line: 1, message: "Ismeretlen számla" }],
            separator: ";",
            header: true,
        };
        render(<OpeningBalance />);
        await screen.findByTestId("total-debit");
        const file = new File([";;100;0"], "open.csv", { type: "text/csv" });
        fireEvent.change(screen.getByTestId("opening-csv"), {
            target: { files: [file] },
        });
        const options = await screen.findByTestId("csv-options");
        const header = within(options).getByRole("checkbox");
        expect(header).toBeChecked();
        expect(within(options).getByRole("combobox")).toHaveValue(";");
        fireEvent.click(header);
        await waitFor(() => expect(calls("import")).toHaveLength(2));
        expect(calls("import")[1].payload).toMatchObject({
            file,
            options: { separator: ";", header: false },
        });
    });

    it("shows a posted opening balance read-only with its entry", async () => {
        mocks.balance = balance({
            status: "posted",
            entry_id: "e-9",
            entry_display_number: "OPE/2027/00001",
            allowed: false,
            reason: "Már le van könyvelve.",
        });
        render(<OpeningBalance />);
        expect(await screen.findByText("OPE/2027/00001")).toHaveAttribute(
            "href",
            "/konyveles/reszletek/e-9",
        );
        expect(screen.getByText("Klant nv")).toBeInTheDocument();
        expect(screen.queryByRole("button", { name: /^Mentés/ })).toBeNull();
        expect(screen.queryByTestId("opening-csv")).toBeNull();
    });

    it("explains why a later fiscal year has no opening balance", async () => {
        mocks.balance = balance({
            id: null,
            status: null,
            lines: [],
            allowed: false,
            reason: "Csak az első üzleti évhez.",
        });
        render(<OpeningBalance />);
        expect(
            await screen.findByTestId("opening-not-allowed"),
        ).toHaveTextContent("Csak az első üzleti évhez.");
        expect(screen.queryByRole("button", { name: /^Mentés/ })).toBeNull();
    });
});
