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
    vatReturn: null as unknown,
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useParams: () => ({ id: "vr-1" }),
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
        update: action("update"),
        close: action("close"),
        remove: action("remove"),
        lines: action("lines"),
        withoutGrids: action("withoutGrids"),
        download: action("download"),
    };
});

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const vatReturn = (overrides: object) => ({
    id: "vr-1",
    period_start: "2027-01-01",
    period_end: "2027-03-31",
    status: "draft",
    grids: { "03": "1000.00", "54": "210.00", "81": "500.00", "59": "105.00" },
    manual_grids: { "61": "12.50" },
    country: "BE",
    manual_fields: [
        { code: "61", editable: true, label: {}, signed: false },
        { code: "62", editable: true, label: {}, signed: false },
    ],
    total_due: "117.50",
    total_refund: "0.00",
    settlement_entry_id: null,
    settlement_entry_display_number: null,
    closed_at: null,
    updated_at: "v1",
    ...overrides,
});

const gridLines = [
    {
        entry_id: "e-1",
        entry_display_number: "VER/2027/0001",
        entry_date: "2027-02-03",
        document_kind: "invoice",
        document_id: "inv-1",
        document_display_number: "2027/00001",
        contact_name: "Klant nv",
        amount: "1000.00",
    },
];

function respond(action: { kind: string }) {
    switch (action.kind) {
        case "get":
            return ok(mocks.vatReturn);
        case "lines":
        case "withoutGrids":
            return ok(gridLines);
        case "close":
            return ok({});
        case "update":
            return ok(mocks.vatReturn);
        default:
            return ok(null);
    }
}

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

describe("vat return view", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.toast.mockReset();
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => respond(action),
        }));
    });
    afterEach(cleanup);

    it("shows the grids in the parts of the official form", async () => {
        mocks.vatReturn = vatReturn({});
        render(<View />);
        const sections = await screen.findAllByTestId("grid-section");
        // Grid 91 (abolished) only on an older return that has it.
        expect(sections).toHaveLength(5);
        expect(screen.queryByTestId("grid-91")).toBeNull();
        expect(sections[0]).toHaveTextContent("II. Kimenő ügyletek");
        const grid03 = screen.getByTestId("grid-03");
        expect(grid03).toHaveTextContent("21%-os ügyletek");
        expect(grid03).toHaveTextContent(/1\s?000,00/);
        expect(screen.getByTestId("grid-71")).toHaveTextContent("117,50");
    });

    it("shows grid 91 on an older return that has it, without lines", async () => {
        mocks.vatReturn = vatReturn({
            period_start: "2021-07-01",
            period_end: "2021-09-30",
            grids: { "03": "1000.00", "91": "99.00" },
            manual_fields: [
                { code: "61", editable: true },
                { code: "62", editable: true },
                { code: "91", editable: false },
            ],
        });
        render(<View />);
        const sections = await screen.findAllByTestId("grid-section");
        expect(sections).toHaveLength(6);
        const grid91 = screen.getByTestId("grid-91");
        expect(grid91).toHaveTextContent("99,00");
        expect(within(grid91).queryByRole("button")).toBeNull();
        expect(screen.queryByLabelText("Rovat 91")).toBeNull();
        expect(screen.getByTestId("grid-91-read-only")).toHaveTextContent(
            "nem számít bele",
        );
    });

    it("shows a stored grid 91 of a newer draft read-only, not counted", async () => {
        mocks.vatReturn = vatReturn({
            period_start: "2026-10-01",
            period_end: "2026-12-31",
            manual_grids: { "61": "12.50", "91": "1200.00" },
        });
        render(<View />);
        const grid91 = await screen.findByTestId("grid-91");
        expect(grid91).toHaveTextContent(/1\s?200,00/);
        expect(within(grid91).queryByRole("textbox")).toBeNull();
        expect(screen.getByTestId("grid-91-read-only")).toHaveTextContent(
            "2021 decembere óta megszűnt",
        );
        // The balance is the server's, without grid 91.
        expect(screen.getByTestId("grid-71")).toHaveTextContent("117,50");
        // Saving sends the editable fields only: 61 and 62.
        fireEvent.click(
            screen.getByRole("button", { name: /Rovatok mentése/ }),
        );
        await waitFor(() => expect(calls("update")).toHaveLength(1));
        expect(
            Object.keys(
                (calls("update")[0].payload as { input: { grids: object } })
                    .input.grids,
            ),
        ).toEqual(["61", "62"]);
    });

    it("opens the lines behind a grid", async () => {
        mocks.vatReturn = vatReturn({});
        render(<View />);
        const grid03 = await screen.findByTestId("grid-03");
        fireEvent.click(within(grid03).getByRole("button", { name: "03" }));
        const line = await screen.findByTestId("grid-line");
        expect(calls("lines")[0].payload).toEqual({ id: "vr-1", grid: "03" });
        expect(
            within(line).getByRole("link", { name: "2027/00001" }),
        ).toHaveAttribute("href", "/szamla/reszletek/inv-1");
        expect(
            within(line).getByRole("link", { name: "VER/2027/0001" }),
        ).toHaveAttribute("href", "/konyveles/reszletek/e-1");
        expect(line).toHaveTextContent("Klant nv");
    });

    it("saves the manual grids as text while draft", async () => {
        mocks.vatReturn = vatReturn({});
        render(<View />);
        const input = await screen.findByLabelText("Rovat 62");
        expect(screen.getByLabelText("Rovat 61")).toHaveValue("12,50");
        fireEvent.change(input, { target: { value: "3,2" } });
        fireEvent.click(
            screen.getByRole("button", { name: /Rovatok mentése/ }),
        );
        await waitFor(() => expect(calls("update")).toHaveLength(1));
        expect(calls("update")[0].payload).toEqual({
            input: {
                id: "vr-1",
                updated_at: "v1",
                grids: { "61": "12.50", "62": "3.20" },
            },
        });
    });

    it("renders the typed-in grids from the server's definition", async () => {
        // Only what the server marks editable gets a field; its label wins.
        mocks.vatReturn = vatReturn({
            manual_fields: [
                {
                    code: "61",
                    editable: true,
                    label: { hu: "Helyesbítés a szerver szerint" },
                },
                { code: "62", editable: false },
            ],
            manual_grids: { "61": "12.50", "62": "4.00" },
        });
        render(<View />);
        const grid61 = await screen.findByTestId("grid-61");
        expect(grid61).toHaveTextContent("Helyesbítés a szerver szerint");
        expect(screen.getByLabelText("Rovat 61")).toHaveValue("12,50");
        expect(screen.queryByLabelText("Rovat 62")).toBeNull();
        expect(screen.getByTestId("grid-62")).toHaveTextContent("4,00");
        expect(screen.getByTestId("grid-62-read-only")).toHaveTextContent(
            "már nem módosítható",
        );
        fireEvent.click(
            screen.getByRole("button", { name: /Rovatok mentése/ }),
        );
        await waitFor(() => expect(calls("update")).toHaveLength(1));
        expect(calls("update")[0].payload).toEqual({
            input: { id: "vr-1", updated_at: "v1", grids: { "61": "12.50" } },
        });
    });

    it("lists the grids of another pack without the Belgian form", async () => {
        mocks.vatReturn = vatReturn({
            country: "XX",
            grids: { "1a": "100.00", "2": "21.00" },
            manual_grids: {},
            manual_fields: [
                { code: "1d", editable: true, label: { hu: "Javítás" } },
            ],
        });
        render(<View />);
        const list = await screen.findByTestId("grid-list");
        expect(screen.queryAllByTestId("grid-section")).toHaveLength(0);
        expect(within(list).getByTestId("grid-1a")).toHaveTextContent("100,00");
        expect(within(list).getByTestId("grid-1d")).toHaveTextContent(
            "Javítás",
        );
        expect(screen.queryByTestId("grid-61")).toBeNull();
        fireEvent.change(screen.getByLabelText("Rovat 1d"), {
            target: { value: "5" },
        });
        fireEvent.click(
            screen.getByRole("button", { name: /Rovatok mentése/ }),
        );
        await waitFor(() => expect(calls("update")).toHaveLength(1));
        expect(calls("update")[0].payload).toEqual({
            input: { id: "vr-1", updated_at: "v1", grids: { "1d": "5.00" } },
        });
    });

    it("names the lock date before closing", async () => {
        mocks.vatReturn = vatReturn({});
        render(<View />);
        fireEvent.click(
            await screen.findByRole("button", { name: /^Lezárás/ }),
        );
        const dialog = await screen.findByRole("alertdialog");
        expect(dialog).toHaveTextContent("2027. 03. 31.");
        fireEvent.click(
            within(dialog).getByRole("button", { name: "Lezárás" }),
        );
        await waitFor(() => expect(calls("close")).toHaveLength(1));
        expect(calls("close")[0].payload).toEqual({
            id: "vr-1",
            updated_at: "v1",
        });
        await waitFor(() =>
            expect(mocks.toast).toHaveBeenCalledWith({
                type: "success",
                title: "A bevallás lezárva.",
            }),
        );
    });

    it("lists the documents without grids", async () => {
        mocks.vatReturn = vatReturn({ entries_without_grids: 2 });
        render(<View />);
        const warning = await screen.findByTestId("without-grids");
        expect(warning).toHaveTextContent("2 lekönyvelt bizonylatának");
        fireEvent.click(
            within(warning).getByRole("button", {
                name: "Bizonylatok megjelenítése",
            }),
        );
        const line = await screen.findByTestId("grid-line");
        expect(calls("withoutGrids")[0].payload).toEqual({ id: "vr-1" });
        expect(line).toHaveTextContent("Klant nv");
        expect(line).not.toHaveTextContent("1000,00");
    });

    it("warns when the books and the return differ", async () => {
        mocks.vatReturn = vatReturn({
            ledger_balance: "127.50",
            return_balance: "105.00",
            balance_difference: "22.50",
        });
        render(<View />);
        const warning = await screen.findByTestId("balance-difference");
        expect(warning).toHaveTextContent("22,50");
        expect(warning).toHaveTextContent("127,50");
        expect(warning).toHaveTextContent("105,00");
        fireEvent.click(screen.getByRole("button", { name: /^Lezárás/ }));
        expect(await screen.findByTestId("close-difference")).toHaveTextContent(
            "22,50",
        );
    });

    it("shows no warnings when the books and the return agree", async () => {
        mocks.vatReturn = vatReturn({
            ledger_balance: "105.00",
            return_balance: "105.00",
            balance_difference: "0.00",
            entries_without_grids: 0,
        });
        render(<View />);
        await screen.findByTestId("grid-03");
        expect(screen.queryByTestId("balance-difference")).toBeNull();
        expect(screen.queryByTestId("without-grids")).toBeNull();
        fireEvent.click(screen.getByRole("button", { name: /^Lezárás/ }));
        await screen.findByRole("alertdialog");
        expect(screen.queryByTestId("close-difference")).toBeNull();
    });

    it("shows a closed return without fields or closing", async () => {
        mocks.vatReturn = vatReturn({
            status: "closed",
            settlement_entry_id: "e-9",
            settlement_entry_display_number: "DIV/2027/0004",
            closed_at: "2027-04-15T10:00:00Z",
        });
        render(<View />);
        expect(
            await screen.findByRole("link", { name: "DIV/2027/0004" }),
        ).toHaveAttribute("href", "/konyveles/reszletek/e-9");
        expect(screen.queryByLabelText("Rovat 61")).toBeNull();
        expect(screen.getByTestId("grid-61")).toHaveTextContent("12,50");
        expect(screen.queryByRole("button", { name: /^Lezárás/ })).toBeNull();
        expect(
            screen.getByRole("button", { name: /XML letöltése/ }),
        ).toBeInTheDocument();
    });
});
