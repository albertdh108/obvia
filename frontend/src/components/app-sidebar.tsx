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

import { ThemeToggle } from "@/components/theme-toggle";
import { LanguageSelect } from "@/components/language-select";
import { useTranslation } from "react-i18next";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import { navigation, visibleItems } from "@/components/navigation";
import { useAccess } from "@/components/modules/access/lib/use_access";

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
    const data = navigation(t, location.pathname, handleLogout);
    const access = useAccess();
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
                    const filteredItems = visibleItems(item, {
                        isLoggedIn,
                        hasActiveDatabase,
                        companyPack,
                        access,
                    });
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
