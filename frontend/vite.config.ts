import * as path from "path";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import securityHeaders from "./security-headers.json";

/**
 * Whether the server this build is for has a Cargo feature of obvia-app
 * (ADR 0017): `OBVIA_FEATURES` lists them as `--features` takes them
 * (`be,be-intervat`); unset, empty or with `full`, it is the full build. A module
 * whose feature is missing leaves its screens and texts out of the build
 * (docs/build-profiles.md).
 */
function builtWith(feature: string): boolean {
    const features = process.env.OBVIA_FEATURES;
    // Unset or empty: the full build, as for an unset Docker build argument.
    // The core alone is not a profile of the screens.
    if (!features?.trim()) return true;
    const list = features.split(",").map((name) => name.trim());
    return list.includes("full") || list.includes(feature);
}

/** The folders of the modules this build leaves out. */
const LEFT_OUT = [
    ...(builtWith("purchase-orders")
        ? []
        : ["/src/components/modules/purchase_orders/"]),
    ...(builtWith("currency") ? [] : ["/src/components/modules/currency/"]),
];

// https://vite.dev/config/
export default defineConfig({
    plugins: [react(), tailwindcss()],
    define: {
        __OBVIA_PURCHASE_ORDERS__: JSON.stringify(builtWith("purchase-orders")),
        __OBVIA_CURRENCY__: JSON.stringify(builtWith("currency")),
    },
    resolve: {
        alias: {
            "@": path.resolve(import.meta.dirname, "./src"),
        },
    },
    build: {
        rollupOptions: {
            treeshake: {
                // Without purchase orders or currencies, their files count
                // as free of side effects (their API thunks and schemas
                // only build values), so a static import whose use is
                // behind the flag (the dashboard, the purchase invoice, the
                // currency fields of a document) leaves them out too.
                moduleSideEffects: (id: string) =>
                    LEFT_OUT.every((dir) => !id.includes(dir)),
            },
        },
    },
    // The headers of httpd.conf (docs/security.md), so the E2E suite runs
    // the build under the same Content-Security-Policy.
    preview: {
        headers: securityHeaders,
    },
    server: {
        proxy: {
            "/api": {
                // The E2E suite runs the backend on another port.
                target: process.env.OBVIA_API_URL ?? "http://localhost:3000",
                changeOrigin: true,
            },
            // The MCP server (docs/mcp.md), for MCP clients on this machine.
            "/mcp": {
                target: process.env.OBVIA_API_URL ?? "http://localhost:3000",
                changeOrigin: true,
            },
        },
    },
});
