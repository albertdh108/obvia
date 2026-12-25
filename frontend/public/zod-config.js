// This file is part of the Obvia ERP. AGPL-3.0-or-later.
//
// Read by zod before any schema is built: no code generation, because the
// Content-Security-Policy forbids eval (`script-src 'self'`,
// docs/security.md, "Headers"); without it zod probes with `new Function`,
// which the browser reports as a violation on every page. A classic
// script in index.html, so it runs before the application's modules
// (a module import can be ordered after the chunk that builds the schemas).
globalThis.__zod_globalConfig = Object.assign(
    globalThis.__zod_globalConfig || {},
    {
        jitless: true,
    },
);
