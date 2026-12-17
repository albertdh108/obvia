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
import KvkFiling from "./KvkFiling";
import { kvkQuery } from "./lib/service";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    view: null as unknown,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/modules/fiscal_years/lib/slice", () => ({
    select_list: (payload: unknown) => ({ kind: "years", payload }),
}));
vi.mock("@/components/modules/annual_accounts/lib/slice", () => ({
    downloadFile: (payload: unknown) => ({ kind: "download", payload }),
}));
vi.mock("./lib/slice", () => ({
    kvkView: (payload: unknown) => ({ kind: "view", payload }),
}));

const limits = {
    micro_limits: { assets: "450000", turnover: "900000", employees_below: 10 },
    small_limits: {
        assets: "7500000",
        turnover: "15000000",
        employees_below: 50,
    },
};

const VIEW = {
    fiscal_year_id: "fy-2027",
    fiscal_year: "2027",
    balance_date: "2027-12-31",
    previous_date: "2026-12-31",
    provisional: true,
    company: "Test BV",
    kvk_number: "12345678",
    model: "micro",
    law: "BW Boek 2 art. 395a lid 4",
    source: { law: "Besluit modellen jaarrekening" },
    lines: [
        {
            id: "VLA",
            kind: "item",
            level: 0,
            label: "Vlottende activa",
            official: "Vlottende activa",
            current: "19331.00",
            previous: "18121.00",
        },
        {
            id: "TA",
            kind: "total",
            level: 0,
            label: "Totaal activa",
            official: "Totaal activa",
            current: "19331.00",
            previous: "18121.00",
        },
    ],
    balanced: true,
    difference: "0.00",
    previous_balanced: true,
    unmapped: [],
    size: {
        class: "micro",
        reason: "two_years",
        confirm: false,
        years: [
            {
                balance_date: "2027-12-31",
                assets: "19331.00",
                turnover: "1000.00",
                employees: null,
                micro: true,
                small: true,
                ...limits,
            },
            {
                balance_date: "2026-12-31",
                assets: "18121.00",
                turnover: null,
                employees: null,
                micro: null,
                small: true,
                ...limits,
            },
        ],
        sources: [{ law: "BW Boek 2 art. 395a lid 1" }],
    },
};

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

beforeEach(() => {
    mocks.dispatch.mockReset();
    mocks.view = { kind: "success", status: 200, data: { data: VIEW } };
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => {
            if (action.kind === "view") return mocks.view;
            if (action.kind === "download")
                return {
                    kind: "success",
                    status: 200,
                    data: new Blob(["%PDF"]),
                };
            return {
                kind: "success",
                status: 200,
                data: { data: [{ value: "fy-2027", title: "2027" }] },
            };
        },
    }));
    URL.createObjectURL = vi.fn(() => "blob:x");
    URL.revokeObjectURL = vi.fn();
});
afterEach(cleanup);

describe("KvK filing (NL)", () => {
    it("builds the query without empty fields", () => {
        expect(
            kvkQuery({
                fiscal_year_id: "fy 1",
                model: "",
                employees: " 3 ",
                previous_employees: "",
            }),
        ).toBe("fiscal_year_id=fy%201&employees=3");
    });

    it("shows the balance sheet with last year, the check and the class", async () => {
        render(<KvkFiling />);
        const lines = await screen.findAllByTestId("kvk-line");
        expect(calls("view")[0].payload).toEqual({
            fiscal_year_id: "fy-2027",
            model: "",
            employees: "",
            previous_employees: "",
        });
        expect(lines).toHaveLength(2);
        expect(lines[0]).toHaveTextContent("Vlottende activa");
        expect(lines[0]).toHaveTextContent(/19\s?331,00/);
        expect(lines[0]).toHaveTextContent(/18\s?121,00/);
        expect(screen.getByTestId("kvk-check")).toHaveTextContent(
            "A mérleg egyezik",
        );
        expect(screen.getByTestId("kvk-size-class")).toHaveTextContent("Mikro");
        expect(screen.getByTestId("kvk-reason")).not.toHaveClass(
            "text-destructive",
        );
        const years = screen.getAllByTestId("kvk-size-year");
        expect(years[1]).toHaveTextContent("Nincs az Obviában");
        expect(years[1]).toHaveTextContent("Nem ismert");
        expect(screen.queryByTestId("kvk-notes")).toBeNull();
    });

    it("sends the employees and asks to confirm a class", async () => {
        render(<KvkFiling />);
        await screen.findAllByTestId("kvk-line");
        mocks.view = {
            kind: "success",
            status: 200,
            data: {
                data: {
                    ...VIEW,
                    model: "small",
                    balanced: false,
                    difference: "5.00",
                    unmapped: [
                        { code: "2999", name: "Vraagpost", amount: "5.00" },
                    ],
                    size: {
                        ...VIEW.size,
                        reason: "classes_differ",
                        confirm: true,
                        years: [
                            { ...VIEW.size.years[0], employees: 4 },
                            VIEW.size.years[1],
                        ],
                    },
                },
            },
        };
        fireEvent.change(screen.getByLabelText("Átlagos létszám"), {
            target: { value: "4" },
        });
        fireEvent.click(screen.getByRole("button", { name: "Mutat" }));
        await waitFor(() => expect(calls("view")).toHaveLength(2));
        expect(calls("view")[1].payload.employees).toBe("4");
        expect(await screen.findByTestId("kvk-notes")).toHaveTextContent(
            "üzleti évben: 4",
        );
        expect(screen.getByTestId("kvk-reason")).toHaveClass(
            "text-destructive",
        );
        expect(screen.getByTestId("kvk-check")).toHaveTextContent("5,00");
        expect(screen.getByText(/2999 Vraagpost/)).toBeInTheDocument();
    });

    it("downloads the PDF", async () => {
        render(<KvkFiling />);
        await screen.findAllByTestId("kvk-line");
        fireEvent.click(screen.getByRole("button", { name: /PDF/ }));
        await waitFor(() => expect(calls("download")).toHaveLength(1));
        expect(calls("download")[0].payload).toEqual({
            path: "/api/kvk_filing/pdf?fiscal_year_id=fy-2027",
        });
    });
});
