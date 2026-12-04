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
    acceptSuggestion,
    allocate,
    importCoda,
    openDocuments,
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

describe("bank statement service", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("uploads a CODA file as multipart and returns the statement ids", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(201, { data: ["st-1", "st-2"] }),
        );
        vi.stubGlobal("fetch", fetch);
        const file = new File(["0000..."], "uittreksel.cod");
        const result = await importCoda(file, "token");
        expect(result).toMatchObject({
            kind: "success",
            data: ["st-1", "st-2"],
        });
        const [url, init] = request(fetch);
        expect(url).toBe("/api/bank_statements/import");
        expect(((init.body as FormData).get("file") as File).name).toBe(
            "uittreksel.cod",
        );
        expect(init.headers).toMatchObject({ Authorization: "Bearer token" });
    });

    it("also reads the ids as { ids }", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () => jsonResponse(201, { data: { ids: ["st-1"] } })),
        );
        const result = await importCoda(new File(["x"], "a.cod"), "token");
        expect(result).toMatchObject({ kind: "success", data: ["st-1"] });
    });

    it("passes the server's message when a file is refused", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(422, {
                    error: { message: "Dit uittreksel is al ingelezen" },
                }),
            ),
        );
        const result = await importCoda(new File(["x"], "a.cod"), "token");
        expect(result).toMatchObject({
            kind: "http_error",
            status: 422,
            body: { error: { message: "Dit uittreksel is al ingelezen" } },
        });
    });

    it("shows the file error of a refused import as the message", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(422, {
                    error: {
                        message: "Controleer de velden",
                        fields: {
                            file: "Geen bankdagboek voor BE21001234567803",
                        },
                    },
                }),
            ),
        );
        const result = await importCoda(new File(["x"], "a.cod"), "token");
        expect(result).toMatchObject({
            kind: "http_error",
            status: 422,
            body: {
                error: { message: "Geen bankdagboek voor BE21001234567803" },
            },
        });
    });

    it("sends an allocation with every field as text", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: {} }));
        vi.stubGlobal("fetch", fetch);
        await allocate(
            {
                line_id: "l-1",
                target: "account",
                target_id: "acc-6570",
                amount: "-2.50",
                customer_id: "",
            },
            "token",
        );
        const [url, init] = request(fetch);
        expect(url).toBe("/api/bank_statements/lines/allocate");
        expect(JSON.parse(String(init.body))).toEqual({
            line_id: "l-1",
            target: "account",
            target_id: "acc-6570",
            amount: "-2.50",
            customer_id: "",
        });
    });

    it("sends the suggestion with its index as text", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: {} }));
        vi.stubGlobal("fetch", fetch);
        await acceptSuggestion(
            "l-1",
            0,
            {
                target: "invoice",
                target_id: "inv-1",
                amount: "121.00",
                label: null,
            },
            "token",
        );
        expect(JSON.parse(String(request(fetch)[1].body))).toEqual({
            line_id: "l-1",
            index: "0",
            target: "invoice",
            target_id: "inv-1",
            amount: "121.00",
        });
    });

    it("asks the open documents of one direction", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: [] }));
        vi.stubGlobal("fetch", fetch);
        await openDocuments("out", "", "F-12", "token");
        expect(request(fetch)[0]).toBe(
            "/api/bank_statements/open_documents?direction=out&customer_id=&q=F-12",
        );
    });
});
