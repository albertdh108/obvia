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

import React, { useCallback, useEffect } from "react";
import { Link } from "react-router";
import { Lock, MoreHorizontal, Pencil, Plus, Trash } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Badge } from "@/components/ui/badge";
import { ButtonGroup } from "@/components/ui/button-group";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx";
import { Paginator } from "@/components/ui/pagination.tsx";
import {
    SortableTableHead,
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { toast } from "@/components/ui/toast-lib";
import { useDataDisplayCommon } from "@/hooks/use_data_display_common.ts";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { useAppDispatch } from "@/store/hooks.ts";
import { close, deleteItem, list } from "./lib/slice";
import type { FiscalYear } from "./lib/schemas";

export default function List() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<FiscalYear[]>([]);
    const [closing, setClosing] = React.useState<FiscalYear | null>(null);
    const {
        rawQuery,
        page,
        setPage,
        setLimit,
        setTotal,
        orderBy,
        order,
        paginatorSelect,
        orderSelect,
        totalPages,
    } = useDataDisplayCommon({
        defaultOrderBy: "start_date",
        defaultOrder: "desc",
    });

    const refresh = useCallback(() => {
        dispatch(list({ query: rawQuery }))
            .unwrap()
            .then((result) => {
                handleApiResult(result, {
                    onSuccess: ({ meta, data }) => {
                        if (meta) {
                            setPage(meta.page);
                            setLimit(meta.limit);
                            setTotal(meta.total);
                        }
                        if (data) setData(data);
                    },
                });
            })
            .catch(() => undefined);
    }, [dispatch, rawQuery, setLimit, setPage, setTotal]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    const handleDelete = (id: string) => {
        dispatch(deleteItem({ uuid: id }))
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: refresh }))
            .catch(() => undefined);
    };

    const handleClose = (year: FiscalYear) => {
        setClosing(null);
        dispatch(close({ id: year.id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => {
                        toast.add({
                            type: "success",
                            title: t("fiscal_years.closed_message"),
                        });
                        refresh();
                    },
                }),
            )
            .catch(() => undefined);
    };

    return (
        <>
            <AlertDialog open={closing !== null}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("fiscal_years.close_confirm_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            <span className="font-bold">{closing?.name}</span>{" "}
                            {t("fiscal_years.close_confirm_text")}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setClosing(null)}>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction
                            onClick={() => closing && handleClose(closing)}
                        >
                            {t("fiscal_years.close")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <Card>
                <CardHeader>
                    <CardTitle>{t("nav.fiscal_years")}</CardTitle>
                </CardHeader>
                <CardContent>
                    <ButtonGroup
                        orientation="responsive"
                        className="ml-auto mb-5"
                    >
                        <Button
                            style={{ color: "green" }}
                            variant="outline"
                            asChild
                        >
                            <Link to="/uzleti-ev/letrehozas">
                                {t("common.new")} <Plus color="green" />
                            </Link>
                        </Button>
                    </ButtonGroup>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead />
                                <SortableTableHead
                                    field="name"
                                    orderBy={orderBy}
                                    order={order}
                                    onOrderSelect={orderSelect}
                                >
                                    {t("common.name")}
                                </SortableTableHead>
                                <SortableTableHead
                                    field="start_date"
                                    orderBy={orderBy}
                                    order={order}
                                    onOrderSelect={orderSelect}
                                >
                                    {t("fiscal_years.start_date")}
                                </SortableTableHead>
                                <TableHead>
                                    {t("fiscal_years.end_date")}
                                </TableHead>
                                <TableHead>{t("common.status")}</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {data.map((item) => {
                                const open = item.status === "open";
                                return (
                                    <TableRow key={item.id}>
                                        <TableCell>
                                            <DropdownMenu>
                                                <DropdownMenuTrigger asChild>
                                                    <Button
                                                        variant="ghost"
                                                        className="h-8 w-8 p-0"
                                                    >
                                                        <span className="sr-only">
                                                            {t(
                                                                "common.open_menu",
                                                            )}
                                                        </span>
                                                        <MoreHorizontal />
                                                    </Button>
                                                </DropdownMenuTrigger>
                                                <DropdownMenuContent
                                                    side="bottom"
                                                    align="start"
                                                >
                                                    <DropdownMenuLabel>
                                                        {t("common.actions")}
                                                    </DropdownMenuLabel>
                                                    {open ? (
                                                        <>
                                                            <Link
                                                                to={`/uzleti-ev/modositas/${item.id}`}
                                                            >
                                                                <DropdownMenuItem>
                                                                    <Pencil />{" "}
                                                                    {t(
                                                                        "common.edit",
                                                                    )}
                                                                </DropdownMenuItem>
                                                            </Link>
                                                            <DropdownMenuItem
                                                                className="cursor-pointer"
                                                                onClick={() =>
                                                                    setClosing(
                                                                        item,
                                                                    )
                                                                }
                                                            >
                                                                <Lock />{" "}
                                                                {t(
                                                                    "fiscal_years.close",
                                                                )}
                                                            </DropdownMenuItem>
                                                            <DropdownMenuSeparator />
                                                            <DropdownMenuItem
                                                                className="cursor-pointer"
                                                                onClick={() =>
                                                                    handleDelete(
                                                                        item.id,
                                                                    )
                                                                }
                                                            >
                                                                <Trash />{" "}
                                                                {t(
                                                                    "common.delete",
                                                                )}
                                                            </DropdownMenuItem>
                                                        </>
                                                    ) : null}
                                                </DropdownMenuContent>
                                            </DropdownMenu>
                                        </TableCell>
                                        <TableCell>{item.name}</TableCell>
                                        <TableCell>
                                            {formatDate(item.start_date)}
                                        </TableCell>
                                        <TableCell>
                                            {formatDate(item.end_date)}
                                        </TableCell>
                                        <TableCell>
                                            <Badge
                                                variant={
                                                    open
                                                        ? "default"
                                                        : "secondary"
                                                }
                                            >
                                                {open
                                                    ? t("fiscal_years.open")
                                                    : t("fiscal_years.closed")}
                                            </Badge>
                                        </TableCell>
                                    </TableRow>
                                );
                            })}
                        </TableBody>
                    </Table>
                    <Paginator
                        page={page}
                        totalPages={totalPages}
                        onPageChange={paginatorSelect}
                    />
                </CardContent>
            </Card>
        </>
    );
}
