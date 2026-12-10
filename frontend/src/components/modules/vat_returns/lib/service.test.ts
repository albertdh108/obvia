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
    clientListing,
    close,
    create,
    downloadFile,
    intraListing,
    lines,
    list,
    update,
    withoutGrids,
    xmlPath,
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

const vatReturn = {
    id: "vr-1",
    period_start: "2027-01-01",
    period_end: "2027-03-31",
    status: "draft",
    grids: { "03": "1000.00" },
    manual_grids: {},
    total_due: "210.00",
    total_refund: null,
    updated_at: "v1",
};

describe("vat returns service", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("reads the list with and without paging", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () => jsonResponse(200, { data: [vatReturn] })),
        );
        expect(await list(null, "token")).toMatchObject({ kind: "success" });
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(200, {
                    data: [vatReturn],
                    meta: { page: 1, limit: 10, total: 1 },
                }),
            ),
        );
        expect(await list(null, "token")).toMatchObject({ kind: "success" });
    });

    it("creates the next open period with an empty start", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: vatReturn }));
        vi.stubGlobal("fetch", fetch);
        await create("", "token");
        const [url, init] = request(fetch);
        expect(url).toBe("/api/vat_returns/create");
        expect(JSON.parse(init.body as string)).toEqual({ period_start: "" });
    });

    it("sends the manual grids as text", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: vatReturn }));
        vi.stubGlobal("fetch", fetch);
        await update(
            {
                id: "vr-1",
                updated_at: "v1",
                grid_61: "12.50",
                grid_62: "",
                grid_91: "",
            },
            "token",
        );
        const [url, init] = request(fetch);
        expect(url).toBe("/api/vat_returns/update");
        expect(init.method).toBe("PUT");
        expect(JSON.parse(init.body as string)).toEqual({
            id: "vr-1",
            updated_at: "v1",
            grid_61: "12.50",
            grid_62: "",
            grid_91: "",
            manual_grids: { "61": "12.50", "62": "", "91": "" },
        });
    });

    it("closes with the version", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: {} }));
        vi.stubGlobal("fetch", fetch);
        await close("vr-1", "v1", "token");
        const [url, init] = request(fetch);
        expect(url).toBe("/api/vat_returns/close");
        expect(JSON.parse(init.body as string)).toEqual({
            id: "vr-1",
            updated_at: "v1",
        });
    });

    it("shows the message of a locked period", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(422, {
                    error: { message: "De periode is afgesloten." },
                }),
            ),
        );
        expect(await close("vr-1", "v1", "token")).toMatchObject({
            kind: "http_error",
            status: 422,
            body: { error: { message: "De periode is afgesloten." } },
        });
    });

    it("asks the lines of one grid", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: [] }));
        vi.stubGlobal("fetch", fetch);
        await lines("vr-1", "03", "token");
        expect(request(fetch)[0]).toBe(
            "/api/vat_returns/lines?id=vr-1&grid=03",
        );
    });

    it("asks the documents without grids", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: [] }));
        vi.stubGlobal("fetch", fetch);
        await withoutGrids("vr-1", "token");
        expect(request(fetch)[0]).toBe(
            "/api/vat_returns/without_grids?id=vr-1",
        );
    });

    it("asks the listings", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: [] }));
        vi.stubGlobal("fetch", fetch);
        await clientListing("2026", "token");
        await intraListing("2027-01-01", "2027-03-31", "token");
        expect(fetch.mock.calls.map((call) => (call as unknown[])[0])).toEqual([
            "/api/vat_listings/clients?year=2026",
            "/api/vat_listings/intra?period_start=2027-01-01&period_end=2027-03-31",
        ]);
    });

    it("downloads the XML files", async () => {
        const fetch = vi.fn(
            async () =>
                new Response("<VATConsignment/>", {
                    status: 200,
                    headers: { "Content-Type": "application/xml" },
                }),
        );
        vi.stubGlobal("fetch", fetch);
        const result = await downloadFile(xmlPath.vatReturn("vr-1"), "token");
        expect(result.kind).toBe("success");
        expect(request(fetch)[0]).toBe("/api/vat_returns/xml?id=vr-1");
        expect(xmlPath.clients("2026")).toBe(
            "/api/vat_listings/clients_xml?year=2026",
        );
        expect(xmlPath.intra("2027-01-01", "2027-03-31")).toBe(
            "/api/vat_listings/intra_xml?period_start=2027-01-01&period_end=2027-03-31",
        );
    });

    it("keeps the message when a download is refused", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(409, { error: { message: "Nog niet klaar." } }),
            ),
        );
        expect(await downloadFile("/x", "token")).toMatchObject({
            kind: "http_error",
            body: { error: { message: "Nog niet klaar." } },
        });
    });
});
