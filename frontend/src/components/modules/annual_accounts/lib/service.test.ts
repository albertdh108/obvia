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

import { afterEach, describe, expect, it, vi } from "vitest";
import {
    downloadFile,
    filePath,
    getAccount,
    getCompany,
    removePreviousFiling,
    saveAccount,
    saveCompany,
    uploadPreviousFiling,
} from "./service";

function jsonResponse(status: number, body: unknown) {
    return new Response(JSON.stringify(body), {
        status,
        headers: { "Content-Type": "application/json" },
    });
}

function request(fetch: ReturnType<typeof vi.fn>) {
    return fetch.mock.calls[0] as unknown as [string, RequestInit];
}

const year = {
    id: "fy-1",
    name: "2026",
    start_date: "2026-01-01",
    end_date: "2026-12-31",
    status: "closed",
};

const accountData = {
    fiscal_year: year,
    saved: true,
    provisional: false,
    model: "m87-f",
    meeting_date: "2027-06-10",
    no_employees: true,
    previous_source: "none",
    previous_year: null,
    previous_filing_name: null,
    company: { name: "Voorbeeld BV", enterprise_number: "0123456749" },
    officers: [],
    tables: [
        {
            section: "s.04.00",
            id: "t1",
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
                        {
                            column: "c1",
                            code: "20/58",
                            period: "current",
                            kind: "amount",
                            value: "51170.00",
                            source: "books",
                            editable: false,
                        },
                        {
                            column: "c2",
                            code: "20/58",
                            period: "previous",
                            kind: "amount",
                            value: null,
                            source: "none",
                            editable: true,
                        },
                    ],
                },
            ],
        },
    ],
    checks: [],
    unmapped: [],
    taxonomy: "26.0.15",
    updated_at: null,
};

const companyData = {
    company: { name: "Voorbeeld BV", legal_form: "m610" },
    officers: [],
    legal_forms: [{ code: "m610", label: { nl: "BV" } }],
    courts: [],
    functions: [],
};

describe("annual accounts service", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("reads and saves the company data", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(200, { data: companyData }),
        );
        vi.stubGlobal("fetch", fetch);
        expect(await getCompany("t")).toMatchObject({ kind: "success" });
        expect(request(fetch)[0]).toBe("/api/annual_accounts/company");

        fetch.mockClear();
        const input = {
            legal_form: "m610",
            court: "m09",
            last_deed_date: "",
            officers: [],
        };
        await saveCompany(input, "t");
        const [url, init] = request(fetch);
        expect(url).toBe("/api/annual_accounts/company");
        expect(init.method).toBe("PUT");
        expect(JSON.parse(String(init.body))).toEqual(input);
    });

    it("keeps the field errors of an officer", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(422, {
                    error: {
                        message: "Hibás mezők",
                        fields: { "officers.0.name": "Kötelező" },
                    },
                }),
            ),
        );
        expect(
            await saveCompany(
                { legal_form: "", court: "", last_deed_date: "", officers: [] },
                "t",
            ),
        ).toMatchObject({
            kind: "http_error",
            body: { error: { fields: { "officers.0.name": "Kötelező" } } },
        });
    });

    it("reads, saves and uploads the annual account of a year", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(200, { data: accountData }),
        );
        vi.stubGlobal("fetch", fetch);
        expect(await getAccount("fy-1", undefined, "t")).toMatchObject({
            kind: "success",
            data: { data: { tables: [{ rows: [{ code: "20/58" }] }] } },
        });
        expect(request(fetch)[0]).toBe(
            "/api/annual_accounts/get?fiscal_year_id=fy-1",
        );
        fetch.mockClear();
        await getAccount("fy-1", "m01-f", "t");
        expect(request(fetch)[0]).toBe(
            "/api/annual_accounts/get?fiscal_year_id=fy-1&model=m01-f",
        );

        fetch.mockClear();
        const input = {
            fiscal_year_id: "fy-1",
            model: "m81-f",
            meeting_date: "2027-06-10",
            no_employees: true,
            current: { "9087": "1,5" },
            previous: {},
            previous_start: "",
            previous_end: "",
            previous_identical: null,
        };
        await saveAccount(input, "t");
        expect(request(fetch)[0]).toBe("/api/annual_accounts/save");
        expect(request(fetch)[1].method).toBe("PUT");
        expect(JSON.parse(String(request(fetch)[1].body))).toEqual(input);

        fetch.mockClear();
        await uploadPreviousFiling(
            {
                fiscal_year_id: "fy-1",
                model: "m87-f",
                file_name: "vorig.xbrl",
                content: "<xbrl/>",
            },
            "t",
        );
        expect(request(fetch)[0]).toBe("/api/annual_accounts/previous_filing");
        expect(request(fetch)[1].method).toBe("POST");

        fetch.mockClear();
        await removePreviousFiling("fy-1", "t");
        expect(request(fetch)[0]).toBe(
            "/api/annual_accounts/previous_filing?fiscal_year_id=fy-1",
        );
        expect(request(fetch)[1].method).toBe("DELETE");
    });

    it("downloads the PDF and the XBRL file", async () => {
        expect(filePath("xbrl", "fy 1")).toBe(
            "/api/annual_accounts/xbrl?fiscal_year_id=fy%201",
        );
        const fetch = vi.fn(async () => new Response("<xbrl/>"));
        vi.stubGlobal("fetch", fetch);
        expect((await downloadFile(filePath("pdf", "fy-1"), "t")).kind).toBe(
            "success",
        );
        expect(
            (request(fetch)[1].headers as Record<string, string>)[
                "Authorization"
            ],
        ).toBe("Bearer t");

        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(422, {
                    error: {
                        message: "Hibás mezők",
                        fields: { fiscal_year_id: "Hibás azonosító" },
                    },
                }),
            ),
        );
        expect(await downloadFile(filePath("pdf", "x"), "t")).toMatchObject({
            kind: "http_error",
            status: 422,
        });
    });
});
