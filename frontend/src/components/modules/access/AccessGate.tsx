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

import type { ReactNode } from "react";
import { Link, useLocation } from "react-router";
import { useTranslation } from "react-i18next";
import { ShieldOff } from "lucide-react";
import { Button } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { canOpen, useAccess } from "./lib/use_access";
import { moduleActive, pageApp } from "./lib/modules";
import { pagePermission } from "./lib/permissions";

/**
 * The page shown instead of a page the user may not open; `inactive`: the
 * app of the page is not active for the company (ADR 0017).
 */
export function NoAccess({ inactive = false }: { inactive?: boolean }) {
    const { t } = useTranslation();
    return (
        <Card className="max-w-xl mx-auto" data-testid="no-access">
            <CardHeader>
                <CardTitle className="flex items-center gap-2">
                    <ShieldOff />{" "}
                    {inactive
                        ? t("modules.inactive_title")
                        : t("access.no_access_title")}
                </CardTitle>
            </CardHeader>
            <CardContent className="space-y-4">
                <p data-testid={inactive ? "module-inactive" : undefined}>
                    {inactive
                        ? t("modules.inactive_text")
                        : t("access.no_access_text")}
                </p>
                <Button variant="outline" asChild>
                    <Link to="/vezerlopult">{t("access.back")}</Link>
                </Button>
            </CardContent>
        </Card>
    );
}

/**
 * A page opens only with its permission (from the one map): otherwise the
 * "no access" page, instead of an empty list and an error message.
 */
export function AccessGate({ children }: { children: ReactNode }) {
    const { t } = useTranslation();
    const access = useAccess();
    const { pathname } = useLocation();
    const app = pageApp(pathname);
    if (app !== undefined && !moduleActive(access, app)) {
        return <NoAccess inactive />;
    }
    if (canOpen(access, pathname)) return children;
    if (access.status === "loading") return <div>{t("common.loading")}</div>;
    const module = pagePermission(pathname)?.module;
    const inactive =
        module !== undefined &&
        access.data?.hidden_modules?.includes(module) === true;
    return <NoAccess inactive={inactive} />;
}
