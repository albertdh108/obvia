// The end-to-end suite (docs/ci.md, "E2E"): one fictional Belgian company
// from its registration to its first year-end closing, against a running
// backend (E2E_API_URL) and the built frontend (E2E_BASE_URL).
import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
    testDir: "tests",
    // One company, one story: the steps build on each other.
    workers: 1,
    fullyParallel: false,
    retries: 0,
    timeout: 60_000,
    globalTimeout: 10 * 60_000,
    expect: { timeout: 15_000 },
    forbidOnly: !!process.env.CI,
    reporter: process.env.CI
        ? [["list"], ["html", { open: "never" }]]
        : [["list"]],
    use: {
        baseURL: process.env.E2E_BASE_URL ?? "http://127.0.0.1:5183",
        locale: "en-GB",
        timezoneId: "Europe/Brussels",
        trace: "retain-on-failure",
        screenshot: "only-on-failure",
    },
    // The full Chromium in its new headless mode, not the headless shell:
    // only it shows PDFs in the browser's viewer, which the suite opens.
    projects: [
        {
            name: "chromium",
            use: { ...devices["Desktop Chrome"], channel: "chromium" },
        },
    ],
});
