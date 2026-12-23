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
import List from "./List";
import ClientListing from "./ClientListing";
import IntraListing from "./IntraListing";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    navigate: vi.fn(),
    toast: vi.fn(),
    responses: {} as Record<string, unknown>,
    pack: null as unknown,
}));

vi.mock("react-router", () => ({
    useNavigate: () => mocks.navigate,
    useSearchParams: () => [new URLSearchParams(), vi.fn()],
    Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
        <a href={to}>{children}</a>
    ),
}));
vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/modules/countries/lib/use_company_pack", () => ({
    useCompanyPack: () => mocks.pack,
}));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("./lib/slice", () => {
    const action = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        list: action("list"),
        create: action("create"),
        remove: action("remove"),
        clientListing: action("clients"),
        intraListing: action("intra"),
        download: action("download"),
    };
});

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

beforeEach(() => {
    mocks.dispatch.mockReset();
    mocks.navigate.mockReset();
    mocks.toast.mockReset();
    mocks.responses = {};
    mocks.pack = null;
    mocks.dispatch.mockImplementation((action: { kind: string }) => ({
        unwrap: async () => ok(mocks.responses[action.kind] ?? []),
    }));
});
afterEach(cleanup);

describe("vat return list", () => {
    it("shows the periods with their balance", async () => {
        mocks.responses["list"] = [
            {
                id: "vr-1",
                period_start: "2027-01-01",
                period_end: "2027-03-31",
                status: "closed",
                grids: {},
                total_due: "117.50",
                total_refund: "0.00",
            },
        ];
        render(<List />);
        const row = await screen.findByTestId("return-row");
        expect(row).toHaveTextContent("Lezárt");
        expect(row).toHaveTextContent("117,50");
    });

    it("creates the next open period and opens it", async () => {
        mocks.responses["create"] = { id: "vr-2" };
        render(<List />);
        fireEvent.click(screen.getByRole("button", { name: /Új bevallás/ }));
        await waitFor(() =>
            expect(mocks.navigate).toHaveBeenCalledWith(
                "/afa-bevallas/reszletek/vr-2",
            ),
        );
        expect(calls("create")[0].payload).toEqual({ period_start: "" });
    });

    it("says when the company's country has no VAT return", async () => {
        // The server's answer for a country without a pack: no Belgian
        // form, no new return; the returns made before stay listed.
        mocks.pack = {
            country: "NL",
            pack: "",
            reports: [],
            unavailable_reports: ["vat_returns", "vat_listings"],
            bank_formats: [],
            chart_templates: [],
        };
        mocks.responses["list"] = [
            {
                id: "vr-1",
                period_start: "2027-01-01",
                period_end: "2027-03-31",
                status: "closed",
                country: "BE",
                grids: {},
                total_due: "117.50",
                total_refund: "0.00",
            },
        ];
        render(<List />);
        expect(await screen.findByTestId("vat-unavailable")).toHaveTextContent(
            "NL",
        );
        expect(
            screen.queryByRole("button", { name: /Új bevallás/ }),
        ).toBeNull();
        expect(await screen.findByTestId("return-row")).toHaveTextContent(
            "117,50",
        );
    });
});

describe("listings", () => {
    it("show the client listing of last year with its total", async () => {
        mocks.responses["clients"] = [
            {
                customer_id: "c-1",
                name: "Klant nv",
                vat_number: "BE0123456749",
                turnover: "1000.00",
                vat: "210.00",
            },
            {
                customer_id: "c-2",
                name: "Klant bv",
                vat_number: "BE0987654394",
                turnover: "500.00",
                vat: "105.00",
            },
        ];
        render(<ClientListing today={new Date(2027, 1, 10)} />);
        expect(await screen.findAllByTestId("listing-row")).toHaveLength(2);
        expect(calls("clients")[0].payload).toEqual({ year: "2026" });
        expect(screen.getByTestId("total-turnover")).toHaveTextContent(
            /1\s?500,00/,
        );
    });

    it("show customers with an invalid Belgian number apart and block the XML", async () => {
        mocks.responses["clients"] = [
            {
                customer_id: "c-1",
                name: "Klant nv",
                vat_number: "BE0123456749",
                turnover: "1000.00",
                vat: "210.00",
                invalid: false,
            },
            {
                customer_id: "c-2",
                name: "Oud nummer",
                vat_number: "BE0987654321",
                turnover: "400.00",
                vat: "84.00",
                invalid: true,
            },
        ];
        render(<ClientListing today={new Date(2027, 1, 10)} />);
        expect(await screen.findAllByTestId("listing-row")).toHaveLength(1);
        const warning = screen.getByTestId("listing-invalid");
        expect(warning).toHaveTextContent("Oud nummer");
        expect(warning).toHaveTextContent("BE0987654321");
        expect(warning).toHaveTextContent(/400,00/);
        expect(screen.getByTestId("total-turnover")).toHaveTextContent(
            /1\s?000,00/,
        );
        expect(screen.getByRole("button", { name: /XML/ })).toBeDisabled();
    });

    it("show customers whose country is in doubt as warnings, without blocking", async () => {
        mocks.responses["clients"] = [
            {
                customer_id: "c-1",
                name: "Klant nv",
                vat_number: "BE0123456749",
                turnover: "1000.00",
                vat: "210.00",
                invalid: false,
                warning: null,
            },
            {
                customer_id: "c-4",
                name: "Zonder land",
                vat_number: "12345",
                turnover: "300.00",
                vat: "63.00",
                invalid: false,
                warning: "country_unknown",
            },
            {
                customer_id: "c-5",
                name: "Buitenlands adres",
                vat_number: "0987654394",
                turnover: "600.00",
                vat: "126.00",
                invalid: false,
                warning: "foreign_address",
            },
        ];
        render(<ClientListing today={new Date(2027, 1, 10)} />);
        expect(await screen.findAllByTestId("listing-row")).toHaveLength(1);
        const warnings = screen.getByTestId("listing-warnings");
        const items = within(warnings).getAllByRole("listitem");
        expect(items).toHaveLength(2);
        expect(items[0]).toHaveTextContent("Zonder land");
        expect(items[0]).toHaveTextContent("az ország ismeretlen");
        expect(items[1]).toHaveTextContent("0987654394");
        expect(items[1]).toHaveTextContent("belgának tűnik, de a cím külföldi");
        expect(screen.queryByTestId("listing-invalid")).toBeNull();
        expect(screen.getByTestId("total-turnover")).toHaveTextContent(
            /1\s?000,00/,
        );
        expect(screen.getByRole("button", { name: /XML/ })).toBeEnabled();
    });

    it("show the intra-Community rows that cannot be filed before the download", async () => {
        mocks.responses["intra"] = [
            {
                customer_id: "c-3",
                name: "Kunde GmbH",
                vat_number: "DE123456789",
                code: "L",
                amount: "800.00",
                problem: null,
            },
            {
                customer_id: "c-6",
                name: "Belfast Ltd",
                vat_number: "XI123456789",
                code: "S",
                amount: "200.00",
                problem: "xi_services",
            },
            {
                customer_id: "c-7",
                name: "Klant NL",
                vat_number: "NL123456789B019",
                code: "L",
                amount: "300.00",
                problem: "vat_invalid",
            },
        ];
        render(<IntraListing today={new Date(2027, 4, 2)} />);
        expect(await screen.findAllByTestId("listing-row")).toHaveLength(1);
        const invalid = screen.getByTestId("listing-invalid");
        const items = within(invalid).getAllByRole("listitem");
        expect(items).toHaveLength(2);
        expect(items[0]).toHaveTextContent("Belfast Ltd");
        expect(items[0]).toHaveTextContent("XI123456789");
        expect(items[0]).toHaveTextContent("északír (XI) adószám");
        expect(items[1]).toHaveTextContent("NL123456789B019");
        expect(items[1]).toHaveTextContent("nem érvényes közösségi adószám");
        expect(screen.getByTestId("total-amount")).toHaveTextContent("800,00");
        expect(screen.getByRole("button", { name: /XML/ })).toBeDisabled();
    });

    it("show the intra-Community listing of the last quarter", async () => {
        mocks.responses["intra"] = [
            {
                customer_id: "c-3",
                name: "Kunde GmbH",
                vat_number: "DE123456789",
                code: "S",
                amount: "800.00",
            },
        ];
        render(<IntraListing today={new Date(2027, 4, 2)} />);
        const row = await screen.findByTestId("listing-row");
        expect(row).toHaveTextContent("S: szolgáltatás");
        expect(calls("intra")[0].payload).toEqual({
            period_start: "2027-01-01",
            period_end: "2027-03-31",
        });
        fireEvent.change(screen.getByLabelText("Ettől"), {
            target: { value: "2027-04-01" },
        });
        fireEvent.change(screen.getByLabelText("Eddig"), {
            target: { value: "2027-06-30" },
        });
        fireEvent.click(screen.getByRole("button", { name: "Mutat" }));
        await waitFor(() => expect(calls("intra")).toHaveLength(2));
        expect(calls("intra")[1].payload).toEqual({
            period_start: "2027-04-01",
            period_end: "2027-06-30",
        });
    });
});
