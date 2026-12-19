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

import { useEffect, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import { useTranslation } from "react-i18next";
import {
    Check,
    ChevronDown,
    Landmark,
    LayoutGrid,
    LogOut,
    Menu,
    UserRound,
    UserRoundCog,
} from "lucide-react";
import { Button } from "@/components/ui";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
    Sheet,
    SheetContent,
    SheetHeader,
    SheetTitle,
    SheetTrigger,
} from "@/components/ui/sheet";
import { ThemeToggle } from "@/components/theme-toggle";
import { LanguageSelect } from "@/components/language-select";
import { useAuth } from "@/hooks/use_auth";
import { useAppDispatch, useAppSelector } from "@/store/hooks";
import type { RootState } from "@/store";
import { logoutAndRevokeRefreshToken } from "@/components/modules/auth/lib/slice";
import { list as listCompanies } from "@/components/modules/databases/lib/slice";
import { useActivateDatabase } from "@/hooks/use_activate_database";
import { encode_url_encoded_get_query } from "@/lib/get_query";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import { useAccess } from "@/components/modules/access/lib/use_access";
import { cn } from "@/lib/utils";
import {
    type AppDefinition,
    type AppItem,
    appById,
    appOfPath,
    isItemActive,
    menuEntries,
    visibleAppItems,
} from "@/components/apps";

const COMPANY_QUERY = encode_url_encoded_get_query({
    ordering: { order_by: "name", order: "asc" },
    paging: { page: 1, limit: 100 },
});

interface Company {
    id: string;
    name: string;
}

/** The active company, with the others to switch to. */
export function CompanySwitcher() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const activate = useActivateDatabase();
    const active = useAppSelector(
        (state: RootState) => state.auth.login.claims?.active_tenant ?? null,
    );
    const [companies, setCompanies] = useState<Company[]>([]);

    useEffect(() => {
        const request = dispatch(
            listCompanies({ query: COMPANY_QUERY, silent: true }),
        );
        request
            .unwrap()
            .then((result) => {
                if (result.kind === "success") {
                    setCompanies(
                        result.data.data.map(({ id, name }) => ({ id, name })),
                    );
                }
            })
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, active]);

    const current = companies.find((company) => company.id === active);
    const switchTo = async (id: string) => {
        if (await activate(id)) navigate("/vezerlopult");
    };
    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button
                    variant="ghost"
                    className="max-w-56"
                    data-testid="company-switcher"
                >
                    <Landmark />
                    <span className="truncate">
                        {current?.name ?? t("apps.no_company")}
                    </span>
                    <ChevronDown />
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
                <DropdownMenuLabel>{t("apps.company")}</DropdownMenuLabel>
                {companies.map((company) => (
                    <DropdownMenuItem
                        key={company.id}
                        onSelect={() => void switchTo(company.id)}
                    >
                        <Check
                            className={cn(
                                company.id === active ? "" : "invisible",
                            )}
                        />
                        {company.name}
                    </DropdownMenuItem>
                ))}
                <DropdownMenuSeparator />
                <DropdownMenuItem asChild>
                    <Link to="/adatbazis/lista">
                        {t("apps.manage_companies")}
                    </Link>
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}

/** The user's name, own settings and logout. */
export function UserMenu() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const user = useAppSelector((state: RootState) => state.auth.login.user);
    const name = [user?.first_name, user?.last_name]
        .filter((part) => part)
        .join(" ");
    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button
                    variant="ghost"
                    size="icon"
                    aria-label={t("apps.user_menu")}
                >
                    <UserRound />
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
                <DropdownMenuLabel>
                    <div>{name}</div>
                    <div className="text-xs font-normal text-muted-foreground">
                        {user?.email}
                    </div>
                </DropdownMenuLabel>
                <DropdownMenuSeparator />
                <DropdownMenuItem asChild>
                    <Link to="/felhasznalo/beallitasok">
                        <UserRoundCog />
                        {t("nav.my_account")}
                    </Link>
                </DropdownMenuItem>
                <DropdownMenuItem
                    onSelect={() =>
                        void dispatch(logoutAndRevokeRefreshToken())
                    }
                >
                    <LogOut />
                    {t("nav.logout")}
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}

function ItemLink({
    item,
    active,
    onClick,
    className,
}: {
    item: AppItem;
    active: boolean;
    onClick?: () => void;
    className?: string;
}) {
    const { t } = useTranslation();
    const Icon = item.icon;
    return (
        <Button
            asChild
            variant={active ? "secondary" : "ghost"}
            size="sm"
            className={className}
        >
            <Link
                to={item.url}
                onClick={onClick}
                aria-current={active ? "page" : undefined}
            >
                <Icon />
                {t(item.label)}
            </Link>
        </Button>
    );
}

/** The menu of the app on a wide screen: items and group dropdowns. */
function AppMenu({ items }: { items: AppItem[] }) {
    const { t } = useTranslation();
    const { pathname, search } = useLocation();
    return (
        <nav
            className="hidden items-center gap-1 md:flex"
            data-testid="app-menu"
        >
            {menuEntries(items).map((entry) =>
                entry.kind === "item" ? (
                    <ItemLink
                        key={entry.item.url}
                        item={entry.item}
                        active={isItemActive(entry.item, pathname, search)}
                    />
                ) : (
                    <DropdownMenu key={entry.label}>
                        <DropdownMenuTrigger asChild>
                            <Button
                                variant={
                                    entry.items.some((item) =>
                                        isItemActive(item, pathname, search),
                                    )
                                        ? "secondary"
                                        : "ghost"
                                }
                                size="sm"
                            >
                                {t(entry.label)}
                                <ChevronDown />
                            </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent>
                            {entry.items.map((item) => {
                                const Icon = item.icon;
                                return (
                                    <DropdownMenuItem key={item.url} asChild>
                                        <Link to={item.url}>
                                            <Icon />
                                            {t(item.label)}
                                        </Link>
                                    </DropdownMenuItem>
                                );
                            })}
                        </DropdownMenuContent>
                    </DropdownMenu>
                ),
            )}
        </nav>
    );
}

/** The menu of the app on a small screen: a button that opens a panel. */
function MobileMenu({
    app,
    items,
    loggedIn,
}: {
    app: AppDefinition | null;
    items: AppItem[];
    loggedIn: boolean;
}) {
    const { t } = useTranslation();
    const { pathname, search } = useLocation();
    const [open, setOpen] = useState(false);
    const close = () => setOpen(false);
    return (
        <Sheet open={open} onOpenChange={setOpen}>
            <SheetTrigger asChild>
                <Button
                    variant="ghost"
                    size="icon"
                    className="md:hidden"
                    aria-label={t("apps.menu")}
                >
                    <Menu />
                </Button>
            </SheetTrigger>
            <SheetContent side="left" className="w-72">
                <SheetHeader>
                    <SheetTitle>
                        {app ? t(app.label) : t("apps.menu")}
                    </SheetTitle>
                </SheetHeader>
                <nav className="flex flex-col gap-1 px-4">
                    {items.map((item) => (
                        <ItemLink
                            key={item.url}
                            item={item}
                            active={isItemActive(item, pathname, search)}
                            onClick={close}
                            className="justify-start"
                        />
                    ))}
                </nav>
                <div className="flex flex-col gap-3 px-4 pb-4">
                    {loggedIn ? <CompanySwitcher /> : null}
                    <LanguageSelect />
                    <ThemeToggle />
                </div>
            </SheetContent>
        </Sheet>
    );
}

/**
 * The bar above every page: back to the apps, the name and menu of the
 * app the page belongs to, then the company, language, theme and user.
 */
export function TopBar() {
    const { t } = useTranslation();
    const { pathname, search } = useLocation();
    const { isLoggedIn, hasActiveDatabase } = useAuth();
    const companyPack = useCompanyPack();
    const access = useAccess();
    const appId = isLoggedIn ? appOfPath(pathname, search) : null;
    const app = appId === null ? null : appById(appId);
    const items =
        app === null
            ? []
            : visibleAppItems(app, {
                  isLoggedIn,
                  hasActiveDatabase,
                  companyPack,
                  access,
              });
    return (
        <header
            className="sticky top-0 z-30 flex h-14 shrink-0 items-center gap-2 border-b bg-background px-4"
            data-testid="top-bar"
        >
            {app !== null ? (
                <MobileMenu app={app} items={items} loggedIn={isLoggedIn} />
            ) : null}
            <Button asChild variant="ghost" size="sm">
                <Link to={isLoggedIn ? "/vezerlopult" : "/"}>
                    <LayoutGrid />
                    <span className="hidden sm:inline">{t("apps.button")}</span>
                </Link>
            </Button>
            {app !== null ? (
                <span
                    className="mr-2 font-semibold whitespace-nowrap"
                    data-testid="app-name"
                >
                    {t(app.label)}
                </span>
            ) : null}
            {app !== null ? <AppMenu items={items} /> : null}
            <div className="ml-auto flex items-center gap-1">
                <div
                    className={cn(
                        "items-center gap-1",
                        app !== null ? "hidden md:flex" : "flex",
                    )}
                >
                    {isLoggedIn ? <CompanySwitcher /> : null}
                    <LanguageSelect className="w-auto" />
                    <ThemeToggle className="w-9" variant="ghost" />
                </div>
                {isLoggedIn ? (
                    <UserMenu />
                ) : (
                    <>
                        <Button asChild variant="ghost" size="sm">
                            <Link to="/bejelentkezes">{t("nav.login")}</Link>
                        </Button>
                        <Button asChild size="sm">
                            <Link to="/regisztracio">{t("nav.register")}</Link>
                        </Button>
                    </>
                )}
            </div>
        </header>
    );
}
