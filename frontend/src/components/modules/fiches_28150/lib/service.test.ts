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
    downloadJsonl,
    getBeneficiary,
    jsonlPath,
    report,
    saveBeneficiary,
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

const reportData = {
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
        {
            customer_id: "c-1",
            name: "Jan Peeters",
            kind: "person",
            identification: "**.**.**-***.28",
            box_2060: "0.00",
            box_2061: "600.00",
            box_2062: "0.00",
            box_2063: "0.00",
            total: "600.00",
            excluded: "0.00",
            status: "fiche",
            sequence: 1,
            problems: [],
            warnings: [],
        },
    ],
    problems: [],
    fiche_count: 1,
    can_download: true,
};

describe("fiches 281.50 service", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("reads and saves the data of a supplier", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(200, {
                data: { customer_id: "c-1", is_beneficiary: false },
            }),
        );
        vi.stubGlobal("fetch", fetch);
        expect(await getBeneficiary("c-1", false, "token")).toMatchObject({
            kind: "success",
        });
        expect(request(fetch)[0]).toBe(
            "/api/fiches_28150/beneficiary?customer_id=c-1",
        );
        fetch.mockClear();
        await getBeneficiary("c-1", true, "token");
        expect(request(fetch)[0]).toBe(
            "/api/fiches_28150/beneficiary?customer_id=c-1&full=true",
        );

        fetch.mockClear();
        const input = {
            customer_id: "c-1",
            is_beneficiary: true,
            first_name: "Jan",
            last_name: "Peeters",
            national_number: "85.07.30-033.28",
            birth_date: "",
            birth_place: "",
            profession: "",
        };
        await saveBeneficiary(input, "token");
        const [url, init] = request(fetch);
        expect(url).toBe("/api/fiches_28150/beneficiary");
        expect(init.method).toBe("PUT");
        expect(JSON.parse(String(init.body))).toEqual(input);
    });

    it("keeps the field errors of a refused save", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(422, {
                    error: {
                        message: "Hibás mezők",
                        fields: { national_number: "Érvénytelen" },
                    },
                }),
            ),
        );
        const result = await saveBeneficiary(
            {
                customer_id: "c-1",
                is_beneficiary: true,
                first_name: "",
                last_name: "",
                national_number: "1",
                birth_date: "",
                birth_place: "",
                profession: "",
            },
            "token",
        );
        expect(result).toMatchObject({
            kind: "http_error",
            body: { error: { fields: { national_number: "Érvénytelen" } } },
        });
    });

    it("reads the report of a year", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(200, { data: reportData }),
        );
        vi.stubGlobal("fetch", fetch);
        const result = await report("2026", "token");
        expect(result).toMatchObject({
            kind: "success",
            data: { data: { rows: [{ total: "600.00" }] } },
        });
        expect(request(fetch)[0]).toBe("/api/fiches_28150/report?year=2026");
    });

    it("downloads the file with the contact person", async () => {
        expect(jsonlPath("2026", "eva@example.com", "+32 470")).toBe(
            "/api/fiches_28150/jsonl?year=2026&email=eva%40example.com&phone=%2B32%20470",
        );
        const fetch = vi.fn(
            async () => new Response('{"k":"contact"}\n', { status: 200 }),
        );
        vi.stubGlobal("fetch", fetch);
        const ok = await downloadJsonl(
            "/api/fiches_28150/jsonl?year=2026",
            "t",
        );
        expect(ok.kind).toBe("success");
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
                        fields: { email: "Hiányzik" },
                    },
                }),
            ),
        );
        expect(
            await downloadJsonl("/api/fiches_28150/jsonl?year=2026", "t"),
        ).toMatchObject({
            kind: "http_error",
            status: 422,
            body: { error: { fields: { email: "Hiányzik" } } },
        });
    });
});
