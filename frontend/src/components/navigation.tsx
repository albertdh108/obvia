/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

import type { TFunction } from "i18next";
import {
    BookOpen,
    CalendarRange,
    FileText,
    Receipt,
    ListTree,
    Notebook,
    Scale,
    Boxes,
    Inbox,
    Landmark,
    Database,
    HandCoins,
    HandPlatter,
    KeyRound,
    ListTodo,
    LogOut,
    MapPinHouse,
    NotebookPen,
    NotebookText,
    Package,
    UsersRound,
    MailPlus,
    ShieldCheck,
    ScrollText,
    Truck,
    ReceiptText,
    Warehouse,
    UserRoundCog,
    House,
    FileDown,
    FileSpreadsheet,
    FileUser,
    Users,
    Globe,
} from "lucide-react";
import type {
    CompanyPack,
    PackReport,
} from "@/components/modules/countries/lib/schemas";
import {
    type AccessView,
    canOpen,
} from "@/components/modules/access/lib/use_access";

export interface NavigationItem {
    title: string;
    url?: string;
    click?: () => void;
    publicOnly?: boolean;
    private?: boolean;
    needActiveDatabase: boolean;
    /** Shown only when the company's country pack has this report. */
    report?: PackReport;
    icon?: React.ReactNode;
    isActive: boolean;
}

export interface NavigationSection {
    title: string;
    url: string;
    items: NavigationItem[];
}

export interface NavigationData {
    navMain: NavigationSection[];
}

/**
 * The menu. Each item with a page is filtered by the permission of that page
 * (`components/modules/access/lib/permissions.ts`); a section without
 * items disappears.
 */
export function navigation(
    t: TFunction,
    pathname: string,
    onLogout: () => void,
): NavigationData {
    return {
        navMain: [
            {
                title: t("nav.dashboard"),
                url: "#",
                items: [
                    {
                        title: t("nav.dashboard"),
                        url: "/vezerlopult",
                        private: true,
                        needActiveDatabase: false,
                        icon: <MapPinHouse />,
                        isActive: pathname.includes("/vezerlopult"),
                    },
                ],
            },
            {
                title: t("nav.database"),
                url: "#",
                items: [
                    {
                        title: t("nav.database"),
                        url: "/adatbazis/lista",
                        private: true,
                        needActiveDatabase: false,
                        icon: <Database />,
                        isActive: pathname.includes("/adatbazis/lista"),
                    },
                ],
            },
            {
                title: t("nav.master_data"),
                url: "#",
                items: [
                    // {
                    //   title: "Felhasználók",
                    //   url: "/felhasznalo/lista",
                    //   private: true,
                    //   icon: <UserCog/>,
                    //   isActive: pathname.includes("/adatbazis/lista"),
                    // },
                    {
                        title: t("nav.customers"),
                        url: "/vevo/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <UsersRound />,
                        isActive: pathname.includes("/vevo/lista"),
                    },
                    //{
                    //  title: "Címkék",
                    //  url: "/cimke/lista",
                    //  private: true,
                    //  needActiveDatabase: true,
                    //  icon: <Tag/>,
                    //  isActive: pathname.includes("/cimke/lista"),
                    //},
                    {
                        title: t("nav.warehouses"),
                        url: "/raktar/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Warehouse />,
                        isActive: pathname.includes("/raktar/lista"),
                    },
                    {
                        title: t("nav.taxes"),
                        url: "/ado/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <HandCoins />,
                        isActive: pathname.includes("/ado/lista"),
                    },
                ],
            },
            {
                title: t("nav.inventory"),
                url: "#",
                items: [
                    {
                        title: t("nav.products"),
                        url: "/termek/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Package />,
                        isActive: pathname.includes("/termek/lista"),
                    },
                    {
                        title: t("nav.stock"),
                        url: "/raktarkeszlet/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Boxes />,
                        isActive: pathname.includes("/raktarkeszlet/lista"),
                    },
                ],
            },
            {
                title: t("nav.workflow"),
                url: "#",
                items: [
                    {
                        title: t("nav.services"),
                        url: "/szolgaltatas/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <HandPlatter />,
                        isActive: pathname.includes("/szolgaltatas/lista"),
                    },
                    {
                        title: t("nav.tasks"),
                        url: "/feladat/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <ListTodo />,
                        isActive: pathname.includes("/feladat/lista"),
                    },
                    //          {
                    //            title: "Projektek",
                    //            url: "/projekt/lista",
                    //            private: true,
                    //            needActiveDatabase: true,
                    //            icon: <FolderOpen />,
                    //            isActive: pathname.includes("/projekt/lista"),
                    //          },
                    {
                        title: t("nav.worksheets"),
                        url: "/munkalap/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <NotebookText />,
                        isActive: pathname.includes("/munkalap/lista"),
                    },
                    {
                        title: t("nav.handover"),
                        url: "/atadas-atvetel/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <NotebookPen />,
                        isActive: pathname.includes("/atadas-atvetel/lista"),
                    },
                ],
            },

            {
                title: t("nav.sales"),
                url: "#",
                items: [
                    {
                        title: t("nav.quotes"),
                        url: "/arajanlat/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <FileText />,
                        isActive: pathname.includes("/arajanlat/"),
                    },
                    {
                        title: t("nav.invoices"),
                        url: "/szamla/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Receipt />,
                        isActive: pathname.includes("/szamla/"),
                    },
                ],
            },

            {
                title: t("nav.purchases"),
                url: "#",
                items: [
                    {
                        title: t("nav.suppliers"),
                        url: "/beszallito/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Truck />,
                        isActive: pathname.includes("/beszallito/"),
                    },
                    {
                        title: t("nav.purchase_invoices"),
                        url: "/bejovo-szamla/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <ReceiptText />,
                        isActive: pathname.includes("/bejovo-szamla/"),
                    },
                    {
                        title: t("nav.peppol_inbox"),
                        url: "/peppol-postafiok/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Inbox />,
                        isActive: pathname.includes("/peppol-postafiok/"),
                    },
                ],
            },

            {
                title: t("nav.accounting"),
                url: "#",
                items: [
                    {
                        title: t("nav.journal_entries"),
                        url: "/konyveles/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <BookOpen />,
                        isActive: pathname.includes("/konyveles/"),
                    },
                    {
                        title: t("nav.bank_statements"),
                        url: "/bankkivonat/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Landmark />,
                        isActive: pathname.includes("/bankkivonat/"),
                    },
                    {
                        title: t("nav.vat_returns"),
                        url: "/afa-bevallas/lista",
                        private: true,
                        needActiveDatabase: true,
                        report: "vat_returns",
                        icon: <FileSpreadsheet />,
                        isActive: pathname.includes("/afa-bevallas/"),
                    },
                    {
                        title: t("nav.client_listing"),
                        url: "/afa-lista/ugyfel",
                        private: true,
                        needActiveDatabase: true,
                        report: "vat_listings",
                        icon: <Users />,
                        isActive: pathname.includes("/afa-lista/ugyfel"),
                    },
                    {
                        title: t("nav.intra_listing"),
                        url: "/afa-lista/kozossegi",
                        private: true,
                        needActiveDatabase: true,
                        report: "vat_listings",
                        icon: <Globe />,
                        isActive: pathname.includes("/afa-lista/kozossegi"),
                    },
                    {
                        title: t("nav.icp"),
                        url: "/afa-lista/icp",
                        private: true,
                        needActiveDatabase: true,
                        report: "icp",
                        icon: <Globe />,
                        isActive: pathname.includes("/afa-lista/icp"),
                    },
                    {
                        title: t("nav.fiches_28150"),
                        url: "/fiche-28150",
                        private: true,
                        needActiveDatabase: true,
                        report: "fiches_28150",
                        icon: <FileUser />,
                        isActive: pathname.includes("/fiche-28150"),
                    },
                    {
                        title: t("nav.annual_accounts"),
                        url: "/eves-beszamolo",
                        private: true,
                        needActiveDatabase: true,
                        report: "annual_accounts",
                        icon: <Landmark />,
                        isActive: pathname.includes("/eves-beszamolo"),
                    },
                    {
                        title: t("nav.audit_file"),
                        url: "/auditfajl",
                        private: true,
                        needActiveDatabase: true,
                        report: "xaf",
                        icon: <FileDown />,
                        isActive: pathname.includes("/auditfajl"),
                    },
                    {
                        title: t("nav.kvk_filing"),
                        url: "/kvk-deponering",
                        private: true,
                        needActiveDatabase: true,
                        report: "kvk_filing",
                        icon: <Scale />,
                        isActive: pathname.includes("/kvk-deponering"),
                    },
                    {
                        title: t("nav.accounts"),
                        url: "/fokonyvi-szamla/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <ListTree />,
                        isActive: pathname.includes("/fokonyvi-szamla/"),
                    },
                    {
                        title: t("nav.journals"),
                        url: "/naplo/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Notebook />,
                        isActive: pathname.includes("/naplo/"),
                    },
                    {
                        title: t("nav.fiscal_years"),
                        url: "/uzleti-ev/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <CalendarRange />,
                        isActive: pathname.includes("/uzleti-ev/"),
                    },
                    {
                        title: t("nav.trial_balance"),
                        url: "/fokonyvi-kivonat",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Scale />,
                        isActive:
                            pathname.includes("/fokonyvi-kivonat") ||
                            pathname.includes("/fokonyvi-karton"),
                    },
                ],
            },

            {
                title: t("nav.users_and_roles"),
                url: "#",
                items: [
                    {
                        title: t("nav.members"),
                        url: "/tagok",
                        private: true,
                        needActiveDatabase: true,
                        icon: <UsersRound />,
                        isActive: pathname.startsWith("/tagok"),
                    },
                    {
                        title: t("nav.invitations"),
                        url: "/meghivok",
                        private: true,
                        needActiveDatabase: true,
                        icon: <MailPlus />,
                        isActive: pathname.startsWith("/meghivok"),
                    },
                    {
                        title: t("nav.roles"),
                        url: "/szerepkorok",
                        private: true,
                        needActiveDatabase: true,
                        icon: <ShieldCheck />,
                        isActive: pathname.startsWith("/szerepkorok"),
                    },
                    {
                        title: t("nav.audit_log"),
                        url: "/hozzaferesi-naplo",
                        private: true,
                        needActiveDatabase: true,
                        icon: <ScrollText />,
                        isActive: pathname.startsWith("/hozzaferesi-naplo"),
                    },
                ],
            },
            {
                title: t("nav.home"),
                url: "#",
                items: [
                    {
                        title: t("nav.home"),
                        url: "/",
                        publicOnly: true,
                        needActiveDatabase: false,
                        icon: <House />,
                        isActive: pathname === "/",
                    },
                ],
            },
            {
                title: t("nav.my_account"),
                url: "#",
                items: [
                    {
                        title: t("nav.login"),
                        url: "/bejelentkezes",
                        publicOnly: true,
                        needActiveDatabase: false,
                        icon: <KeyRound />,
                        isActive: pathname.includes("/bejelentkezes"),
                    },
                    {
                        title: t("nav.register"),
                        url: "/regisztracio",
                        icon: <NotebookPen />,
                        publicOnly: true,
                        needActiveDatabase: false,
                        isActive: pathname.includes("/regisztracio"),
                    },
                    {
                        title: t("nav.settings"),
                        url: "/felhasznalo/beallitasok",
                        icon: <UserRoundCog />,
                        private: true,
                        needActiveDatabase: false,
                        isActive: pathname.includes("/felhasznalo/beallitasok"),
                    },
                    {
                        title: t("nav.logout"),
                        click: onLogout,
                        icon: <LogOut />,
                        private: true,
                        needActiveDatabase: false,
                        isActive: false,
                    },
                ],
            },
        ],
    };
}

/** What decides whether a menu item shows. */
export interface MenuContext {
    isLoggedIn: boolean;
    hasActiveDatabase: boolean;
    companyPack: CompanyPack | null;
    access: AccessView;
}

/** The items of a section the user sees; none: the section disappears. */
export function visibleItems(
    section: NavigationSection,
    { isLoggedIn, hasActiveDatabase, companyPack, access }: MenuContext,
): NavigationItem[] {
    return section.items.filter(
        (item) =>
            !(
                (item.private && !isLoggedIn) ||
                (item.publicOnly && isLoggedIn)
            ) &&
            (!item.needActiveDatabase || hasActiveDatabase) &&
            // While the pack is unknown (loading or failed) the item
            // shows; the server refuses what the pack lacks.
            (item.report === undefined ||
                companyPack === null ||
                companyPack.reports.includes(item.report)) &&
            // Only the pages the user may open.
            (item.url === undefined || canOpen(access, item.url)),
    );
}
