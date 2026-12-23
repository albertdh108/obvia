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
import { downloadXml, payables, reconcile, register } from "./service";

function jsonResponse(status: number, body: unknown) {
    return new Response(JSON.stringify(body), {
        status,
        headers: { "Content-Type": "application/json" },
    });
}

function request(fetch: ReturnType<typeof vi.fn>) {
    return fetch.mock.calls[0] as unknown as [string, RequestInit];
}

describe("payments service", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("reads the payables with only the filters given", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: [] }));
        vi.stubGlobal("fetch", fetch);
        const result = await payables(
            { supplier_id: "s-1", due_until: null, all: true },
            "token",
        );
        expect(result).toMatchObject({ kind: "success", data: { data: [] } });
        expect(request(fetch)[0]).toBe(
            "/api/payments/payables?supplier_id=s-1&all=true",
        );
    });

    it("registers payments and returns their ids", async () => {
        const fetch = vi.fn(async () => jsonResponse(201, { data: ["p-1"] }));
        vi.stubGlobal("fetch", fetch);
        const result = await register(
            {
                documents: [{ target: "purchase_invoice", id: "b-1" }],
                journal_id: "j-1",
                payment_date: "2026-12-23",
                group: false,
                amount: "",
                communication: "",
                payment_method: "sepa_ct",
            },
            "token",
        );
        expect(result).toMatchObject({
            kind: "success",
            data: { data: ["p-1"] },
        });
        const [url, init] = request(fetch);
        expect(url).toBe("/api/payments/register");
        expect(JSON.parse(init.body as string)).toMatchObject({
            group: false,
            payment_method: "sepa_ct",
        });
    });

    it("sends the payments the bank did not execute", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(422, { error: { message: "x" } }),
        );
        vi.stubGlobal("fetch", fetch);
        await reconcile({ id: "b-1", line_id: "l-1", exclude: ["p-2"] }, "t");
        const [url, init] = request(fetch);
        expect(url).toBe("/api/batch_payments/reconcile");
        expect(JSON.parse(init.body as string)).toEqual({
            id: "b-1",
            line_id: "l-1",
            exclude: ["p-2"],
        });
    });

    it("downloads the SEPA file as a blob", async () => {
        const fetch = vi.fn(
            async () =>
                new Response("<Document/>", {
                    status: 200,
                    headers: { "Content-Type": "application/xml" },
                }),
        );
        vi.stubGlobal("fetch", fetch);
        const result = await downloadXml("b-1", "token");
        expect(result.kind).toBe("success");
        expect(request(fetch)[0]).toBe("/api/batch_payments/xml?uuid=b-1");
    });

    it("passes the message when there is no file yet", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(422, { error: { message: "Nog geen bestand" } }),
            ),
        );
        const result = await downloadXml("b-1", "token");
        expect(result).toMatchObject({
            kind: "http_error",
            status: 422,
            body: { error: { message: "Nog geen bestand" } },
        });
    });
});
