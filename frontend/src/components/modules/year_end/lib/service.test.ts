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
import { close, preview, simulate } from "./service";
import { allocationToApi, emptyAllocation } from "./allocation";

function jsonResponse(status: number, body: unknown) {
    return new Response(JSON.stringify(body), {
        status,
        headers: { "Content-Type": "application/json" },
    });
}

function request(fetch: ReturnType<typeof vi.fn>) {
    return fetch.mock.calls[0] as unknown as [string, RequestInit];
}

const previewData = {
    fiscal_year: {
        id: "fy-1",
        name: "2027",
        start_date: "2027-01-01",
        end_date: "2027-12-31",
        status: "open",
        updated_at: "v1",
    },
    next_fiscal_year: { id: "fy-2", name: "2028", start_date: "2028-01-01" },
    checks: [
        {
            code: "vat_returns_open",
            level: "warning",
            message: "Open",
            count: 1,
        },
    ],
    result_of_year: "1000.00",
    carried_forward: "0.00",
    result_to_allocate: "1000.00",
    accounts: {
        carried_forward: { id: "a14", code: "14", name: "Overgedragen" },
        dividend: null,
    },
};

describe("year-end service", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("reads the preview of a fiscal year", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(200, { data: previewData }),
        );
        vi.stubGlobal("fetch", fetch);
        expect(await preview("fy-1", "token")).toMatchObject({
            kind: "success",
        });
        expect(request(fetch)[0]).toBe(
            "/api/year_end/preview?fiscal_year_id=fy-1",
        );
    });

    it("simulates with the allocation as text", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(200, {
                data: {
                    carry_forward: "1000.00",
                    allocation_lines: [],
                    opening_lines: [
                        {
                            account_code: "400",
                            account_name: "Klanten",
                            contact_name: "Klant nv",
                            debit: "121.00",
                            credit: "0.00",
                        },
                    ],
                    errors: [],
                    field_errors: {},
                },
            }),
        );
        vi.stubGlobal("fetch", fetch);
        const allocation = allocationToApi({
            ...emptyAllocation(),
            dividend: "10",
        });
        expect(await simulate("fy-1", allocation, "token")).toMatchObject({
            kind: "success",
        });
        const [url, init] = request(fetch);
        expect(url).toBe("/api/year_end/simulate");
        expect(JSON.parse(String(init.body))).toMatchObject({
            fiscal_year_id: "fy-1",
            allocation: { dividend: "10.00", legal_reserve: "0.00" },
        });
    });

    it("closes with the version and the result of the preview", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(200, {
                data: {
                    fiscal_year: previewData.fiscal_year,
                    allocation_entry_id: "e-1",
                    opening_entry_id: "e-2",
                },
            }),
        );
        vi.stubGlobal("fetch", fetch);
        const result = await close(
            "fy-1",
            "v1",
            "1862.50",
            allocationToApi(emptyAllocation()),
            "token",
        );
        expect(result).toMatchObject({ kind: "success" });
        const [url, init] = request(fetch);
        expect(url).toBe("/api/year_end/close");
        expect(init.method).toBe("POST");
        expect(JSON.parse(String(init.body))).toMatchObject({
            fiscal_year_id: "fy-1",
            updated_at: "v1",
            result_to_allocate: "1862.50",
        });
    });
});
