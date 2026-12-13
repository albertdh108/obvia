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
import IcpListing from "./IcpListing";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    result: null as unknown,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return { icpView: action("icp"), download: action("download") };
});

const VIEW = {
    period_start: "2027-01-01",
    period_end: "2027-03-31",
    period: "quarter",
    deadline: "2027-04-30",
    rows: [
        {
            customer_id: "c7",
            name: "Kunde ohne Nummer",
            country: "",
            vat_number: "",
            goods: "10",
            services: "",
            triangular: "",
            problem: "no_vat_number",
        },
        {
            customer_id: "c2",
            name: "Client BE",
            country: "BE",
            vat_number: "0987654321",
            goods: "1350",
            services: "",
            triangular: "120",
            problem: null,
        },
    ],
    total: "1470",
    return_3b: "1480",
    difference: "-10",
};

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

beforeEach(() => {
    mocks.dispatch.mockReset();
    mocks.result = { kind: "success", status: 200, data: { data: VIEW } };
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () =>
            action.kind === "download"
                ? { kind: "success", status: 200, data: new Blob(["%PDF"]) }
                : mocks.result,
    }));
});
afterEach(cleanup);

describe("ICP listing (NL)", () => {
    it("shows the customers per kind in whole euros and the check against 3b", async () => {
        render(<IcpListing today={new Date(2027, 4, 2)} />);
        const rows = await screen.findAllByTestId("icp-row");
        expect(calls("icp")[0].payload).toEqual({
            period_start: "2027-01-01",
            period_end: "2027-03-31",
        });
        expect(rows).toHaveLength(2);
        expect(rows[0]).toHaveTextContent("Nincs adószám: nem kerül a listára");
        expect(rows[1]).toHaveTextContent("BE");
        expect(rows[1]).toHaveTextContent("0987654321");
        expect(rows[1]).toHaveTextContent(/1\s?350/);
        expect(rows[1]).toHaveTextContent("120");
        expect(screen.getByTestId("icp-deadline")).toHaveTextContent(
            "Negyedév",
        );
        expect(screen.getByTestId("icp-total")).toHaveTextContent(/1\s?470/);
        expect(screen.getByTestId("icp-3b")).toHaveTextContent(/1\s?480/);
        expect(screen.getByTestId("icp-difference")).toHaveTextContent("-10");
        expect(
            screen.getByText(/A listának meg kell egyeznie/),
        ).toBeInTheDocument();
    });

    it("offers the PDF and no XML file", async () => {
        render(<IcpListing today={new Date(2027, 4, 2)} />);
        await screen.findAllByTestId("icp-row");
        expect(screen.queryByRole("button", { name: /XML/ })).toBeNull();
        URL.createObjectURL = vi.fn(() => "blob:x");
        URL.revokeObjectURL = vi.fn();
        fireEvent.click(screen.getByRole("button", { name: /PDF/ }));
        await waitFor(() => expect(calls("download")).toHaveLength(1));
        expect(calls("download")[0].payload).toEqual({
            path: "/api/icp/pdf?period_start=2027-01-01&period_end=2027-03-31",
        });
    });

    it("shows why a period is refused", async () => {
        mocks.result = {
            kind: "http_error",
            status: 422,
            body: {
                error: {
                    message:
                        "Negyedéves ICP-lista nem adható be: havonta adja be",
                },
            },
        };
        render(<IcpListing today={new Date(2027, 4, 2)} />);
        expect(await screen.findByRole("alert")).toHaveTextContent(
            "havonta adja be",
        );
        expect(screen.queryByTestId("icp-row")).toBeNull();
        expect(screen.getByRole("button", { name: /PDF/ })).toBeDisabled();
    });
});
