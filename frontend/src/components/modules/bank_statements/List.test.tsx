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
import List from "./List";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    navigate: vi.fn(),
    toast: vi.fn(),
    imported: [] as string[],
    bankFormats: null as string[] | null,
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useSearchParams: () => [new URLSearchParams(), vi.fn()],
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        list: action("list"),
        remove: action("remove"),
        importCoda: action("import"),
    };
});
vi.mock("@/components/modules/countries/lib/use_company_pack", () => ({
    useCompanyPack: () =>
        mocks.bankFormats === null
            ? null
            : { country: "HU", bank_formats: mocks.bankFormats },
}));
vi.mock("@/components/modules/journals/lib/slice", () => ({
    select_list: () => ({ kind: "journals" }),
}));

const rows = [
    {
        id: "st-1",
        journal_id: "jr-bnk",
        journal_code: "BNK",
        display_number: "BNK/2027/001",
        old_balance: "1000.00",
        new_balance: "1181.50",
        new_balance_date: "2027-01-20",
        status: "posted",
    },
];

function respond(action: { kind: string }) {
    switch (action.kind) {
        case "list":
            return {
                kind: "success",
                status: 200,
                data: { meta: { page: 1, limit: 25, total: 1 }, data: rows },
            };
        case "import":
            return { kind: "success", status: 201, data: mocks.imported };
        default:
            return { kind: "success", status: 200, data: { data: [] } };
    }
}

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

describe("bank statement list", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.navigate.mockReset();
        mocks.toast.mockReset();
        mocks.bankFormats = null;
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => respond(action),
        }));
    });
    afterEach(cleanup);

    it("lists the statements with their balances", async () => {
        render(<List />);
        const row = await screen.findByTestId("statement-row");
        expect(row).toHaveTextContent("BNK/2027/001");
        expect(row).toHaveTextContent("1181,50");
        expect(row).toHaveTextContent("Könyvelve");
    });

    it("opens the statement after reading a CODA file with one statement", async () => {
        mocks.imported = ["st-9"];
        render(<List />);
        const file = new File(["0000"], "uittreksel.cod");
        fireEvent.change(screen.getByTestId("coda-input"), {
            target: { files: [file] },
        });
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/bankkivonat/reszletek/st-9",
            ),
        );
        expect(calls("import")[0]?.payload).toEqual({ file });
    });

    it("hides the CODA import when the pack has no CODA", async () => {
        mocks.bankFormats = [];
        render(<List />);
        await screen.findByTestId("statement-row");
        expect(screen.queryByTestId("coda-input")).not.toBeInTheDocument();
    });

    it("reads camt.053 for a pack with that format", async () => {
        mocks.bankFormats = ["camt053"];
        render(<List />);
        await screen.findByTestId("statement-row");
        expect(
            screen.getByRole("button", {
                name: "Bankkivonat beolvasása (camt.053)",
            }),
        ).toBeInTheDocument();
        expect(screen.queryByText("CODA beolvasása")).toBeNull();
    });

    it("stays on the list when a file holds several statements", async () => {
        mocks.imported = ["st-9", "st-10"];
        render(<List />);
        fireEvent.change(screen.getByTestId("coda-input"), {
            target: { files: [new File(["0000"], "a.cod")] },
        });
        await waitFor(() => expect(mocks.toast).toHaveBeenCalled());
        expect(mocks.navigate).not.toHaveBeenCalled();
        await waitFor(() => expect(calls("list").length).toBeGreaterThan(1));
    });
});
