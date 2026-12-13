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
    vatReturn: null as unknown,
}));

vi.mock("react-router", () => ({
    useNavigate: () => vi.fn(),
    useParams: () => ({ id: "vr-1" }),
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: vi.fn() } }));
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

const label = (nl: string, hu: string) => ({ nl, en: nl, fr: nl, hu });

/** A Dutch return: two parts of the form, whole euros, no file. */
const NL_RETURN = {
    id: "vr-1",
    period_start: "2027-01-01",
    period_end: "2027-03-31",
    status: "draft",
    country: "NL",
    filing: "none",
    grids: { "1a_omzet": "1000.40", "1a_btw": "210.08", "5b_btw": "40.01" },
    manual_grids: {},
    manual_codes: ["1d_btw"],
    total_due: "170.07",
    total_refund: "0.00",
    updated_at: "v1",
    layout: [
        {
            title: label("1 Prestaties binnenland", "1 Belföldi teljesítések"),
            rows: [
                {
                    code: "1a",
                    label: label("Hoog tarief", "Általános kulcs"),
                    turnover: "1a_omzet",
                    vat: "1a_btw",
                },
                {
                    code: "1d",
                    label: label("Privégebruik", "Magáncélú használat"),
                    vat: "1d_btw",
                },
            ],
        },
        {
            title: label("5 Voorbelasting", "5 Levonható adó"),
            rows: [
                {
                    code: "5b",
                    label: label("Voorbelasting", "Levonható áfa"),
                    vat: "5b_btw",
                },
                {
                    code: "",
                    label: label("Totaal", "Összesen"),
                    computed: "balance",
                },
            ],
        },
    ],
    whole_euros: {
        grids: { "1a_omzet": "1000", "1a_btw": "210", "5b_btw": "41" },
        due: "210",
        deductible: "41",
        balance: "169",
    },
};

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

describe("vat return view with a form layout (NL)", () => {
    beforeEach(() => {
        mocks.vatReturn = NL_RETURN;
        mocks.dispatch.mockReset();
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => ({
                kind: "success",
                status: 200,
                data:
                    action.kind === "download"
                        ? new Blob(["%PDF"])
                        : {
                              data:
                                  action.kind === "lines"
                                      ? []
                                      : mocks.vatReturn,
                          },
            }),
        }));
    });
    afterEach(cleanup);

    it("shows the form in its order in whole euros, the exact amount below", async () => {
        render(<View />);
        const sections = await screen.findAllByTestId("form-section");
        expect(sections).toHaveLength(2);
        expect(sections[0]).toHaveTextContent("1 Belföldi teljesítések");
        expect(screen.getByTestId("form-1a_omzet")).toHaveTextContent(
            /1\s?000.*1\s?000,40/,
        );
        expect(screen.getByTestId("form-1a_btw")).toHaveTextContent(/^210/);
        expect(screen.getByTestId("form-5b_btw")).toHaveTextContent(/^41/);
        expect(screen.getByTestId("form-balance")).toHaveTextContent("169");
        expect(screen.queryByTestId("grid-section")).toBeNull();
    });

    it("offers the PDF and no XML file", async () => {
        render(<View />);
        await screen.findAllByTestId("form-section");
        expect(screen.queryByRole("button", { name: /XML/ })).toBeNull();
        fireEvent.click(screen.getByRole("button", { name: /PDF/ }));
        await waitFor(() => expect(calls("download")).toHaveLength(1));
        expect(calls("download")[0].payload).toEqual({
            path: "/api/vat_returns/pdf?id=vr-1",
        });
    });

    it("saves the line typed in as a form grid", async () => {
        render(<View />);
        const input = await screen.findByLabelText("1d Magáncélú használat");
        fireEvent.change(input, { target: { value: "12,5" } });
        fireEvent.click(
            screen.getByRole("button", { name: /Rovatok mentése/ }),
        );
        await waitFor(() => expect(calls("update")).toHaveLength(1));
        expect(calls("update")[0].payload.input).toMatchObject({
            grid_61: "",
            grids: { "1d_btw": "12.50" },
        });
    });

    it("opens the documents behind a form grid", async () => {
        render(<View />);
        fireEvent.click(
            await screen.findByRole("button", { name: /^1\s?000$/ }),
        );
        await waitFor(() => expect(calls("lines")).toHaveLength(1));
        expect(calls("lines")[0].payload).toEqual({
            id: "vr-1",
            grid: "1a_omzet",
        });
    });
});
