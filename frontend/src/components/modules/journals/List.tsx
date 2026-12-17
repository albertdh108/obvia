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
import { BookPlus, MoreHorizontal, Pencil, Plus, Trash } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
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
import { useAppDispatch } from "@/store/hooks.ts";
import { create_defaults, deleteItem, list } from "./lib/slice";
import type { Journal } from "./lib/schemas";
import { journalTypeLabel } from "./journal_type";
import { Can } from "@/components/modules/access/Can";

export default function List() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<Journal[]>([]);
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
        defaultOrderBy: "code",
        defaultOrder: "asc",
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

    const handleCreateDefaults = () => {
        dispatch(create_defaults({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => {
                        toast.add({
                            type: "success",
                            title: t("journals.defaults_created"),
                        });
                        refresh();
                    },
                }),
            )
            .catch(() => undefined);
    };

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.journals")}</CardTitle>
            </CardHeader>
            <CardContent>
                <ButtonGroup orientation="responsive" className="ml-auto mb-5">
                    <Can module="journals" action="administer">
                        <Button
                            variant="outline"
                            onClick={handleCreateDefaults}
                        >
                            {t("journals.create_defaults")} <BookPlus />
                        </Button>
                    </Can>
                    <Can module="journals" action="create">
                        <Button
                            style={{ color: "green" }}
                            variant="outline"
                            asChild
                        >
                            <Link to="/naplo/letrehozas">
                                {t("common.new")} <Plus color="green" />
                            </Link>
                        </Button>
                    </Can>
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead />
                            <SortableTableHead
                                field="code"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("journals.code")}
                            </SortableTableHead>
                            <SortableTableHead
                                field="name"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("common.name")}
                            </SortableTableHead>
                            <TableHead>{t("common.type")}</TableHead>
                            <TableHead>{t("journals.account")}</TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.map((item) => (
                            <TableRow key={item.id}>
                                <TableCell>
                                    <DropdownMenu>
                                        <DropdownMenuTrigger asChild>
                                            <Button
                                                variant="ghost"
                                                className="h-8 w-8 p-0"
                                            >
                                                <span className="sr-only">
                                                    {t("common.open_menu")}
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
                                            <Can
                                                module="journals"
                                                action="update"
                                            >
                                                <Link
                                                    to={`/naplo/modositas/${item.id}`}
                                                >
                                                    <DropdownMenuItem>
                                                        <Pencil />{" "}
                                                        {t("common.edit")}
                                                    </DropdownMenuItem>
                                                </Link>
                                            </Can>
                                            <DropdownMenuSeparator />
                                            <Can
                                                module="journals"
                                                action="delete"
                                            >
                                                <DropdownMenuItem
                                                    className="cursor-pointer"
                                                    onClick={() =>
                                                        handleDelete(item.id)
                                                    }
                                                >
                                                    <Trash />{" "}
                                                    {t("common.delete")}
                                                </DropdownMenuItem>
                                            </Can>
                                        </DropdownMenuContent>
                                    </DropdownMenu>
                                </TableCell>
                                <TableCell className="font-mono">
                                    {item.code}
                                </TableCell>
                                <TableCell>{item.name}</TableCell>
                                <TableCell>
                                    {journalTypeLabel(t, item.journal_type)}
                                </TableCell>
                                <TableCell>
                                    {item.account_code
                                        ? `${item.account_code} ${item.account_name ?? ""}`
                                        : ""}
                                    {item.iban ? (
                                        <div className="font-mono text-xs text-muted-foreground">
                                            {item.iban}
                                        </div>
                                    ) : null}
                                </TableCell>
                                <TableCell>
                                    <Badge
                                        variant={
                                            item.is_active
                                                ? "default"
                                                : "secondary"
                                        }
                                    >
                                        {item.is_active
                                            ? t("common.active")
                                            : t("common.inactive")}
                                    </Badge>
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
                <Paginator
                    page={page}
                    totalPages={totalPages}
                    onPageChange={paginatorSelect}
                />
            </CardContent>
        </Card>
    );
}
