import * as path from "path";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import securityHeaders from "./security-headers.json";

// https://vite.dev/config/
export default defineConfig({
    plugins: [react(), tailwindcss()],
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
