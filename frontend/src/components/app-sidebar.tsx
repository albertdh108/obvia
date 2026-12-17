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

import * as React from "react";

import { UserData } from "@/components/user-data.tsx";
import {
    Sidebar,
    SidebarContent,
    SidebarGroup,
    SidebarGroupContent,
    SidebarGroupLabel,
    SidebarHeader,
    SidebarMenu,
    SidebarMenuButton,
    SidebarMenuItem,
    SidebarRail,
} from "@/components/ui/sidebar";
import { useSidebar } from "@/hooks/use_sidebar";
import { useAuth } from "@/hooks/use_auth";
import { logoutAndRevokeRefreshToken } from "@/components/modules/auth/lib/slice.ts";
import { useAppDispatch } from "@/store/hooks.ts";
import { Link, useLocation } from "react-router";
import { Button } from "@/components/ui";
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
    Truck,
    ReceiptText,
    Warehouse,
    UserRoundCog,
    House,
    FileSpreadsheet,
    FileUser,
    Users,
    Globe,
    FileDown,
} from "lucide-react";
import { ThemeToggle } from "@/components/theme-toggle";
import { LanguageSelect } from "@/components/language-select";
import { useTranslation } from "react-i18next";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import type { PackReport } from "@/components/modules/countries/lib/schemas";

interface NavigationItem {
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

interface NavigationSection {
    title: string;
    url: string;
    items: NavigationItem[];
}

interface NavigationData {
    navMain: NavigationSection[];
}

export function AppSidebar({ ...props }: React.ComponentProps<typeof Sidebar>) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const location = useLocation();
    const { isLoggedIn, hasActiveDatabase } = useAuth();
    const companyPack = useCompanyPack();
    const handleLogout = () => {
        dispatch(logoutAndRevokeRefreshToken());
    };
    const { toggleSidebar, setOpen, isMobile } = useSidebar();

    const mobileCloseOnClick = () => {
        if (isMobile) {
            toggleSidebar();
        }
    };
    const data: NavigationData = {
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
                        isActive: location.pathname.includes("/vezerlopult"),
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
                        isActive:
                            location.pathname.includes("/adatbazis/lista"),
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
                    //   isActive: location.pathname.includes("/adatbazis/lista"),
                    // },
                    {
                        title: t("nav.customers"),
                        url: "/vevo/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <UsersRound />,
                        isActive: location.pathname.includes("/vevo/lista"),
                    },
                    //{
                    //  title: "Címkék",
                    //  url: "/cimke/lista",
                    //  private: true,
                    //  needActiveDatabase: true,
                    //  icon: <Tag/>,
                    //  isActive: location.pathname.includes("/cimke/lista"),
                    //},
                    {
                        title: t("nav.warehouses"),
                        url: "/raktar/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Warehouse />,
                        isActive: location.pathname.includes("/raktar/lista"),
                    },
                    {
                        title: t("nav.taxes"),
                        url: "/ado/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <HandCoins />,
                        isActive: location.pathname.includes("/ado/lista"),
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
                        isActive: location.pathname.includes("/termek/lista"),
                    },
                    {
                        title: t("nav.stock"),
                        url: "/raktarkeszlet/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Boxes />,
                        isActive: location.pathname.includes(
                            "/raktarkeszlet/lista",
                        ),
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
                        isActive: location.pathname.includes(
                            "/szolgaltatas/lista",
                        ),
                    },
                    {
                        title: t("nav.tasks"),
                        url: "/feladat/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <ListTodo />,
                        isActive: location.pathname.includes("/feladat/lista"),
                    },
                    //          {
                    //            title: "Projektek",
                    //            url: "/projekt/lista",
                    //            private: true,
                    //            needActiveDatabase: true,
                    //            icon: <FolderOpen />,
                    //            isActive: location.pathname.includes("/projekt/lista"),
                    //          },
                    {
                        title: t("nav.worksheets"),
                        url: "/munkalap/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <NotebookText />,
                        isActive: location.pathname.includes("/munkalap/lista"),
                    },
                    {
                        title: t("nav.handover"),
                        url: "/atadas-atvetel/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <NotebookPen />,
                        isActive: location.pathname.includes(
                            "/atadas-atvetel/lista",
                        ),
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
                        isActive: location.pathname.includes("/arajanlat/"),
                    },
                    {
                        title: t("nav.invoices"),
                        url: "/szamla/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Receipt />,
                        isActive: location.pathname.includes("/szamla/"),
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
                        isActive: location.pathname.includes("/beszallito/"),
                    },
                    {
                        title: t("nav.purchase_invoices"),
                        url: "/bejovo-szamla/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <ReceiptText />,
                        isActive: location.pathname.includes("/bejovo-szamla/"),
                    },
                    {
                        title: t("nav.peppol_inbox"),
                        url: "/peppol-postafiok/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Inbox />,
                        isActive:
                            location.pathname.includes("/peppol-postafiok/"),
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
                        isActive: location.pathname.includes("/konyveles/"),
                    },
                    {
                        title: t("nav.bank_statements"),
                        url: "/bankkivonat/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Landmark />,
                        isActive: location.pathname.includes("/bankkivonat/"),
                    },
                    {
                        title: t("nav.vat_returns"),
                        url: "/afa-bevallas/lista",
                        private: true,
                        needActiveDatabase: true,
                        report: "vat_returns",
                        icon: <FileSpreadsheet />,
                        isActive: location.pathname.includes("/afa-bevallas/"),
                    },
                    {
                        title: t("nav.client_listing"),
                        url: "/afa-lista/ugyfel",
                        private: true,
                        needActiveDatabase: true,
                        report: "vat_listings",
                        icon: <Users />,
                        isActive:
                            location.pathname.includes("/afa-lista/ugyfel"),
                    },
                    {
                        title: t("nav.intra_listing"),
                        url: "/afa-lista/kozossegi",
                        private: true,
                        needActiveDatabase: true,
                        report: "vat_listings",
                        icon: <Globe />,
                        isActive: location.pathname.includes(
                            "/afa-lista/kozossegi",
                        ),
                    },
                    {
                        title: t("nav.icp"),
                        url: "/afa-lista/icp",
                        private: true,
                        needActiveDatabase: true,
                        report: "icp",
                        icon: <Globe />,
                        isActive: location.pathname.includes("/afa-lista/icp"),
                    },
                    {
                        title: t("nav.fiches_28150"),
                        url: "/fiche-28150",
                        private: true,
                        needActiveDatabase: true,
                        report: "fiches_28150",
                        icon: <FileUser />,
                        isActive: location.pathname.includes("/fiche-28150"),
                    },
                    {
                        title: t("nav.annual_accounts"),
                        url: "/eves-beszamolo",
                        private: true,
                        needActiveDatabase: true,
                        report: "annual_accounts",
                        icon: <Landmark />,
                        isActive: location.pathname.includes("/eves-beszamolo"),
                    },
                    {
                        title: t("nav.audit_file"),
                        url: "/auditfajl",
                        private: true,
                        needActiveDatabase: true,
                        report: "xaf",
                        icon: <FileDown />,
                        isActive: location.pathname.includes("/auditfajl"),
                    },
                    {
                        title: t("nav.kvk_filing"),
                        url: "/kvk-deponering",
                        private: true,
                        needActiveDatabase: true,
                        report: "kvk_filing",
                        icon: <Scale />,
                        isActive: location.pathname.includes("/kvk-deponering"),
                    },
                    {
                        title: t("nav.accounts"),
                        url: "/fokonyvi-szamla/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <ListTree />,
                        isActive:
                            location.pathname.includes("/fokonyvi-szamla/"),
                    },
                    {
                        title: t("nav.journals"),
                        url: "/naplo/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Notebook />,
                        isActive: location.pathname.includes("/naplo/"),
                    },
                    {
                        title: t("nav.fiscal_years"),
                        url: "/uzleti-ev/lista",
                        private: true,
                        needActiveDatabase: true,
                        icon: <CalendarRange />,
                        isActive: location.pathname.includes("/uzleti-ev/"),
                    },
                    {
                        title: t("nav.trial_balance"),
                        url: "/fokonyvi-kivonat",
                        private: true,
                        needActiveDatabase: true,
                        icon: <Scale />,
                        isActive:
                            location.pathname.includes("/fokonyvi-kivonat") ||
                            location.pathname.includes("/fokonyvi-karton"),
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
                        isActive: location.pathname === "/",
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
                        isActive: location.pathname.includes("/bejelentkezes"),
                    },
                    {
                        title: t("nav.register"),
                        url: "/regisztracio",
                        icon: <NotebookPen />,
                        publicOnly: true,
                        needActiveDatabase: false,
                        isActive: location.pathname.includes("/regisztracio"),
                    },
                    {
                        title: t("nav.settings"),
                        url: "/felhasznalo/beallitasok",
                        icon: <UserRoundCog />,
                        private: true,
                        needActiveDatabase: false,
                        isActive: location.pathname.includes(
                            "/felhasznalo/beallitasok",
                        ),
                    },
                    {
                        title: t("nav.logout"),
                        click: handleLogout,
                        icon: <LogOut />,
                        private: true,
                        needActiveDatabase: false,
                        isActive: false,
                    },
                ],
            },
        ],
    };
    return (
        <Sidebar
            onMouseEnter={() => setOpen(true)}
            onMouseLeave={() => setOpen(false)}
            collapsible={isMobile ? "offcanvas" : "icon"}
            {...props}
        >
            <SidebarHeader>{isLoggedIn ? <UserData /> : null}</SidebarHeader>
            <SidebarContent className="pb-10">
                {data.navMain.map((item) => {
                    const filteredItems = item.items.filter(
                        (item) =>
                            !(
                                (item.private && !isLoggedIn) ||
                                (item.publicOnly && isLoggedIn)
                            ) &&
                            (!item.needActiveDatabase ||
                                (item.needActiveDatabase &&
                                    hasActiveDatabase)) &&
                            // While the pack is unknown (loading or failed) the item
                            // shows; the server refuses what the pack lacks.
                            (item.report === undefined ||
                                companyPack === null ||
                                companyPack.reports.includes(item.report)),
                    );
                    return filteredItems.length === 0 ? null : (
                        <SidebarGroup key={item.title}>
                            <SidebarGroupLabel>{item.title}</SidebarGroupLabel>
                            <SidebarGroupContent>
                                <SidebarMenu>
                                    {filteredItems.map((item) => (
                                        <SidebarMenuItem key={item.title}>
                                            <SidebarMenuButton
                                                asChild
                                                isActive={item.isActive}
                                            >
                                                {item.url ? (
                                                    <Link
                                                        onClick={
                                                            mobileCloseOnClick
                                                        }
                                                        to={item.url}
                                                        key={item.title}
                                                    >
                                                        {item.icon
                                                            ? item.icon
                                                            : ""}
                                                        {item.title}
                                                    </Link>
                                                ) : typeof item.click ===
                                                  "function" ? (
                                                    <Button
                                                        key={item.title}
                                                        onClick={() => {
                                                            mobileCloseOnClick();
                                                            if (
                                                                typeof item.click ===
                                                                "function"
                                                            ) {
                                                                item.click();
                                                            }
                                                        }}
                                                        asChild
                                                        variant={"ghost"}
                                                    >
                                                        <div className="justify-start cursor-pointer">
                                                            {item.icon
                                                                ? item.icon
                                                                : ""}
                                                            {item.title}
                                                        </div>
                                                    </Button>
                                                ) : (
                                                    <span key={item.title}>
                                                        {item.title}
                                                    </span>
                                                )}
                                            </SidebarMenuButton>
                                        </SidebarMenuItem>
                                    ))}
                                </SidebarMenu>
                            </SidebarGroupContent>
                        </SidebarGroup>
                    );
                })}
                <SidebarGroup className="mb-3">
                    <SidebarGroupLabel>{t("common.theme")}</SidebarGroupLabel>
                    <SidebarGroupContent>
                        <ThemeToggle />
                    </SidebarGroupContent>
                </SidebarGroup>
                <SidebarGroup className="mb-3">
                    <SidebarGroupLabel>
                        {t("common.language")}
                    </SidebarGroupLabel>
                    <SidebarGroupContent>
                        <LanguageSelect />
                    </SidebarGroupContent>
                </SidebarGroup>
            </SidebarContent>
            <SidebarRail />
        </Sidebar>
    );
}
