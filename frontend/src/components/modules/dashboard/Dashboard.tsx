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

export default function Dashboard() {
    const { t } = useTranslation();
    const { hasActiveDatabase } = useAuth();

    const navigate = useNavigate();
    return (
        <Card className={"max-w-3xl mx-auto"}>
            <CardHeader>
                <CardTitle>{t("nav.dashboard")}</CardTitle>
            </CardHeader>
            <CardContent className="text-center">
                <Button
                    onClick={() => navigate("/adatbazis/lista")}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <Database /> {t("nav.database")}
                </Button>
                <Button
                    onClick={() => navigate("/vevo/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <UsersRound /> {t("nav.customers")}
                </Button>
                <Button
                    onClick={() => navigate("/raktar/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <Warehouse /> {t("nav.warehouses")}
                </Button>
                <Button
                    onClick={() => navigate("/ado/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <HandCoins /> {t("nav.taxes")}
                </Button>
                <Button
                    onClick={() => navigate("/termek/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <Package /> {t("nav.products")}
                </Button>
                <Button
                    onClick={() => navigate("/raktarkeszlet/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <Boxes /> {t("nav.stock")}
                </Button>
                <Button
                    onClick={() => navigate("/szolgaltatas/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <HandPlatter /> {t("nav.services")}
                </Button>
                <Button
                    onClick={() => navigate("/feladat/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <ListTodo /> {t("nav.tasks")}
                </Button>
                <Button
                    onClick={() => navigate("/munkalap/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <NotebookText /> {t("nav.worksheets")}
                </Button>
                <Button
                    onClick={() => navigate("/arajanlat/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <FileText /> {t("nav.quotes")}
                </Button>
                <Button
                    onClick={() => navigate("/szamla/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <Receipt /> {t("nav.invoices")}
                </Button>
                <Button
                    onClick={() => navigate("/konyveles/lista")}
                    disabled={!hasActiveDatabase}
                    variant={"outline"}
                    className="p-8 mb-5 w-full"
                >
                    <BookOpen /> {t("nav.accounting")}
                </Button>
            </CardContent>
        </Card>
    );
}
