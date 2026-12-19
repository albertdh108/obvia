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

import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { useAuth } from "@/hooks/use_auth";
import { useAccess } from "@/components/modules/access/lib/use_access";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import {
    type MenuContext,
    visibleAppItems,
    visibleApps,
} from "@/components/apps";
import { Todo } from "./Todo";

/** The tiles of the apps the user may open; each opens its first page. */
export function AppTiles({ context }: { context: MenuContext }) {
    const { t } = useTranslation();
    return (
        <div
            className="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-5"
            data-testid="app-tiles"
        >
            {visibleApps(context).map((app) => {
                const Icon = app.icon;
                // visibleApps keeps only apps with a page of their own.
                const first = visibleAppItems(app, context).find(
                    (item) => item.link !== true,
                );
                if (first === undefined) return null;
                return (
                    <Link
                        key={app.id}
                        to={first.url}
                        className="flex flex-col items-center gap-3 rounded-xl border bg-card p-5 text-center text-sm font-medium shadow-xs transition-colors hover:bg-accent hover:text-accent-foreground"
                    >
                        <span className="flex size-12 items-center justify-center rounded-lg bg-primary/10 text-primary">
                            <Icon className="size-6" />
                        </span>
                        {t(app.label)}
                    </Link>
                );
            })}
        </div>
    );
}

/** The start page: the apps, then what waits. */
export default function Dashboard() {
    const { t } = useTranslation();
    const { isLoggedIn, hasActiveDatabase } = useAuth();
    const companyPack = useCompanyPack();
    const access = useAccess();
    return (
        <div className="mx-auto flex max-w-5xl flex-col gap-8">
            <h1 className="sr-only">{t("apps.title")}</h1>
            <AppTiles
                context={{ isLoggedIn, hasActiveDatabase, companyPack, access }}
            />
            <div className="max-w-xl">
                <Todo />
            </div>
        </div>
    );
}
