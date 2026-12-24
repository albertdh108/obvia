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

import appSource from "@/App.tsx?raw";
import { describe, expect, it } from "vitest";
import type { AccessView } from "@/components/modules/access/lib/use_access";
import {
    pagePermission,
    permissionKey,
} from "@/components/modules/access/lib/permissions";
import type { CompanyPack } from "@/components/modules/countries/lib/schemas";
import {
    APPS,
    appById,
    appOfPath,
    isItemActive,
    menuEntries,
    visibleAppItems,
    visibleApps,
} from "./apps";

/** The paths of `App.tsx`, read from its source. */
function appPaths(): string[] {
    const crud = [...appSource.matchAll(/crudRoutes\(\s*"([^"]+)"/g)].flatMap(
        (m) => [
            `/${m[1]}/lista`,
            `/${m[1]}/letrehozas`,
            `/${m[1]}/modositas/:id`,
            `/${m[1]}/reszletek/:id`,
        ],
    );
    const plain = [...appSource.matchAll(/path: "([^"]+)"/g)].map((m) => m[1]);
    return [...crud, ...plain];
}

/** Pages outside every app: public pages, the start page, own account. */
const WITHOUT_APP = new Set([
    "/",
    "/bejelentkezes",
    "/regisztracio",
    "/email_megerosites/:id",
    "/elfelejtett_jelszo",
    "/elfelejtett_jelszo/:id",
    "/meghivas",
    "/vezerlopult",
    "/felhasznalo/beallitasok",
]);

function access(permissions: string[]): AccessView {
    return {
        status: "ready",
        data: null,
        can: (permission) => permissions.includes(permissionKey(permission)),
    };
}

const BE_PACK: CompanyPack = {
    country: "BE",
    pack: "BE",
    reports: ["vat_returns", "vat_listings", "fiches_28150", "annual_accounts"],
    vat_return_due_days: 20,
    bank_formats: [],
    chart_templates: [],
};

function context(
    permissions: string[],
    {
        company = true,
        pack = BE_PACK,
    }: { company?: boolean; pack?: CompanyPack | null } = {},
) {
    return {
        isLoggedIn: true,
        hasActiveDatabase: company,
        companyPack: pack,
        access: access(permissions),
    };
}

describe("the apps", () => {
    it("put every page of the app in an app, or in the short list without", () => {
        const paths = appPaths();
        expect(paths.length).toBeGreaterThan(80);
        for (const path of paths) {
            if (WITHOUT_APP.has(path)) {
                expect(appOfPath(path), path).toBeNull();
            } else {
                expect(appOfPath(path), path).not.toBeNull();
            }
        }
    });

    it("open a record or a new one in the app of its list", () => {
        const paths = appPaths();
        for (const path of paths) {
            const record =
                /^\/([^/]+)\/(letrehozas|modositas|reszletek|zaras|nyitomerleg)/.exec(
                    path,
                );
            if (record === null) continue;
            const list = `/${record[1]}/lista`;
            expect(appOfPath(path), path).toBe(appOfPath(list));
        }
        expect(appOfPath("/munkalap/:referenceId/feladat/letrehozas")).toBe(
            "work",
        );
        expect(appOfPath("/raktarkeszlet-mozgas/lista/7")).toBe("inventory");
        expect(appOfPath("/uzleti-ev/zaras/1")).toBe("accounting");
        expect(appOfPath("/rendeles/reszletek/1")).toBe("sales");
        expect(appOfPath("/szamlazando-rendeles")).toBe("sales");
        expect(appOfPath("/szallitolevel/reszletek/1")).toBe("inventory");
        expect(appOfPath("/fokonyvi-karton")).toBe("reports");
        expect(appOfPath("/keszletertekeles")).toBe("inventory");
        expect(appOfPath("/keszletertekeles/beallitasok")).toBe("inventory");
        expect(appOfPath("/beszerzesi-mellekkoltseg/reszletek/1")).toBe(
            "inventory",
        );
        expect(appOfPath("/targyi-eszkoz/reszletek/1")).toBe("accounting");
        expect(appOfPath("/eszkozmodell/lista")).toBe("accounting");
        expect(appOfPath("/targyi-eszkoz-nyilvantartas")).toBe("reports");
        expect(appOfPath("/vevo/letrehozas", "?role=supplier")).toBe(
            "contacts",
        );
    });

    it("give every menu item a page of the app and a permission", () => {
        const paths = new Set(appPaths());
        for (const app of APPS) {
            expect(app.items.length, app.id).toBeGreaterThan(0);
            for (const item of app.items) {
                expect(paths.has(item.url), item.url).toBe(true);
                const permission = pagePermission(item.url);
                expect(permission, item.url).not.toBeUndefined();
                if (item.noCompany !== true) {
                    expect(permission, item.url).not.toBeNull();
                }
                // An item that is not a shortcut opens in its own app.
                if (item.link !== true) {
                    expect(appOfPath(item.url), item.url).toBe(app.id);
                }
            }
        }
    });

    it("mark the item of the page shown, not one with a similar path", () => {
        const stock = appById("inventory").items.find(
            (i) => i.url === "/raktarkeszlet/lista",
        )!;
        const warehouses = appById("inventory").items.find(
            (i) => i.url === "/raktar/lista",
        )!;
        expect(isItemActive(stock, "/raktarkeszlet-mozgas/reszletek/1")).toBe(
            true,
        );
        expect(isItemActive(warehouses, "/raktarkeszlet/lista")).toBe(false);
        expect(isItemActive(warehouses, "/raktar/reszletek/1")).toBe(true);
        const [, orders, toInvoice] = appById("sales").items;
        expect(isItemActive(orders, "/rendeles/modositas/1")).toBe(true);
        expect(isItemActive(orders, "/szamlazando-rendeles")).toBe(false);
        expect(isItemActive(toInvoice, "/szamlazando-rendeles")).toBe(true);
        const [customers, suppliers] = appById("contacts").items;
        expect(
            isItemActive(suppliers, "/vevo/letrehozas", "?role=supplier"),
        ).toBe(true);
        expect(
            isItemActive(customers, "/vevo/letrehozas", "?role=supplier"),
        ).toBe(false);
    });
});

describe("the tiles", () => {
    const tiles = (...args: Parameters<typeof context>) =>
        visibleApps(context(...args)).map((app) => app.id);

    it("show only the apps of which the role may open a page", () => {
        expect(
            tiles(["contacts:view", "quotes:view", "sales_invoices:view"]),
        ).toEqual(["sales", "contacts", "settings"]);
        expect(tiles(["bank:view"])).toEqual(["bank", "settings"]);
        // Without a company permission only the companies stay.
        expect(tiles([])).toEqual(["settings"]);
        expect(
            visibleAppItems(appById("settings"), context([])).map((i) => i.url),
        ).toEqual(["/adatbazis/lista"]);
    });

    // The standard roles of decision 26 (backend/src/access/roles.rs).
    const VERKOPER = [
        "company:view",
        "contacts:view",
        "contacts:create",
        "products:view",
        "taxes:view",
        "quotes:view",
        "sales_orders:view",
        "deliveries:view",
        "sales_invoices:view",
        "peppol:view",
        "warehouses:view",
        "stock:view",
        "stock_reservations:view",
        "work:view",
    ];
    const MAGAZIJN = [
        "company:view",
        "products:view",
        "deliveries:view",
        "deliveries:update",
        "deliveries:post",
        "warehouses:view",
        "stock:view",
        "stock_reservations:view",
    ];

    it("show the verkoper no accounting, bank, VAT or reports", () => {
        const apps = tiles(VERKOPER);
        for (const app of ["accounting", "bank", "vat", "reports"] as const) {
            expect(apps, app).not.toContain(app);
        }
        expect(apps).toContain("sales");
        expect(
            visibleAppItems(appById("sales"), context(VERKOPER)).map(
                (item) => item.url,
            ),
        ).toEqual([
            "/arajanlat/lista",
            "/rendeles/lista",
            "/szamlazando-rendeles",
            "/szamla/lista",
            "/vevo/lista",
        ]);
    });

    it("show the magazijnmedewerker the stock app with the deliveries", () => {
        // Settings: the company list of every user (and the company data).
        expect(tiles(MAGAZIJN)).toEqual(["inventory", "settings"]);
        expect(
            visibleAppItems(appById("inventory"), context(MAGAZIJN)).map(
                (item) => item.url,
            ),
        ).toContain("/szallitolevel/lista");
        // Decision 29 (proposed): no valuation, no prices.
        expect(
            visibleAppItems(appById("inventory"), context(MAGAZIJN)).map(
                (item) => item.url,
            ),
        ).not.toContain("/keszletertekeles");
    });

    it("show the valuation and the assets by their own permissions", () => {
        const inventory = visibleAppItems(
            appById("inventory"),
            context(["stock_valuation:view"]),
        ).map((item) => item.url);
        expect(inventory).toEqual([
            "/keszletertekeles",
            "/beszerzesi-mellekkoltseg/lista",
        ]);
        const accounting = visibleAppItems(
            appById("accounting"),
            context(["assets:view"]),
        ).map((item) => item.url);
        expect(accounting).toEqual([
            "/targyi-eszkoz/lista",
            "/eszkozmodell/lista",
        ]);
        const reports = visibleAppItems(
            appById("reports"),
            context(["assets:view", "stock_valuation:view"]),
        ).map((item) => item.url);
        expect(reports).toEqual([
            "/keszletertekeles",
            "/targyi-eszkoz-nyilvantartas",
        ]);
    });

    it("show the services to whoever may see products, in the stock app", () => {
        // The aankoper and the externe accountant have products, not work.
        const buyer = ["products:view", "purchase_invoices:view"];
        expect(tiles(buyer)).toContain("inventory");
        expect(tiles(buyer)).not.toContain("work");
        expect(
            visibleAppItems(appById("inventory"), context(buyer)).map(
                (item) => item.url,
            ),
        ).toContain("/szolgaltatas/lista");
        expect(appOfPath("/szolgaltatas/reszletek/1")).toBe("inventory");
        expect(tiles(["work:view"])).not.toContain("inventory");
    });

    it("hide the reports the pack does not have", () => {
        const vat = ["vat_returns:view", "vat_listings:view"];
        expect(tiles(vat)).toContain("vat");
        const legacy = { ...BE_PACK, reports: [] };
        expect(tiles(vat, { pack: legacy })).not.toContain("vat");
        // While the pack is unknown the server decides.
        expect(tiles(vat, { pack: null })).toContain("vat");
    });

    it("show only the companies without an active company", () => {
        expect(
            tiles(["bank:view", "contacts:view"], { company: false }),
        ).toEqual(["settings"]);
    });

    it("show users and roles by users.view and the access log by audit_log.view", () => {
        const urls = (permissions: string[]) =>
            visibleAppItems(appById("settings"), context(permissions))
                .filter((item) => item.group === "nav.users_and_roles")
                .map((item) => item.url);
        expect(urls(["users:view"])).toEqual([
            "/tagok",
            "/meghivok",
            "/szerepkorok",
        ]);
        expect(urls(["audit_log:view"])).toEqual(["/hozzaferesi-naplo"]);
        expect(urls(["contacts:view"])).toEqual([]);
        expect(pagePermission("/meghivas#abc")).toBeNull();
    });
});

describe("the modules (ADR 0017)", () => {
    it("hide the items and tiles of an inactive module", () => {
        const all = [
            "sales_invoices:view",
            "sales_orders:view",
            "followup:view",
            "accounting_reports:view",
            "assets:view",
        ];
        const ctx = context(all);
        const inactive = {
            ...ctx,
            access: {
                ...ctx.access,
                data: {
                    tenant: "t",
                    all: false,
                    permissions: all,
                    roles: [],
                    instance_admin: false,
                    can_create_company: false,
                    inactive_modules: [
                        "followup",
                        "sales_orders",
                        "partner_reports",
                    ],
                },
            },
        };
        const sales = (c: typeof ctx) =>
            visibleAppItems(appById("sales"), c).map((item) => item.url);
        expect(sales(ctx)).toContain("/fizetesi-felszolitas/lista");
        expect(sales(ctx)).toContain("/rendeles/lista");
        expect(sales(inactive)).toEqual(["/szamla/lista"]);
        const reports = visibleAppItems(appById("reports"), inactive).map(
            (item) => item.url,
        );
        expect(reports).toEqual([
            "/fokonyvi-kivonat",
            "/targyi-eszkoz-nyilvantartas",
        ]);
        // Assets is still active: its items stay.
        expect(
            visibleAppItems(appById("accounting"), inactive).map(
                (item) => item.url,
            ),
        ).toContain("/targyi-eszkoz/lista");
    });

    it("show the Apps screen with company:view", () => {
        expect(pagePermission("/alkalmazasok")).toEqual({
            module: "company",
            action: "view",
        });
        expect(
            visibleAppItems(appById("settings"), context(["company:view"])).map(
                (item) => item.url,
            ),
        ).toContain("/alkalmazasok");
    });
});

describe("the top menu", () => {
    it("keeps short menus flat and puts groups of long ones in a dropdown", () => {
        const all = [
            "company:view",
            "taxes:view",
            "users:view",
            "audit_log:view",
        ];
        const long = visibleAppItems(appById("settings"), context(all));
        expect(long.length).toBeGreaterThan(6);
        const entries = menuEntries(long);
        expect(entries.map((e) => e.kind)).toEqual([
            "item",
            "item",
            "item",
            "group",
            "item",
        ]);
        const group = entries[3];
        expect(group.kind === "group" && group.items.length).toBe(4);
        const short = visibleAppItems(
            appById("settings"),
            context(["users:view"]),
        );
        expect(menuEntries(short).every((e) => e.kind === "item")).toBe(true);
    });
});
