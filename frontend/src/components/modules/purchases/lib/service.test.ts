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
import { getAttachment, save, uploadAttachment } from "./service";

function jsonResponse(status: number, body: unknown) {
    return new Response(JSON.stringify(body), {
        status,
        headers: { "Content-Type": "application/json" },
    });
}

describe("purchase invoice service", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("creates a draft with the reverse charge flag as text", async () => {
        const fetch = vi.fn(async () =>
            jsonResponse(201, { data: { id: "p-1", updated_at: "v1" } }),
        );
        vi.stubGlobal("fetch", fetch);
        const result = await save(
            {
                id: null,
                supplier_id: "sup-1",
                supplier_number: "F-123",
                invoice_date: "2027-03-01",
                due_date: "2027-03-31",
                reverse_charge: true,
                notes: "",
                lines: [],
            },
            "token",
        );
        expect(result.kind).toBe("success");
        const [url, init] = fetch.mock.calls[0] as unknown as [
            string,
            RequestInit,
        ];
        expect(url).toBe("/api/purchase_invoices/create");
        expect(init.method).toBe("POST");
        expect(JSON.parse(String(init.body))).toMatchObject({
            reverse_charge: "true",
            supplier_number: "F-123",
        });
    });

    it("uploads a file as multipart with the invoice id", async () => {
        const fetch = vi.fn(async () => jsonResponse(201, { data: {} }));
        vi.stubGlobal("fetch", fetch);
        const file = new File(["%PDF"], "factuur.pdf", {
            type: "application/pdf",
        });
        const result = await uploadAttachment("p-1", file, "token");
        expect(result.kind).toBe("success");
        const [url, init] = fetch.mock.calls[0] as unknown as [
            string,
            RequestInit,
        ];
        expect(url).toBe("/api/purchase_invoices/attachments/upload");
        const body = init.body as FormData;
        expect(body.get("purchase_invoice_id")).toBe("p-1");
        expect((body.get("file") as File).name).toBe("factuur.pdf");
        expect(init.headers).toMatchObject({ Authorization: "Bearer token" });
    });

    it("passes the server's message when an upload is refused", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () =>
                jsonResponse(422, { error: { message: "Te groot" } }),
            ),
        );
        const result = await uploadAttachment(
            "p-1",
            new File(["x"], "a.png"),
            "token",
        );
        expect(result).toMatchObject({
            kind: "http_error",
            status: 422,
            body: { error: { message: "Te groot" } },
        });
    });

    it("downloads an image attachment as it was stored", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(
                async () =>
                    new Response(new Uint8Array([1, 2, 3]), {
                        status: 200,
                        headers: { "Content-Type": "image/png" },
                    }),
            ),
        );
        const result = await getAttachment("att-1", "token");
        expect(result.kind).toBe("success");
        if (result.kind === "success") {
            expect(result.data.size).toBe(3);
            expect(result.data.type).toBe("image/png");
        }
    });
});
