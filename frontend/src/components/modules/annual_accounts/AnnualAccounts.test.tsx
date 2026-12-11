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
import AnnualAccounts from "./AnnualAccounts";

const mocks = vi.hoisted(() => ({
    dispatch: vi.fn(),
    toast: vi.fn(),
    saveBlob: vi.fn(),
    results: {} as Record<string, unknown>,
}));

vi.mock("@/store/hooks.ts", () => ({ useAppDispatch: () => mocks.dispatch }));
vi.mock("@/components/ui/toast-lib", () => ({ toast: { add: mocks.toast } }));
vi.mock("@/components/modules/vat_returns/lib/helpers", () => ({
    saveBlob: mocks.saveBlob,
}));
vi.mock("@/components/modules/fiscal_years/lib/slice", () => ({
    select_list: () => ({ kind: "years" }),
}));
vi.mock("@/components/modules/accounting_shared/OptionSelect", async () => {
    const { NativeSelect } =
        await import("@/components/modules/sales/test_select");
    return { OptionSelect: NativeSelect };
});
vi.mock("./lib/slice", () => {
    const thunk = (kind: string) => (payload: unknown) => ({ kind, payload });
    return {
        getCompany: thunk("company"),
        saveCompany: thunk("save_company"),
        getAccount: thunk("get"),
        saveAccount: thunk("save"),
        uploadPreviousFiling: thunk("upload"),
        removePreviousFiling: thunk("remove"),
        downloadFile: thunk("download"),
    };
});

const amount = (code: string, period: string, value: string | null) => ({
    column: period === "current" ? "c1" : "c2",
    code,
    period,
    kind: "amount",
    value,
    source: value === null ? "none" : "books",
    editable: false,
});

const account = (overrides: object = {}) => ({
    fiscal_year: {
        id: "fy-2026",
        name: "2026",
        start_date: "2026-01-01",
        end_date: "2026-12-31",
        status: "open",
    },
    saved: true,
    provisional: true,
    model: "m87-f",
    meeting_date: "2027-06-10",
    no_employees: false,
    previous_source: "none",
    previous_year: null,
    previous_filing_name: null,
    company: { name: "Voorbeeld BV", enterprise_number: "0123456749" },
    officers: [],
    tables: [
        {
            section: "s.04.00",
            id: "balance",
            title: "ACTIVA",
            part: "balance_sheet",
            columns: [
                { id: "c1", label: "Boekjaar", period: "current" },
                { id: "c2", label: "Vorig boekjaar", period: "previous" },
            ],
            rows: [
                {
                    id: "r1",
                    depth: 0,
                    code: "20/58",
                    label: "TOTAAL DER ACTIVA",
                    is_abstract: false,
                    cells: [
                        amount("20/58", "current", "51170.00"),
                        {
                            ...amount("20/58", "previous", null),
                            editable: true,
                        },
                    ],
                },
            ],
        },
        {
            section: "s.10.00",
            id: "social",
            part: "social",
            columns: [{ id: "c1", label: "Voltijds", period: "current" }],
            rows: [
                {
                    id: "r2",
                    depth: 1,
                    code: "1001",
                    label: "Gemiddeld aantal werknemers",
                    is_abstract: false,
                    cells: [
                        {
                            column: "c1",
                            code: "1001",
                            period: "current",
                            kind: "decimal",
                            value: "1.5",
                            source: "manual",
                            editable: true,
                        },
                    ],
                },
            ],
        },
    ],
    checks: [
        {
            code: "provisional",
            level: "warning",
            message: "Het boekjaar is nog niet afgesloten",
        },
    ],
    unmapped: [],
    taxonomy: "26.0.15",
    updated_at: null,
    ...overrides,
});

const company = {
    company: {
        name: "Voorbeeld BV",
        enterprise_number: "0123456749",
        legal_form: "m610",
        court: "m09",
        street: "Kerkstraat",
        number: "1",
        postal_code: "9000",
        city: "Gent",
        country: "BE",
        last_deed_date: null,
    },
    officers: [
        {
            kind: "person",
            name: "Peeters",
            first_name: "Jan",
            function: "m30",
            mandate_start: null,
            mandate_end: null,
            country: "BE",
        },
    ],
    legal_forms: [
        {
            code: "m610",
            label: { nl: "Besloten vennootschap", en: "Private company" },
        },
    ],
    courts: [{ code: "m09", label: { en: "Ghent" } }],
    functions: [{ code: "m30", label: { en: "Manager" } }],
};

const ok = (data: unknown) => ({
    kind: "success",
    status: 200,
    data: { data },
});

const calls = (kind: string) =>
    mocks.dispatch.mock.calls
        .map(([action]) => action)
        .filter((action) => action.kind === kind);

describe("annual accounts page", () => {
    beforeEach(() => {
        mocks.dispatch.mockReset();
        mocks.toast.mockReset();
        mocks.saveBlob.mockReset();
        mocks.results = {
            years: ok([
                { value: "fy-2026", title: "2026" },
                { value: "fy-2025", title: "2025" },
            ]),
            company: ok(company),
            get: ok(account()),
            save: ok(account()),
            save_company: ok(company),
            upload: ok(
                account({
                    previous_source: "filing",
                    previous_filing_name: "vorig.xbrl",
                }),
            ),
            download: { kind: "success", status: 200, data: new Blob(["x"]) },
        };
        mocks.dispatch.mockImplementation((action: { kind: string }) => ({
            unwrap: async () => mocks.results[action.kind],
            abort: vi.fn(),
        }));
    });
    afterEach(cleanup);

    it("shows the tables of the most recent year and saves the rubrics typed in", async () => {
        render(<AnnualAccounts />);
        expect(
            await screen.findByTestId("table-s.04.00-balance"),
        ).toHaveTextContent(/51\s170,00/);
        expect(calls("get")[0].payload).toEqual({ fiscal_year_id: "fy-2026" });
        expect(screen.getByTestId("checks")).toHaveTextContent(
            "Het boekjaar is nog niet afgesloten",
        );
        expect(screen.getByLabelText("1001 Voltijds")).toHaveValue("1.5");

        fireEvent.change(screen.getByLabelText("20/58 Vorig boekjaar"), {
            target: { value: "40000" },
        });
        fireEvent.change(screen.getByTestId("model"), {
            target: { value: "m81-f" },
        });
        fireEvent.click(screen.getByRole("button", { name: "Mentés" }));
        await waitFor(() => expect(calls("save")).toHaveLength(1));
        expect(calls("save")[0].payload.input).toEqual({
            fiscal_year_id: "fy-2026",
            model: "m81-f",
            meeting_date: "2027-06-10",
            no_employees: false,
            current: { "1001": "1.5" },
            previous: { "20/58": "40000" },
            previous_start: "",
            previous_end: "",
            previous_identical: null,
        });
    });

    it("keeps last year's filed figures out of the rubrics typed in", async () => {
        const filed = account();
        filed.tables[0].rows[0].cells[1] = {
            ...filed.tables[0].rows[0].cells[1],
            value: "40000.00",
            source: "filing",
        };
        mocks.results.get = ok(filed);
        render(<AnnualAccounts />);
        await screen.findByTestId("table-s.04.00-balance");
        const input = screen.getByLabelText("20/58 Vorig boekjaar");
        expect(input).toHaveValue("");
        expect(input).toHaveAttribute(
            "placeholder",
            expect.stringMatching(/40\s000,00/),
        );
        fireEvent.click(screen.getByRole("button", { name: "Mentés" }));
        await waitFor(() => expect(calls("save")).toHaveLength(1));
        expect(calls("save")[0].payload.input.previous).toEqual({});
    });

    it("shows the field errors of a refused save", async () => {
        mocks.results.save = {
            kind: "http_error",
            status: 422,
            body: {
                error: {
                    message: "Kérjük ellenőrizze a hibás mezőket!",
                    fields: { "current.1001": "Legfeljebb egy tizedes" },
                },
            },
        };
        render(<AnnualAccounts />);
        await screen.findByTestId("table-s.04.00-balance");
        fireEvent.click(screen.getByRole("button", { name: "Mentés" }));
        expect(
            await screen.findByText("Legfeljebb egy tizedes"),
        ).toBeInTheDocument();
    });

    it("uploads last year's filing and downloads the files", async () => {
        render(<AnnualAccounts />);
        await screen.findByTestId("table-s.04.00-balance");
        mocks.results.get = mocks.results.upload;
        const file = new File(["<xbrl/>"], "vorig.xbrl");
        fireEvent.change(screen.getByTestId("previous-file"), {
            target: { files: [file] },
        });
        await waitFor(() => expect(calls("upload")).toHaveLength(1));
        expect(calls("upload")[0].payload.input).toEqual({
            fiscal_year_id: "fy-2026",
            model: "m87-f",
            file_name: "vorig.xbrl",
            content: "<xbrl/>",
        });
        expect(
            await screen.findByText(/vorig\.xbrl/, {
                selector: "[data-testid=previous] p",
            }),
        ).toBeInTheDocument();

        fireEvent.click(
            screen.getByRole("button", { name: /XBRL-fájl letöltése/ }),
        );
        await waitFor(() => expect(mocks.saveBlob).toHaveBeenCalled());
        expect(calls("download")[0].payload).toEqual({
            path: "/api/annual_accounts/xbrl?fiscal_year_id=fy-2026",
        });
        expect(mocks.saveBlob.mock.calls[0][1]).toBe(
            "0123456749-2026-12-31-m87-f.xbrl",
        );
    });

    it("blocks the XBRL file while there are errors", async () => {
        mocks.results.get = ok(
            account({
                checks: [
                    {
                        code: "balance",
                        level: "error",
                        message: "Activa en passiva verschillen",
                    },
                ],
            }),
        );
        render(<AnnualAccounts />);
        await screen.findByTestId("table-s.04.00-balance");
        expect(
            screen.getByRole("button", { name: /XBRL-fájl letöltése/ }),
        ).toBeDisabled();
    });

    it("shows a readable title and hides the social balance without employees", async () => {
        render(<AnnualAccounts />);
        const balance = await screen.findByTestId("table-s.04.00-balance");
        expect(balance).toHaveTextContent("ACTIVA");
        expect(balance).not.toHaveTextContent("s.04.00");
        expect(screen.getByTestId("table-s.10.00-social")).toBeInTheDocument();
        fireEvent.click(screen.getByLabelText(/Nincs alkalmazott/));
        expect(screen.queryByTestId("table-s.10.00-social")).toBeNull();
    });

    it("shows another model before saving and keeps what is typed", async () => {
        render(<AnnualAccounts />);
        await screen.findByTestId("table-s.04.00-balance");
        fireEvent.change(screen.getByLabelText("1001 Voltijds"), {
            target: { value: "2" },
        });
        fireEvent.change(screen.getByLabelText("20/58 Vorig boekjaar"), {
            target: { value: "7" },
        });
        // The other model has no editable 20/58 of last year.
        const other = account({ model: "m81-f" });
        other.tables[0].rows[0].cells[1] = {
            ...other.tables[0].rows[0].cells[1],
            editable: false,
        };
        mocks.results.get = ok(other);
        fireEvent.change(screen.getByTestId("model"), {
            target: { value: "m81-f" },
        });
        await waitFor(() => expect(calls("get")).toHaveLength(2));
        expect(calls("get")[1].payload).toEqual({
            fiscal_year_id: "fy-2026",
            model: "m81-f",
        });
        await waitFor(() =>
            expect(screen.getByLabelText("1001 Voltijds")).toHaveValue("2"),
        );
        expect(
            screen.getByRole("button", {
                name: /Tavalyi XBRL-fájl feltöltése/,
            }),
        ).toBeDisabled();
        expect(
            screen.getByRole("button", { name: /XBRL-fájl letöltése/ }),
        ).toBeDisabled();

        mocks.results.save = {
            kind: "http_error",
            status: 422,
            body: {
                error: {
                    message: "Hibás mezők",
                    fields: { "current.9999": "Nem írható" },
                },
            },
        };
        fireEvent.click(screen.getByRole("button", { name: "Mentés" }));
        await waitFor(() => expect(calls("save")).toHaveLength(1));
        const input = calls("save")[0].payload.input;
        expect(input.model).toBe("m81-f");
        expect(input.current).toEqual({ "1001": "2" });
        expect(input.previous).toEqual({});
        await waitFor(() =>
            expect(mocks.toast).toHaveBeenCalledWith(
                expect.objectContaining({
                    title: expect.stringContaining("current.9999"),
                }),
            ),
        );
    });

    it("types last year's dates when last year is not known", async () => {
        mocks.results.get = ok(
            account({
                previous_dates_editable: true,
                previous_identical: false,
                previous_identical_chosen: null,
            }),
        );
        render(<AnnualAccounts />);
        await screen.findByTestId("table-s.04.00-balance");
        fireEvent.change(screen.getByLabelText("Az előző üzleti év kezdete"), {
            target: { value: "2025-01-01" },
        });
        fireEvent.change(screen.getByLabelText("Az előző üzleti év vége"), {
            target: { value: "2025-12-31" },
        });
        expect(
            screen.getByLabelText(/megegyeznek a közzétettekkel/),
        ).not.toBeChecked();
        fireEvent.click(screen.getByLabelText(/megegyeznek a közzétettekkel/));
        fireEvent.click(screen.getByRole("button", { name: "Mentés" }));
        await waitFor(() => expect(calls("save")).toHaveLength(1));
        expect(calls("save")[0].payload.input).toMatchObject({
            previous_start: "2025-01-01",
            previous_end: "2025-12-31",
            previous_identical: true,
        });
    });

    it("edits and saves the officers", async () => {
        render(<AnnualAccounts />);
        expect(await screen.findByTestId("company")).toHaveTextContent(
            "Kerkstraat 1, 9000 Gent, BE",
        );
        expect(screen.getAllByTestId("officer")).toHaveLength(1);
        fireEvent.change(await screen.findByLabelText("1001 Voltijds"), {
            target: { value: "3" },
        });
        fireEvent.click(
            screen.getByRole("button", { name: /Személy hozzáadása/ }),
        );
        fireEvent.change(screen.getByTestId("officer_1_kind"), {
            target: { value: "company" },
        });
        fireEvent.change(screen.getByLabelText("Cégnév"), {
            target: { value: "Beheer BV" },
        });
        fireEvent.click(
            screen.getByRole("button", { name: "Cégadatok mentése" }),
        );
        await waitFor(() => expect(calls("save_company")).toHaveLength(1));
        const input = calls("save_company")[0].payload.input;
        expect(input.legal_form).toBe("m610");
        expect(input.officers).toHaveLength(2);
        expect(input.officers[1]).toMatchObject({
            kind: "company",
            name: "Beheer BV",
            country: "BE",
        });
        // The annual account is read again with the new data, keeping
        // what is typed.
        await waitFor(() => expect(calls("get")).toHaveLength(2));
        await waitFor(() =>
            expect(screen.getByLabelText("1001 Voltijds")).toHaveValue("3"),
        );
    });
});
