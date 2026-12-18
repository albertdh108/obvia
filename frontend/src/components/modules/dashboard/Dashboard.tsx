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

import { Button } from "@/components/ui";
import { useAuth } from "@/hooks/use_auth";
import {
    BookOpen,
    Boxes,
    Database,
    FileText,
    HandCoins,
    HandPlatter,
    ListTodo,
    NotebookText,
    Package,
    Receipt,
    UsersRound,
    Warehouse,
} from "lucide-react";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { useNavigate } from "react-router";
import { useTranslation } from "react-i18next";
import type React from "react";
import type { Translation } from "@/i18n/locales/hu";
import { canOpen, useAccess } from "@/components/modules/access/lib/use_access";
import { DashboardTransitionNotice } from "@/components/modules/access/admin/TransitionNotice";

/** The shortcuts; each shows only when its page may be opened. */
const SHORTCUTS: {
    url: string;
    icon: React.ReactNode;
    title: `nav.${keyof Translation["nav"]}`;
    company: boolean;
}[] = [
    {
        url: "/adatbazis/lista",
        icon: <Database />,
        title: "nav.database",
        company: false,
    },
    {
        url: "/vevo/lista",
        icon: <UsersRound />,
        title: "nav.customers",
        company: true,
    },
    {
        url: "/raktar/lista",
        icon: <Warehouse />,
        title: "nav.warehouses",
        company: true,
    },
    {
        url: "/ado/lista",
        icon: <HandCoins />,
        title: "nav.taxes",
        company: true,
    },
    {
        url: "/termek/lista",
        icon: <Package />,
        title: "nav.products",
        company: true,
    },
    {
        url: "/raktarkeszlet/lista",
        icon: <Boxes />,
        title: "nav.stock",
        company: true,
    },
    {
        url: "/szolgaltatas/lista",
        icon: <HandPlatter />,
        title: "nav.services",
        company: true,
    },
    {
        url: "/feladat/lista",
        icon: <ListTodo />,
        title: "nav.tasks",
        company: true,
    },
    {
        url: "/munkalap/lista",
        icon: <NotebookText />,
        title: "nav.worksheets",
        company: true,
    },
    {
        url: "/arajanlat/lista",
        icon: <FileText />,
        title: "nav.quotes",
        company: true,
    },
    {
        url: "/szamla/lista",
        icon: <Receipt />,
        title: "nav.invoices",
        company: true,
    },
    {
        url: "/konyveles/lista",
        icon: <BookOpen />,
        title: "nav.accounting",
        company: true,
    },
];

export default function Dashboard() {
    const { t } = useTranslation();
    const { hasActiveDatabase } = useAuth();
    const access = useAccess();

    const navigate = useNavigate();
    return (
        <Card className={"max-w-3xl mx-auto"}>
            <CardHeader>
                <CardTitle>{t("nav.dashboard")}</CardTitle>
            </CardHeader>
            <CardContent className="text-center">
                <DashboardTransitionNotice />
                {SHORTCUTS.filter(({ url }) => canOpen(access, url)).map(
                    ({ url, icon, title, company }) => (
                        <Button
                            key={url}
                            onClick={() => navigate(url)}
                            disabled={company && !hasActiveDatabase}
                            variant={"outline"}
                            className="p-8 mb-5 w-full"
                        >
                            {icon} {t(title)}
                        </Button>
                    ),
                )}
            </CardContent>
        </Card>
    );
}
