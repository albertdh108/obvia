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
import Report from "./Report";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    saveBlob: vi.fn(),
    report: null as unknown,
    download: null as unknown,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/components/modules/vat_returns/lib/helpers", () => ({
    saveBlob: mocks.saveBlob,
}));
vi.mock("./lib/slice", () => ({
    report: (payload: unknown) => ({ kind: "report", payload }),
    downloadJsonl: (payload: unknown) => ({ kind: "download", payload }),
}));

const row = (overrides: object) => ({
    customer_id: "c-1",
    name: "Jan Peeters",
    kind: "person",
    identification: "**.**.**-***.28",
    box_2060: "0.00",
    box_2061: "600.00",
    box_2062: "0.00",
    box_2063: "45.50",
    total: "645.50",
    excluded: "0.00",
    status: "fiche",
    sequence: 1,
    problems: [],
    warnings: [],
    ...overrides,
});

const data = (overrides: object) => ({
    year: 2026,
    debtor: {
        name: "Voorbeeld BV",
        enterprise_number: "0123456749",
        address: "Kerkstraat 1, 9000 Gent, BE",
        problems: [],
    },
    contact: {
        first_name: "Eva",
        last_name: "Janssens",
        email: "eva@example.com",
        phone: "",
    },
    rows: [
        row({}),
        row({
            customer_id: "c-2",
            name: "Klein BV",
            kind: "organisation",
            identification: "0222333444",
            box_2061: "200.00",
            box_2063: "0.00",
            total: "200.00",
            status: "below_threshold",
            sequence: null,
        }),
    ],
    problems: [],
    fiche_count: 1,
    can_download: true,
    ...overrides,
});

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

const downloadButton = () =>
    screen.getByRole("button", { name: /JSON-fájl letöltése/ });

describe("fiches 281.50 page", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.toast.mockReset();
        mocks.saveBlob.mockReset();
        mocks.report = {
            kind: "success",
            status: 200,
            data: { data: data({}) },
        };
        mocks.download = {
            kind: "success",
            status: 200,
            data: new Blob(["{}\n"]),
        };
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () =>
                action.kind === "report" ? mocks.report : mocks.download,
            abort: vi.fn(),
        }));
    });
    afterEach(cleanup);

    it("shows the amounts per beneficiary and downloads the file", async () => {
        render(<Report today={new Date(2027, 1, 1)} />);
        const rows = await screen.findAllByTestId("fiche-row");
        expect(calls("report")[0].payload).toEqual({ year: "2026" });
        expect(rows[0]).toHaveTextContent("Jan Peeters");
        expect(rows[0]).toHaveTextContent("645,50");
        expect(rows[0]).toHaveTextContent("1. fiche");
        expect(rows[1]).toHaveTextContent("250 euró alatt");
        expect(
            screen.getByRole("columnheader", { name: "Kedvezményezett" }),
        ).toBeInTheDocument();
        expect(screen.getByTestId("debtor")).toHaveTextContent("0123456749");
        expect(screen.getByLabelText("E-mail cím")).toHaveValue(
            "eva@example.com",
        );

        fireEvent.change(screen.getByLabelText("Telefonszám"), {
            target: { value: "0470 12 34 56" },
        });
        fireEvent.click(downloadButton());
        await waitFor(() => expect(mocks.saveBlob).toHaveBeenCalled());
        expect(calls("download")[0].payload).toEqual({
            path: "/api/fiches_28150/jsonl?year=2026&email=eva%40example.com&phone=0470%2012%2034%2056",
        });
        expect(mocks.saveBlob.mock.calls[0][1]).toBe("fiches-28150-2026.jsonl");
    });

    it("shows the problems and blocks the download", async () => {
        mocks.report = {
            kind: "success",
            status: 200,
            data: {
                data: data({
                    problems: ["A cég címe hiányos"],
                    can_download: false,
                    rows: [
                        row({
                            problems: ["A keresztnév hiányzik"],
                            warnings: ["2028-tól kötelező"],
                        }),
                    ],
                }),
            },
        };
        render(<Report today={new Date(2027, 1, 1)} />);
        expect(await screen.findByTestId("problems")).toHaveTextContent(
            "A cég címe hiányos",
        );
        expect(screen.getByTestId("row-problems")).toHaveTextContent(
            "A keresztnév hiányzik",
        );
        expect(screen.getByTestId("row-warnings")).toHaveTextContent(
            "2028-tól kötelező",
        );
        expect(downloadButton()).toBeDisabled();
    });

    it("shows the field errors of a refused file", async () => {
        mocks.download = {
            kind: "http_error",
            status: 422,
            body: {
                error: {
                    message: "Kérjük ellenőrizze a hibás mezőket!",
                    fields: { phone: "Hibás telefonszám" },
                },
            },
        };
        render(<Report today={new Date(2027, 1, 1)} />);
        await screen.findAllByTestId("fiche-row");
        fireEvent.click(downloadButton());
        expect(
            await screen.findByText("Hibás telefonszám"),
        ).toBeInTheDocument();
        expect(mocks.saveBlob).not.toHaveBeenCalled();
    });

    it("names rows with only invoices with VAT", async () => {
        mocks.report = {
            kind: "success",
            status: 200,
            data: {
                data: data({
                    rows: [
                        row({
                            box_2061: "0.00",
                            box_2063: "0.00",
                            total: "0.00",
                            excluded: "1000.00",
                            status: "excluded",
                            sequence: null,
                        }),
                    ],
                }),
            },
        };
        render(<Report today={new Date(2027, 1, 1)} />);
        const [only] = await screen.findAllByTestId("fiche-row");
        expect(only).toHaveTextContent("Áfás számlák (nincs fiche)");
    });

    it("loads another year", async () => {
        render(<Report today={new Date(2027, 1, 1)} />);
        await screen.findAllByTestId("fiche-row");
        fireEvent.change(screen.getByLabelText("Év"), {
            target: { value: "2027" },
        });
        fireEvent.click(screen.getByRole("button", { name: "Mutat" }));
        await waitFor(() => expect(calls("report")).toHaveLength(2));
        expect(calls("report")[1].payload).toEqual({ year: "2027" });
        // The rows of 2026 do not stay under 2027.
        expect(screen.queryAllByTestId("fiche-row")).toHaveLength(0);
    });
});
