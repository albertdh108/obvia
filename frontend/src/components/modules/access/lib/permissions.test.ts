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
import type { TFunction } from "i18next";
import { navigation, visibleItems } from "@/components/navigation";
import type { AccessView } from "./use_access";
import { pagePermission, permissionKey, type Permission } from "./permissions";

const t = ((key: string) => key) as unknown as TFunction;

function menuUrls(): string[] {
    return navigation(t, "/", () => undefined)
        .navMain.flatMap((section) => section.items)
        .flatMap((item) => (item.url === undefined ? [] : [item.url]));
}

/** The paths of `App.tsx`, read from its source like the backend routes. */
function appPaths(): string[] {
    const source = appSource;
    const crud = [...source.matchAll(/crudRoutes\(\s*"([^"]+)"/g)].map(
        (m) => `/${m[1]}/lista`,
    );
    const plain = [...source.matchAll(/path: "([^"]+)"/g)].map((m) => m[1]);
    return [...crud, ...plain];
}

function access(permissions: string[]): AccessView {
    const data = {
        tenant: "t",
        all: false,
        permissions,
        roles: [],
        instance_admin: false,
        can_create_company: false,
    };
    return {
        status: "ready",
        data,
        can: (permission: Permission) =>
            permissions.includes(permissionKey(permission)),
    };
}

describe("the permission map", () => {
    it("has a permission for every menu item", () => {
        const urls = menuUrls();
        expect(urls.length).toBeGreaterThan(30);
        for (const url of urls) {
            expect(pagePermission(url), url).not.toBeUndefined();
        }
    });

    it("has a permission for every page of the app", () => {
        const paths = appPaths();
        expect(paths.length).toBeGreaterThan(40);
        for (const path of paths) {
            expect(pagePermission(path), path).not.toBeUndefined();
        }
    });

    it("asks view, create or update after the page", () => {
        expect(pagePermission("/szamla/lista")).toEqual({
            module: "sales_invoices",
            action: "view",
        });
        expect(pagePermission("/bejovo-szamla/letrehozas")).toEqual({
            module: "purchase_invoices",
            action: "create",
        });
        expect(pagePermission("/vevo/modositas/1?role=supplier")).toEqual({
            module: "contacts",
            action: "update",
        });
        expect(pagePermission("/uzleti-ev/zaras/1")).toEqual({
            module: "year_end",
            action: "view",
        });
        expect(pagePermission("/vezerlopult")).toBeNull();
        expect(pagePermission("/nieuw")).toBeUndefined();
    });

    it("skips ids and lets the last page in the path decide", () => {
        const stockCreate = { module: "stock", action: "create" };
        const workCreate = { module: "work", action: "create" };
        expect(
            pagePermission(
                "/munkalap/:referenceId/raktarkeszlet-mozgas/letrehozas",
            ),
        ).toEqual(stockCreate);
        expect(
            pagePermission(
                "/munkalap/01a22402-e22c-7651-913b-cb8efe99f652/raktarkeszlet-mozgas/letrehozas",
            ),
        ).toEqual(stockCreate);
        expect(
            pagePermission("/munkalap/:referenceId/feladat/letrehozas"),
        ).toEqual(workCreate);
        expect(pagePermission("/munkalap/42/feladat/letrehozas")).toEqual(
            workCreate,
        );
        expect(
            pagePermission("/raktarkeszlet-mozgas/letrehozas/:inventoryId"),
        ).toEqual(stockCreate);
        expect(pagePermission("/raktarkeszlet-mozgas/lista/7")).toEqual({
            module: "stock",
            action: "view",
        });
        expect(pagePermission("/munkalap/modositas/12")).toEqual({
            module: "work",
            action: "update",
        });
        expect(pagePermission("/uzleti-ev/nyitomerleg/:id")).toEqual({
            module: "opening_balances",
            action: "view",
        });
    });
});

describe("the menu", () => {
    const context = (permissions: string[]) => ({
        isLoggedIn: true,
        hasActiveDatabase: true,
        companyPack: null,
        access: access(permissions),
    });

    it("shows only the pages the role may open and drops empty sections", () => {
        const sections = navigation(t, "/", () => undefined).navMain;
        const shown = (permissions: string[]) =>
            sections
                .map((section) => ({
                    title: section.title,
                    urls: visibleItems(section, context(permissions)).map(
                        (item) => item.url ?? "click",
                    ),
                }))
                .filter((section) => section.urls.length > 0);

        const verkoper = shown([
            "contacts:view",
            "quotes:view",
            "sales_invoices:view",
        ]);
        const urls = verkoper.flatMap((section) => section.urls);
        expect(urls).toContain("/szamla/lista");
        expect(urls).toContain("/vevo/lista");
        expect(urls).not.toContain("/konyveles/lista");
        expect(urls).not.toContain("/bejovo-szamla/lista");
        // Sections of which nothing shows disappear.
        const titles = verkoper.map((section) => section.title);
        expect(titles).not.toContain("nav.accounting");
        expect(titles).not.toContain("nav.inventory");
        expect(titles).toContain("nav.sales");
        // Without a company permission the dashboard, the companies and the
        // account stay.
        expect(shown([]).flatMap((section) => section.urls)).toEqual([
            "/vezerlopult",
            "/adatbazis/lista",
            "/felhasznalo/beallitasok",
            "click",
        ]);
    });

    it("shows users and roles by users.view and the access log by audit_log.view", () => {
        const section = navigation(t, "/", () => undefined).navMain.find(
            (s) => s.title === "nav.users_and_roles",
        );
        expect(section).toBeDefined();
        if (section === undefined) return;
        const urls = (permissions: string[]) =>
            visibleItems(section, context(permissions)).map((i) => i.url);
        expect(urls(["users:view"])).toEqual([
            "/tagok",
            "/meghivok",
            "/szerepkorok",
        ]);
        expect(urls(["audit_log:view"])).toEqual(["/hozzaferesi-naplo"]);
        expect(urls(["contacts:view"])).toEqual([]);
        expect(pagePermission("/meghivas#abc")).toBeNull();
        expect(pagePermission("/hozzaferesi-naplo")).toEqual({
            module: "audit_log",
            action: "view",
        });
    });
});
