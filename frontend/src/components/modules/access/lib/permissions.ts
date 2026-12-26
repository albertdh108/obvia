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

/**
 * The one map from screens to permissions (docs/access-control.md, R3).
 * The server checks every request; the screens only hide what would be
 * refused. Keep the module and action keys equal to the server's catalogue
 * (`backend/src/access/mod.rs`).
 */

export const MODULES = [
    "company",
    "users",
    "audit_log",
    "contacts",
    "products",
    "taxes",
    "quotes",
    "sales_orders",
    "deliveries",
    "sales_invoices",
    "purchase_invoices",
    "purchase_orders",
    "receipts",
    "peppol",
    "bank",
    "payments",
    "followup",
    "journal_entries",
    "accounts",
    "journals",
    "fiscal_years",
    "opening_balances",
    "accounting_reports",
    "vat_returns",
    "vat_listings",
    "fiches_28150",
    "annual_accounts",
    "year_end",
    "warehouses",
    "stock",
    "stock_reservations",
    "stock_valuation",
    "assets",
    "work",
    "integrations",
    "data_export",
    "data_import",
    "approvals",
] as const;

export type AccessModule = (typeof MODULES)[number];

export type AccessAction =
    | "view"
    | "create"
    | "update"
    | "delete"
    | "approve"
    | "post"
    | "export"
    | "file"
    | "close"
    | "administer";

export interface Permission {
    module: AccessModule;
    action: AccessAction;
}

export function permissionKey({ module, action }: Permission): string {
    return `${module}:${action}`;
}

/**
 * Per first path segment, the module whose view a page needs; `null`: no
 * company permission (public pages, the dashboard, the company list, the
 * user's own settings). A page missing here fails the test in
 * `permissions.test.ts`.
 */
export const PAGE_MODULES: Record<string, AccessModule | null> = {
    "": null,
    bejelentkezes: null,
    regisztracio: null,
    email_megerosites: null,
    elfelejtett_jelszo: null,
    vezerlopult: null,
    adatbazis: null,
    felhasznalo: null,
    "elso-inditas": null,
    meghivas: null,
    ceg: "company",
    tagok: "users",
    meghivok: "users",
    szerepkorok: "users",
    "hozzaferesi-naplo": "audit_log",
    // The Apps screen: read with company:view; only the bedrijfsbeheerder
    // changes it (decision 30, company:administer on the server).
    alkalmazasok: "company",
    // Decision 32 (proposed): the bedrijfsbeheerder; the export also the
    // externe accountant.
    integraciok: "integrations",
    "adat-export": "data_export",
    // Decision 33 (approved by the owner, 25 Dec 2026): the bedrijfsbeheerder and the boekhouder.
    "adat-import": "data_import",
    // Decision 37 (proposed): approvals:view to read, approvals:approve
    // plus the operation's permission to decide.
    jovahagyas: "approvals",
    vevo: "contacts",
    beszallito: "contacts",
    termek: "products",
    // In the Work app; the forms read the services with products.view
    // (decision 26: not in the menu of the magazijnmedewerker).
    szolgaltatas: "products",
    ado: "taxes",
    raktar: "warehouses",
    raktarkeszlet: "stock",
    "raktarkeszlet-mozgas": "stock",
    "raktarkeszlet-foglalas": "stock_reservations",
    feladat: "work",
    munkalap: "work",
    "atadas-atvetel": "work",
    arajanlat: "quotes",
    rendeles: "sales_orders",
    "szamlazando-rendeles": "sales_orders",
    szallitolevel: "deliveries",
    szamla: "sales_invoices",
    "bejovo-szamla": "purchase_invoices",
    "peppol-postafiok": "purchase_invoices",
    "vamaru-nyilatkozat": "purchase_invoices",
    ajanlatkeres: "purchase_orders",
    "beszerzesi-rendeles": "purchase_orders",
    "szamlazando-beszerzes": "purchase_orders",
    "szallitoi-ar": "purchase_orders",
    beszerzes: "purchase_orders",
    bevetelezes: "receipts",
    konyveles: "journal_entries",
    bankkivonat: "bank",
    kifizetes: "payments",
    "kifizetes-koteg": "payments",
    "fokonyvi-szamla": "accounts",
    naplo: "journals",
    "uzleti-ev": "fiscal_years",
    "fokonyvi-kivonat": "accounting_reports",
    "fokonyvi-karton": "accounting_reports",
    "vevo-korosites": "accounting_reports",
    "szallito-korosites": "accounting_reports",
    partnerkarton: "accounting_reports",
    "fizetesi-felszolitas": "followup",
    "afa-bevallas": "vat_returns",
    "afa-lista": "vat_listings",
    "fiche-28150": "fiches_28150",
    "eves-beszamolo": "annual_accounts",
    keszletertekeles: "stock_valuation",
    "beszerzesi-mellekkoltseg": "stock_valuation",
    "targyi-eszkoz": "assets",
    eszkozmodell: "assets",
    "targyi-eszkoz-nyilvantartas": "assets",
};

/** Pages under a segment that belong to another module. */
const SUB_PAGE_MODULES: Record<string, AccessModule> = {
    "uzleti-ev/zaras": "year_end",
    "uzleti-ev/nyitomerleg": "opening_balances",
};

/** An id in a path: a route parameter (`:id`), a uuid or a number. */
function isId(segment: string): boolean {
    return (
        segment.startsWith(":") ||
        /^\d+$/.test(segment) ||
        /^[0-9a-f]{8}-[0-9a-f-]+$/i.test(segment)
    );
}

/**
 * The permission to open a page: view of its module, create on a
 * `letrehozas` page, update on a `modositas` page. Ids are skipped, and the
 * last page in the path decides, so `/munkalap/:id/feladat/letrehozas` asks
 * `work:create` and `/raktarkeszlet-mozgas/letrehozas/:id` `stock:create`.
 * `null`: none needed; `undefined`: the page is not in the map.
 */
export function pagePermission(path: string): Permission | null | undefined {
    const segments = path
        .split(/[?#]/)[0]
        .split("/")
        .filter((segment) => segment.length > 0 && !isId(segment));
    // The root page is the empty first segment.
    if (segments.length === 0) segments.push("");
    for (let index = segments.length - 1; index >= 0; index--) {
        const first = segments[index];
        const second = segments[index + 1] ?? "";
        const sub = SUB_PAGE_MODULES[`${first}/${second}`];
        if (sub !== undefined) return { module: sub, action: "view" };
        if (!(first in PAGE_MODULES)) continue;
        const module = PAGE_MODULES[first];
        if (module === null) return null;
        const action: AccessAction =
            second === "letrehozas"
                ? "create"
                : second === "modositas"
                  ? "update"
                  : "view";
        return { module, action };
    }
    return undefined;
}
