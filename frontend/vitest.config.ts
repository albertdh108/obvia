import * as path from "path";
import { defineConfig } from "vitest/config";

export default defineConfig({
    // The tests see the full build (vite.config.ts, `OBVIA_FEATURES`).
    define: {
        __OBVIA_PURCHASE_ORDERS__: "true",
        __OBVIA_APPROVALS__: "true",
    },
    resolve: {
        alias: {
            "@": path.resolve(import.meta.dirname, "./src"),
        },
    },
    test: {
        environment: "happy-dom",
        globals: true,
        setupFiles: ["./src/i18n/test-setup.ts", "./src/test/setup.ts"],
    },
});
