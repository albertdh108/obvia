import * as path from "path";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import securityHeaders from "./security-headers.json";

/**
 * Whether the server this build is for has a Cargo feature of obvia-app
 * (ADR 0017): `OBVIA_FEATURES` lists them as `--features` takes them
 * (`be,be-intervat`); unset, or with `full`, it is the full build. A module
 * whose feature is missing leaves its screens and texts out of the build
 * (docs/build-profiles.md).
 */
function builtWith(feature: string): boolean {
    const features = process.env.OBVIA_FEATURES;
    if (features === undefined) return true;
    const list = features.split(",").map((name) => name.trim());
    return list.includes("full") || list.includes(feature);
}

// https://vite.dev/config/
export default defineConfig({
    plugins: [react(), tailwindcss()],
    define: {
        __OBVIA_PURCHASE_ORDERS__: JSON.stringify(builtWith("purchase-orders")),
    },
    resolve: {
        alias: {
            "@": path.resolve(import.meta.dirname, "./src"),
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
        },
    },
});
