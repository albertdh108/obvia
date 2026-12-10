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
import { get, importCsv, post, remove, save } from "./service";

function jsonResponse(status: number, body: unknown) {
    return new Response(JSON.stringify(body), {
        status,
        headers: { "Content-Type": "application/json" },
    });
}

function request(fetch: ReturnType<typeof vi.fn>) {
    return fetch.mock.calls[0] as unknown as [string, RequestInit];
}

const balance = {
    id: "ob-1",
    status: "draft",
    entry_id: null,
    allowed: true,
    reason: null,
    lines: [],
    total_debit: "0.00",
    total_credit: "0.00",
    updated_at: "v1",
};

describe("opening balance service", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("reads, saves, posts and deletes per fiscal year", async () => {
        let fetch = vi.fn(async () => jsonResponse(200, { data: balance }));
        vi.stubGlobal("fetch", fetch);
        expect(await get("fy-1", "token")).toMatchObject({ kind: "success" });
        expect(request(fetch)[0]).toBe(
            "/api/opening_balances/get?fiscal_year_id=fy-1",
        );

        fetch = vi.fn(async () => jsonResponse(200, { data: balance }));
        vi.stubGlobal("fetch", fetch);
        await save("fy-1", "v1", [], "token");
        let [url, init] = request(fetch);
        expect(url).toBe("/api/opening_balances/save");
        expect(init.method).toBe("PUT");
        expect(JSON.parse(String(init.body))).toEqual({
            fiscal_year_id: "fy-1",
            updated_at: "v1",
            lines: [],
        });

        fetch = vi.fn(async () =>
            jsonResponse(200, { data: { ...balance, status: "posted" } }),
        );
        vi.stubGlobal("fetch", fetch);
        expect(await post("fy-1", "v1", "token")).toMatchObject({
            kind: "success",
        });
        [url, init] = request(fetch);
        expect(url).toBe("/api/opening_balances/post");
        expect(JSON.parse(String(init.body))).toEqual({
            fiscal_year_id: "fy-1",
            updated_at: "v1",
        });

        fetch = vi.fn(async () => jsonResponse(200, { data: null }));
        vi.stubGlobal("fetch", fetch);
        await remove("fy-1", "token");
        [url, init] = request(fetch);
        expect(url).toBe("/api/opening_balances/delete?fiscal_year_id=fy-1");
        expect(init.method).toBe("DELETE");
    });

    it("gives the field errors of a line when saving is refused", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(422, {
                    error: {
                        message: "Hibás adatok",
                        fields: { lines: { "0": { account_code: "Nincs" } } },
                    },
                }),
            ),
        );
        const result = await save("fy-1", "", [], "token");
        expect(result).toMatchObject({
            kind: "http_error",
            body: {
                error: {
                    fields: { lines: { "0": { account_code: "Nincs" } } },
                },
            },
        });
    });

    it("uploads the CSV file and returns the lines and errors", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(200, {
                data: {
                    lines: [
                        {
                            account_code: "400",
                            contact_id: "c-1",
                            contact_name: "Klant nv",
                            debit: "121.00",
                            credit: "0.00",
                            document_number: "F1",
                        },
                    ],
                    errors: [{ line: 3, message: "Onbekende rekening" }],
                },
            }),
        );
        vi.stubGlobal("fetch", fetch);
        const file = new File(["400;Klant nv;121;0;F1"], "open.csv", {
            type: "text/csv",
        });
        const result = await importCsv("fy-1", file, "token");
        expect(result).toMatchObject({
            kind: "success",
            data: { data: { errors: [{ line: 3 }] } },
        });
        const [url, init] = request(fetch);
        expect(url).toBe("/api/opening_balances/import");
        const body = init.body as FormData;
        expect(body.get("fiscal_year_id")).toBe("fy-1");
        expect((body.get("file") as File).name).toBe("open.csv");
        expect(new Headers(init.headers).get("Authorization")).toBe(
            "Bearer token",
        );
    });

    it("returns the error message when the import is refused", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(422, { error: { message: "Leeg bestand" } }),
            ),
        );
        const result = await importCsv(
            "fy-1",
            new File([""], "empty.csv"),
            "token",
        );
        expect(result).toMatchObject({
            kind: "http_error",
            status: 422,
            body: { error: { message: "Leeg bestand" } },
        });
    });
});
