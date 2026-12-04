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
import { downloadXml, send, status, verifyCustomer } from "./service";
import { finalizeDocument } from "@/components/modules/sales/lib/service";

function jsonResponse(status: number, body: unknown) {
    return new Response(JSON.stringify(body), {
        status,
        headers: { "Content-Type": "application/json" },
    });
}

function request(fetch: ReturnType<typeof vi.fn>) {
    return fetch.mock.calls[0] as unknown as [string, RequestInit];
}

describe("peppol service", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("reads the provider, the mode and the registration", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(200, {
                    data: {
                        enabled: true,
                        provider: "Recommand",
                        playground: true,
                        company_registered: false,
                        own_peppol_id: "0208:0876543270",
                        verification_url: null,
                    },
                }),
            ),
        );
        const result = await status("token");
        expect(result).toMatchObject({
            kind: "success",
            data: { data: { provider: "Recommand", playground: true } },
        });
    });

    it("sends an invoice by its id", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: {} }));
        vi.stubGlobal("fetch", fetch);
        await send("inv-1", "token");
        const [url, init] = request(fetch);
        expect(url).toBe("/api/peppol/send");
        expect(JSON.parse(init.body as string)).toEqual({
            invoice_id: "inv-1",
        });
    });

    it("checks a customer and reads the answer", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(200, {
                    data: {
                        on_peppol: true,
                        peppol_id: "0208:0876543270",
                        peppol_checked_at: "2027-01-02T10:00:00Z",
                    },
                }),
            ),
        );
        const result = await verifyCustomer("cust-1", "token");
        expect(result).toMatchObject({
            kind: "success",
            data: { data: { on_peppol: true } },
        });
    });

    it("downloads the UBL as a file", async () => {
        const fetch = vi.fn(
            async () =>
                new Response("<Invoice/>", {
                    status: 200,
                    headers: { "Content-Type": "application/xml" },
                }),
        );
        vi.stubGlobal("fetch", fetch);
        const result = await downloadXml("pd-1", "token");
        expect(result.kind).toBe("success");
        expect(request(fetch)[0]).toBe("/api/peppol/xml?id=pd-1");
    });

    it("sends the Peppol choice as text when making an invoice final", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: {} }));
        vi.stubGlobal("fetch", fetch);
        await finalizeDocument(
            "invoice",
            "inv-1",
            "v1",
            "token",
            undefined,
            true,
        );
        expect(JSON.parse(request(fetch)[1].body as string)).toEqual({
            id: "inv-1",
            updated_at: "v1",
            send_peppol: "true",
        });
    });

    it("sends no Peppol choice for a quote", async () => {
        const fetch = vi.fn(async () => jsonResponse(200, { data: {} }));
        vi.stubGlobal("fetch", fetch);
        await finalizeDocument("quote", "q-1", "v1", "token", undefined, true);
        expect(JSON.parse(request(fetch)[1].body as string)).toEqual({
            id: "q-1",
            updated_at: "v1",
        });
    });
});
