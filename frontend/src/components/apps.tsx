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

import type { ParseKeys } from "i18next";
import {
    Banknote,
    Blocks,
    BellRing,
    BookUser,
    Hourglass,
    BookOpen,
    Building,
    Coins,
    Factory,
    FolderDown,
    FolderUp,
    PackagePlus,
    Plug,
    Shapes,
    Stamp,
    TableProperties,
    Tags,
    Boxes,
    CalendarRange,
    ChartColumn,
    ClipboardList,
    Contact,
    Database,
    FileSpreadsheet,
    FileText,
    FileUser,
    Globe,
    HandCoins,
    HandPlatter,
    Inbox,
    Landmark,
    Layers,
    ListTodo,
    ListTree,
    MailPlus,
    Notebook,
    NotebookPen,
    NotebookText,
    Package,
    PackageCheck,
    PackageOpen,
    Receipt,
    ReceiptEuro,
    ReceiptText,
    Scale,
    ScrollText,
    Settings,
    ShieldCheck,
    ShoppingBag,
    ShoppingCart,
    Truck,
    UsersRound,
    Warehouse,
    Wrench,
    type LucideIcon,
} from "lucide-react";
import type {
    CompanyPack,
    PackReport,
} from "@/components/modules/countries/lib/schemas";
import {
    type AccessView,
    canOpen,
} from "@/components/modules/access/lib/use_access";
import { moduleActive } from "@/components/modules/access/lib/modules";

/**
 * The apps of the start page and the menu inside each app: the one place
 * that says which page belongs where. Regrouping is moving items between
 * apps here; the grouping follows the screen map of
 * docs/functional-decomposition.md. A new function is a new item (or app)
 * here plus its page in `App.tsx`. The permission of an item is that of its page
 * (`components/modules/access/lib/permissions.ts`); the tests check that
 * every page of `App.tsx` falls in an app and every item has a permission.
 */

export const APP_IDS = [
    "sales",
    "purchases",
    "bank",
    "accounting",
    "vat",
    "inventory",
    "work",
    "contacts",
    "reports",
    "settings",
] as const;

export type AppId = (typeof APP_IDS)[number];

export interface AppItem {
    url: string;
    label: ParseKeys;
    icon: LucideIcon;
    /**
     * Shown only when the company's country pack has this report: the
     * items of one country (e.g. the Dutch ICP or KOR) carry the report
     * key of that pack.
     */
    report?: PackReport;
    /** Shown without an active company (the company list, own settings). */
    noCompany?: boolean;
    /** The page belongs to another app; the item is only a shortcut. */
    link?: boolean;
    /** Put in this dropdown when the app shows more than {@link MAX_FLAT}. */
    group?: ParseKeys;
    /** Other paths that belong to this item (detail pages of another URL). */
    also?: string[];
    /**
     * The module (app, ADR 0017) the page belongs to: hidden while that
     * module is not active for the company.
     */
    module?: string;
}

export interface AppDefinition {
    id: AppId;
    label: ParseKeys;
    icon: LucideIcon;
    items: AppItem[];
}

/** More items than this: the grouped ones go into dropdowns. */
export const MAX_FLAT = 6;

export const APPS: AppDefinition[] = [
    {
        id: "sales",
        label: "apps.sales",
        icon: ShoppingCart,
        items: [
            { url: "/arajanlat/lista", label: "nav.quotes", icon: FileText },
            {
                url: "/rendeles/lista",
                module: "sales_orders",
                label: "nav.orders",
                icon: ClipboardList,
            },
            {
                url: "/szamlazando-rendeles",
                module: "sales_orders",
                label: "nav.to_invoice",
                icon: ReceiptEuro,
            },
            { url: "/szamla/lista", label: "nav.invoices", icon: Receipt },
            {
                url: "/fizetesi-felszolitas/lista",
                module: "followup",
                label: "nav.followup",
                icon: BellRing,
            },
            {
                url: "/vevo/lista",
                label: "nav.customers",
                icon: UsersRound,
                link: true,
            },
            {
                url: "/vevo-korosites",
                module: "partner_reports",
                label: "nav.aged_receivable",
                icon: Hourglass,
                link: true,
                group: "nav.reporting",
            },
        ],
    },
    {
        id: "purchases",
        label: "apps.purchases",
        icon: ShoppingBag,
        items: [
            {
                url: "/ajanlatkeres/lista",
                module: "purchase_orders",
                label: "nav.rfqs",
                icon: FileText,
            },
            {
                url: "/beszerzesi-rendeles/lista",
                module: "purchase_orders",
                label: "nav.purchase_orders",
                icon: ClipboardList,
            },
            {
                url: "/szamlazando-beszerzes",
                module: "purchase_orders",
                label: "nav.purchase_to_bill",
                icon: ReceiptEuro,
            },
            {
                url: "/beszallito/lista",
                label: "nav.suppliers",
                icon: Truck,
                link: true,
            },
            {
                url: "/bejovo-szamla/lista",
                label: "nav.purchase_invoices",
                icon: ReceiptText,
            },
            {
                url: "/kifizetes/lista",
                module: "payments",
                label: "nav.payments",
                icon: Banknote,
            },
            {
                url: "/kifizetes-koteg/lista",
                module: "payments",
                label: "nav.batch_payments",
                icon: Layers,
            },
            {
                url: "/peppol-postafiok/lista",
                module: "peppol",
                label: "nav.peppol_inbox",
                icon: Inbox,
            },
            {
                url: "/vamaru-nyilatkozat/lista",
                module: "vat_regimes",
                label: "nav.import_declarations",
                icon: ScrollText,
            },
            {
                url: "/termek/lista",
                label: "nav.products",
                icon: Package,
                link: true,
                group: "nav.purchase_configuration",
            },
            {
                url: "/szallitoi-ar/lista",
                module: "purchase_orders",
                label: "nav.supplier_prices",
                icon: Tags,
                group: "nav.purchase_configuration",
            },
            {
                url: "/beszerzes/beallitasok",
                module: "purchase_orders",
                label: "nav.purchase_settings",
                icon: Settings,
                group: "nav.purchase_configuration",
            },
            {
                url: "/szallito-korosites",
                module: "partner_reports",
                label: "nav.aged_payable",
                icon: Hourglass,
                link: true,
                group: "nav.reporting",
            },
        ],
    },
    {
        id: "bank",
        label: "apps.bank",
        icon: Landmark,
        items: [
            {
                url: "/bankkivonat/lista",
                label: "nav.bank_statements",
                icon: Landmark,
            },
        ],
    },
    {
        id: "accounting",
        label: "apps.accounting",
        icon: BookOpen,
        items: [
            {
                url: "/konyveles/lista",
                label: "nav.journal_entries",
                icon: BookOpen,
            },
            {
                url: "/fokonyvi-szamla/lista",
                label: "nav.accounts",
                icon: ListTree,
            },
            { url: "/naplo/lista", label: "nav.journals", icon: Notebook },
            {
                url: "/uzleti-ev/lista",
                label: "nav.fiscal_years",
                icon: CalendarRange,
            },
            {
                url: "/targyi-eszkoz/lista",
                module: "assets",
                label: "nav.assets",
                icon: Factory,
            },
            {
                url: "/eszkozmodell/lista",
                module: "assets",
                label: "nav.asset_models",
                icon: Shapes,
            },
        ],
    },
    {
        id: "vat",
        label: "apps.vat",
        icon: FileSpreadsheet,
        items: [
            {
                url: "/afa-bevallas/lista",
                label: "nav.vat_returns",
                icon: FileSpreadsheet,
                report: "vat_returns",
            },
            {
                url: "/afa-lista/ugyfel",
                label: "nav.client_listing",
                icon: UsersRound,
                report: "vat_listings",
            },
            {
                url: "/afa-lista/kozossegi",
                label: "nav.intra_listing",
                icon: Globe,
                report: "vat_listings",
            },
            {
                url: "/fiche-28150",
                label: "nav.fiches_28150",
                icon: FileUser,
                report: "fiches_28150",
            },
            {
                url: "/eves-beszamolo",
                label: "nav.annual_accounts",
                icon: Landmark,
                report: "annual_accounts",
                link: true,
            },
        ],
    },
    {
        id: "inventory",
        label: "apps.inventory",
        icon: Boxes,
        items: [
            { url: "/termek/lista", label: "nav.products", icon: Package },
            // Services are sold like products (and need products.view, as
            // the server); in Work they are a shortcut.
            {
                url: "/szolgaltatas/lista",
                label: "nav.services",
                icon: HandPlatter,
            },
            {
                url: "/raktarkeszlet/lista",
                label: "nav.stock",
                icon: Boxes,
                also: ["/raktarkeszlet-mozgas", "/raktarkeszlet-foglalas"],
            },
            { url: "/raktar/lista", label: "nav.warehouses", icon: Warehouse },
            {
                url: "/szallitolevel/lista",
                module: "sales_orders",
                label: "nav.deliveries",
                icon: PackageCheck,
            },
            {
                url: "/bevetelezes/lista",
                module: "purchase_orders",
                label: "nav.receipts",
                icon: PackageOpen,
            },
            {
                url: "/keszletertekeles",
                module: "stock_valuation",
                label: "nav.stock_valuation",
                icon: Coins,
                group: "nav.valuation",
            },
            {
                url: "/beszerzesi-mellekkoltseg/lista",
                module: "stock_valuation",
                label: "nav.landed_costs",
                icon: PackagePlus,
                group: "nav.valuation",
            },
        ],
    },
    {
        id: "work",
        label: "apps.work",
        icon: Wrench,
        items: [
            {
                url: "/szolgaltatas/lista",
                label: "nav.services",
                icon: HandPlatter,
                link: true,
            },
            { url: "/feladat/lista", label: "nav.tasks", icon: ListTodo },
            {
                url: "/munkalap/lista",
                label: "nav.worksheets",
                icon: NotebookText,
            },
            {
                url: "/atadas-atvetel/lista",
                label: "nav.handover",
                icon: NotebookPen,
            },
        ],
    },
    {
        id: "contacts",
        label: "apps.contacts",
        icon: Contact,
        items: [
            { url: "/vevo/lista", label: "nav.customers", icon: UsersRound },
            { url: "/beszallito/lista", label: "nav.suppliers", icon: Truck },
        ],
    },
    {
        id: "reports",
        label: "apps.reports",
        icon: ChartColumn,
        items: [
            {
                url: "/fokonyvi-kivonat",
                label: "nav.trial_balance",
                icon: Scale,
                also: ["/fokonyvi-karton"],
            },
            {
                url: "/vevo-korosites",
                module: "partner_reports",
                label: "nav.aged_receivable",
                icon: Hourglass,
            },
            {
                url: "/szallito-korosites",
                module: "partner_reports",
                label: "nav.aged_payable",
                icon: Hourglass,
            },
            {
                url: "/partnerkarton",
                module: "partner_reports",
                label: "nav.partner_ledger",
                icon: BookUser,
            },
            {
                url: "/eves-beszamolo",
                label: "nav.annual_accounts",
                icon: Landmark,
                report: "annual_accounts",
            },
            {
                url: "/keszletertekeles",
                module: "stock_valuation",
                label: "nav.stock_valuation",
                icon: Coins,
                link: true,
                group: "nav.valuation",
            },
            {
                url: "/targyi-eszkoz-nyilvantartas",
                module: "assets",
                label: "nav.asset_register",
                icon: TableProperties,
                group: "nav.valuation",
            },
        ],
    },
    {
        id: "settings",
        label: "apps.settings",
        icon: Settings,
        items: [
            {
                url: "/adatbazis/lista",
                label: "nav.database",
                icon: Database,
                noCompany: true,
            },
            {
                url: "/ceg/beallitasok",
                label: "nav.company_settings",
                icon: Building,
            },
            { url: "/ado/lista", label: "nav.taxes", icon: HandCoins },
            {
                url: "/tagok",
                label: "nav.members",
                icon: UsersRound,
                group: "nav.users_and_roles",
            },
            {
                url: "/meghivok",
                label: "nav.invitations",
                icon: MailPlus,
                group: "nav.users_and_roles",
            },
            {
                url: "/szerepkorok",
                label: "nav.roles",
                icon: ShieldCheck,
                group: "nav.users_and_roles",
            },
            {
                url: "/alkalmazasok",
                label: "nav.modules",
                icon: Blocks,
            },
            {
                url: "/integraciok",
                label: "nav.integrations",
                icon: Plug,
                module: "integrations",
            },
            {
                url: "/jovahagyas/lista",
                label: "nav.approvals",
                icon: Stamp,
                module: "approvals",
            },
            {
                url: "/adat-export",
                label: "nav.data_export",
                icon: FolderDown,
            },
            {
                url: "/adat-import",
                label: "nav.data_import",
                icon: FolderUp,
                module: "data_import",
            },
            {
                url: "/hozzaferesi-naplo",
                label: "nav.audit_log",
                icon: ScrollText,
                group: "nav.users_and_roles",
            },
        ],
    },
];

/**
 * Pages of an app that are not the list of one of its items, by the first
 * part of their path.
 */
const EXTRA_PAGES: Record<string, AppId> = {
    "elso-inditas": "settings",
};

/** The path without query and hash, its first part, after the slash. */
function firstSegment(path: string): string {
    return path.split(/[?#]/)[0].split("/")[1] ?? "";
}

/** The base path of an item: its URL without the list suffix. */
function basePath(url: string): string {
    return url.replace(/\/lista$/, "");
}

function underPath(pathname: string, base: string): boolean {
    return pathname === base || pathname.startsWith(`${base}/`);
}

function supplierContact(pathname: string, search: string): boolean {
    return (
        firstSegment(pathname) === "vevo" &&
        new URLSearchParams(search).get("role") === "supplier"
    );
}

/** The app a page opens in; `null`: the start page or a public page. */
export function appOfPath(pathname: string, search = ""): AppId | null {
    // A contact made from the supplier list: the suppliers, in Contacts.
    if (supplierContact(pathname, search)) return "contacts";
    const segment = firstSegment(pathname);
    for (const app of APPS) {
        for (const item of app.items) {
            if (item.link) continue;
            const bases = [basePath(item.url), ...(item.also ?? [])];
            if (bases.some((base) => firstSegment(base) === segment)) {
                return app.id;
            }
        }
    }
    return EXTRA_PAGES[segment] ?? null;
}

export function appById(id: AppId): AppDefinition {
    const app = APPS.find((candidate) => candidate.id === id);
    if (app === undefined) throw new Error(`unknown app ${id}`);
    return app;
}

/** Whether the item is the page shown (or one of its records). */
export function isItemActive(
    item: AppItem,
    pathname: string,
    search = "",
): boolean {
    if (supplierContact(pathname, search)) {
        return item.url === "/beszallito/lista";
    }
    return [basePath(item.url), ...(item.also ?? [])].some((base) =>
        underPath(pathname, base),
    );
}

/** What decides whether a menu item shows. */
export interface MenuContext {
    isLoggedIn: boolean;
    hasActiveDatabase: boolean;
    companyPack: CompanyPack | null;
    access: AccessView;
}

/** The items of an app the user sees; none: the app disappears. */
export function visibleAppItems(
    app: AppDefinition,
    { isLoggedIn, hasActiveDatabase, companyPack, access }: MenuContext,
): AppItem[] {
    if (!isLoggedIn) return [];
    return app.items.filter(
        (item) =>
            (item.noCompany === true || hasActiveDatabase) &&
            // While the pack is unknown (loading or failed) the item
            // shows; the server refuses what the pack lacks.
            (item.report === undefined ||
                companyPack === null ||
                companyPack.reports.includes(item.report)) &&
            (item.module === undefined || moduleActive(access, item.module)) &&
            canOpen(access, item.url),
    );
}

/**
 * The apps of the start page: those with at least one page of their own
 * to show (a shortcut to another app's page alone does not count).
 */
export function visibleApps(context: MenuContext): AppDefinition[] {
    return APPS.filter((app) =>
        visibleAppItems(app, context).some((item) => item.link !== true),
    );
}

export type MenuEntry =
    | { kind: "item"; item: AppItem }
    | { kind: "group"; label: ParseKeys; items: AppItem[] };

/**
 * The top menu of an app: its items in order; with more than
 * {@link MAX_FLAT}, the items of one group become one dropdown at the
 * place of the first.
 */
export function menuEntries(items: AppItem[]): MenuEntry[] {
    if (items.length <= MAX_FLAT) {
        return items.map((item) => ({ kind: "item", item }));
    }
    const entries: MenuEntry[] = [];
    for (const item of items) {
        if (item.group === undefined) {
            entries.push({ kind: "item", item });
            continue;
        }
        const group = entries.find(
            (entry) => entry.kind === "group" && entry.label === item.group,
        );
        if (group?.kind === "group") group.items.push(item);
        else entries.push({ kind: "group", label: item.group, items: [item] });
    }
    return entries;
}
