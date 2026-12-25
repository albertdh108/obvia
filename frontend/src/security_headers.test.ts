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

import { describe, expect, it } from "vitest";

// The headers the image serves (httpd.conf) and the preview the E2E suite
// runs (vite.config.ts) are the same (docs/security.md, "Headers").
const files = import.meta.glob<string>(
    ["/httpd.conf", "/security-headers.json"],
    {
        query: "?raw",
        import: "default",
        eager: true,
    },
);

describe("security headers", () => {
    it("are set in httpd.conf as in security-headers.json", () => {
        const conf = files["/httpd.conf"];
        const headers = JSON.parse(files["/security-headers.json"]) as Record<
            string,
            string
        >;
        expect(Object.keys(headers)).toContain("Content-Security-Policy");
        for (const [name, value] of Object.entries(headers)) {
            expect(conf).toContain(`Header always set ${name} "${value}"`);
        }
    });

    it("forbid framing and inline scripts", () => {
        const headers = JSON.parse(files["/security-headers.json"]) as Record<
            string,
            string
        >;
        const csp = headers["Content-Security-Policy"];
        expect(csp).toContain("frame-ancestors 'none'");
        expect(csp).toContain("script-src 'self';");
        expect(csp).not.toContain("unsafe-eval");
    });

    it("let the browser show the PDFs the screens open (blob: URLs)", () => {
        const headers = JSON.parse(files["/security-headers.json"]) as Record<
            string,
            string
        >;
        const csp = headers["Content-Security-Policy"];
        expect(csp).toContain("object-src 'self' blob:");
        expect(csp).toContain("frame-src 'self' blob:");
    });
});
