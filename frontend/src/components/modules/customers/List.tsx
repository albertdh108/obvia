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

import {
    Popover,
    PopoverContent,
    PopoverTrigger,
} from "@/components/ui/popover.tsx";
import { Button, Input, Label } from "@/components/ui";
import {
    Eye,
    Funnel,
    MoreHorizontal,
    Pencil,
    Plus,
    Printer,
    Trash,
} from "lucide-react";
import {
    SortableTableHead,
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { Link } from "react-router";
import { useAppDispatch } from "@/store/hooks.ts";
import React, { useCallback, useEffect } from "react";
import { useDataDisplayCommon } from "@/hooks/use_data_display_common.ts";
import { Paginator } from "@/components/ui/pagination.tsx";
import {
    deleteItem,
    list,
    print,
} from "@/components/modules/customers/lib/slice.ts";
import { type CustomerResolvedList } from "@/components/modules/customers/lib/interface.ts";
import {
    formatDateLocal,
    openPopup,
    updateWindowWithPdfData,
} from "@/lib/utils.ts";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import Status from "./Status";
import Type from "./Type";
import { useAuth } from "@/hooks/use_auth";
import { ButtonGroup } from "@/components/ui/button-group";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useTranslation } from "react-i18next";
import { Can } from "@/components/modules/access/Can";

/** The contact list; with `role="supplier"` only the suppliers. */
export default function List({ role }: { role?: "supplier" } = {}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<CustomerResolvedList>([]);
    const { claims } = useAuth();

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
        filterSelect,
        totalPages,
        filterValue,
        setFilterValue,
    } = useDataDisplayCommon();

    const refresh = useCallback(async () => {
        const result = await dispatch(list({ query: rawQuery, role })).unwrap();

        handleApiResult(result, {
            onSuccess: ({ meta, data }) => {
                if (typeof meta !== "undefined") {
                    setPage(meta.page);
                    setLimit(meta.limit);
                    setTotal(meta.total);
                }
                if (typeof data !== "undefined") {
                    setData(data);
                }
            },
        });
    }, [dispatch, rawQuery, role, setLimit, setPage, setTotal]);

    const handleDelete = async (id: string) => {
        const result = await dispatch(deleteItem({ uuid: id })).unwrap();

        handleApiResult(result, {
            onSuccess: () => {
                refresh();
            },
        });
    };

    const handlePrint = (id: string) => {
        const handler = openPopup();

        if (!handler) {
            return;
        }

        dispatch(print({ uuid: id }))
            .unwrap()
            .then((result) => {
                handleApiResult(result, {
                    onSuccess: (data) => {
                        if (data !== null) {
                            updateWindowWithPdfData(handler, data);
                        } else {
                            handler.close();
                            return;
                        }
                    },
                    onError: () => {
                        handler.close();
                        return;
                    },
                });
            })
            .catch(() => {
                handler.close();
                return;
            });
    };

    useEffect(() => {
        refresh();
    }, [refresh]);

    return (
        <>
            <Card>
                <CardHeader>
                    <CardTitle>
                        {role === "supplier"
                            ? t("nav.suppliers")
                            : t("nav.customers")}
                    </CardTitle>
                </CardHeader>
                <CardContent>
                    <ButtonGroup
                        orientation="responsive"
                        className="ml-auto mb-5"
                    >
                        <Popover>
                            <PopoverTrigger asChild>
                                <Button variant="outline">
                                    {t("common.filter")} <Funnel />
                                </Button>
                            </PopoverTrigger>
                            <PopoverContent className="w-80">
                                <div className="grid gap-4">
                                    <div className="space-y-2">
                                        <h4 className="leading-none font-medium">
                                            {t("common.filter")}
                                        </h4>
                                        <p className="text-muted-foreground text-sm">
                                            {t("common.filter_hint")}
                                        </p>
                                    </div>
                                    <div className="grid gap-2">
                                        <div className="grid grid-cols-3 items-center gap-4">
                                            <Label htmlFor="name">
                                                {t("common.name")}
                                            </Label>
                                            <Input
                                                id="name"
                                                value={filterValue}
                                                onChange={(e) =>
                                                    setFilterValue(
                                                        e.target.value,
                                                    )
                                                }
                                                onBlur={(e) =>
                                                    filterSelect(
                                                        "name",
                                                        e.target.value,
                                                    )
                                                }
                                                className="col-span-2 h-8"
                                            />
                                        </div>
                                    </div>
                                </div>
                            </PopoverContent>
                        </Popover>
                        <Can module="contacts" action="create">
                            <Button
                                style={{ color: "green" }}
                                variant="outline"
                                asChild
                            >
                                <Link
                                    to={
                                        role === "supplier"
                                            ? "/vevo/letrehozas?role=supplier"
                                            : "/vevo/letrehozas"
                                    }
                                >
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
                                    field="name"
                                    orderBy={orderBy}
                                    order={order}
                                    onOrderSelect={orderSelect}
                                >
                                    {t("common.name")}
                                </SortableTableHead>
                                <SortableTableHead
                                    field="customer_type"
                                    orderBy={orderBy}
                                    order={order}
                                    onOrderSelect={orderSelect}
                                >
                                    {t("common.type")}
                                </SortableTableHead>
                                <TableHead>
                                    {t("customers.contact_name")}
                                </TableHead>
                                <TableHead>
                                    {t("common.email_address")}
                                </TableHead>
                                <TableHead>{t("common.phone")}</TableHead>
                                <SortableTableHead
                                    field="status"
                                    orderBy={orderBy}
                                    order={order}
                                    onOrderSelect={orderSelect}
                                >
                                    {t("common.status")}
                                </SortableTableHead>
                                <TableHead>{t("common.created_by")}</TableHead>
                                <SortableTableHead
                                    field="created_at"
                                    orderBy={orderBy}
                                    order={order}
                                    onOrderSelect={orderSelect}
                                >
                                    {t("common.created_at")}
                                </SortableTableHead>
                                <SortableTableHead
                                    field="updated_at"
                                    orderBy={orderBy}
                                    order={order}
                                    onOrderSelect={orderSelect}
                                >
                                    {t("common.updated_at")}
                                </SortableTableHead>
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
                                                side={"bottom"}
                                                align="start"
                                            >
                                                <DropdownMenuLabel>
                                                    {t("common.actions")}
                                                </DropdownMenuLabel>
                                                <Link
                                                    to={`/vevo/reszletek/${item.id}`}
                                                >
                                                    <DropdownMenuItem>
                                                        <Eye />{" "}
                                                        {t("common.details")}
                                                    </DropdownMenuItem>
                                                </Link>
                                                <Can
                                                    module="contacts"
                                                    action="update"
                                                >
                                                    <Link
                                                        to={`/vevo/modositas/${item.id}`}
                                                    >
                                                        <DropdownMenuItem>
                                                            <Pencil />{" "}
                                                            {t("common.edit")}
                                                        </DropdownMenuItem>
                                                    </Link>
                                                </Can>
                                                <DropdownMenuItem
                                                    className={"cursor-pointer"}
                                                    onClick={() =>
                                                        handlePrint(item.id)
                                                    }
                                                >
                                                    <Printer />{" "}
                                                    {t("common.print")}
                                                </DropdownMenuItem>
                                                <DropdownMenuSeparator />
                                                <Can
                                                    module="contacts"
                                                    action="delete"
                                                >
                                                    <DropdownMenuItem
                                                        className={
                                                            "cursor-pointer"
                                                        }
                                                        onClick={() =>
                                                            handleDelete(
                                                                item.id,
                                                            )
                                                        }
                                                    >
                                                        <Trash />{" "}
                                                        {t("common.delete")}
                                                    </DropdownMenuItem>
                                                </Can>
                                            </DropdownMenuContent>
                                        </DropdownMenu>
                                    </TableCell>
                                    <TableCell>{item.name}</TableCell>
                                    <TableCell>
                                        <Type type={item.customer_type} />
                                    </TableCell>
                                    <TableCell>
                                        {item.contact_name
                                            ? item.contact_name
                                            : "N/A"}
                                    </TableCell>
                                    <TableCell>{item.email ?? "N/A"}</TableCell>
                                    <TableCell>
                                        {item.phone_number
                                            ? item.phone_number
                                            : "N/A"}
                                    </TableCell>
                                    <TableCell>
                                        <Status status={item.status} />
                                    </TableCell>
                                    <TableCell>{item.created_by}</TableCell>
                                    <TableCell>
                                        {formatDateLocal(
                                            item.created_at,
                                            claims?.tz,
                                        )}
                                    </TableCell>
                                    <TableCell>
                                        {formatDateLocal(
                                            item.updated_at,
                                            claims?.tz,
                                        )}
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
        </>
    );
}
