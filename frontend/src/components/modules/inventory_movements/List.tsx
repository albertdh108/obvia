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

import React, { useCallback, useEffect } from "react";
import { NavLink } from "react-router";
import { useAppDispatch } from "@/store/hooks.ts";
import {
    deleteItem,
    list,
    print,
} from "@/components/modules/inventory_movements/lib/slice.ts";
import type { InventoryMovementResolvedList } from "@/components/modules/inventory_movements/lib/interface.ts";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import {
    SortableTableHead,
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { Button } from "@/components/ui";
import { Paginator } from "@/components/ui/pagination.tsx";
import { useDataDisplayCommon } from "@/hooks/use_data_display_common.ts";
import { Eye, MoreHorizontal, Plus, Trash, Printer } from "lucide-react";
import {
    formatDateLocal,
    formatNumber,
    openPopup,
    updateWindowWithPdfData,
} from "@/lib/utils.ts";
import { useParams } from "react-router";
import { Link } from "react-router";
import { Link as LinkIcon } from "lucide-react";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import type { GetQuery } from "@/lib/get_query";
import { useAuth } from "@/hooks/use_auth";
import MovementType from "@/components/modules/inventory_movements/MovementType";
import { ButtonGroup } from "@/components/ui/button-group";
import { useTranslation } from "react-i18next";
import { useCan } from "@/components/modules/access/lib/use_access";
import { Can } from "@/components/modules/access/Can";

export default function InventoryMovementsList() {
    const { t } = useTranslation();
    // The price of a movement is its cost: only for who may see purchase
    // invoices (decision 26); the server leaves it out for the others.
    const showCost = useCan("purchase_invoices", "view");
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<InventoryMovementResolvedList>([]);
    const params = useParams();
    const routeInventoryId = React.useMemo(
        () => params["inventoryId"] ?? "",
        [params],
    );
    const { claims } = useAuth();

    const updateSpecialQueryParams = useCallback((parsedQuery: GetQuery) => {
        console.log(parsedQuery);
    }, []);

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
        updateSpecialQueryParams,
        defaultOrderBy: "created_at",
    });

    const refresh = useCallback(() => {
        dispatch(list({ inventoryId: routeInventoryId, query: rawQuery }))
            .unwrap()
            .then((result) => {
                handleApiResult(result, {
                    onSuccess: ({ data, meta }) => {
                        if (data && meta) {
                            setPage(meta.page);
                            setLimit(meta.limit);
                            setTotal(meta.total);
                            setData(data);
                        }
                    },
                });
            })
            .catch(() => undefined);
    }, [dispatch, rawQuery, setPage, setLimit, setTotal, routeInventoryId]);

    const handleDelete = (id: string) => {
        dispatch(deleteItem({ uuid: id }))
            .unwrap()
            .then((result) => {
                handleApiResult(result, { onSuccess: refresh });
            })
            .catch(() => undefined);
    };

    const handlePrint = async (id: string) => {
        const handler = openPopup();

        if (!handler) {
            return;
        }

        try {
            const result = await dispatch(print({ uuid: id })).unwrap();
            if (result.kind !== "success" || result.data === null) {
                handler.close();
                return;
            }
            updateWindowWithPdfData(handler, result.data);
        } catch {
            handler.close();
        }
    };

    useEffect(() => {
        refresh();
    }, [refresh]);

    return (
        <>
            <Card>
                <CardHeader>
                    <CardTitle>{t("inventory_movements.title_list")}</CardTitle>
                </CardHeader>
                <CardContent>
                    <ButtonGroup
                        orientation="responsive"
                        className="ml-auto mb-5"
                    >
                        <Can module="stock" action="create">
                            <Button
                                style={{ color: "green" }}
                                variant="outline"
                                asChild
                            >
                                <Link
                                    to={`/raktarkeszlet-mozgas/letrehozas/${routeInventoryId}`}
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
                                    field="movement_type"
                                    orderBy={orderBy}
                                    order={order}
                                    onOrderSelect={orderSelect}
                                >
                                    {t("common.type")}
                                </SortableTableHead>
                                <SortableTableHead
                                    field="quantity"
                                    orderBy={orderBy}
                                    order={order}
                                    onOrderSelect={orderSelect}
                                >
                                    {t("common.quantity")}
                                </SortableTableHead>
                                {showCost && (
                                    <>
                                        <SortableTableHead
                                            field="unit_price"
                                            orderBy={orderBy}
                                            order={order}
                                            onOrderSelect={orderSelect}
                                        >
                                            {t(
                                                "inventory_movements.unit_price",
                                            )}
                                        </SortableTableHead>
                                        <SortableTableHead
                                            field="total_price"
                                            orderBy={orderBy}
                                            order={order}
                                            onOrderSelect={orderSelect}
                                        >
                                            {t("inventory_movements.amount")}
                                        </SortableTableHead>
                                    </>
                                )}
                                <TableHead>{t("entity.tax")}</TableHead>
                                <SortableTableHead
                                    field="movement_date"
                                    orderBy={orderBy}
                                    order={order}
                                    onOrderSelect={orderSelect}
                                >
                                    {t("inventory_movements.movement_date")}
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
                                                    to={`/raktarkeszlet-mozgas/reszletek/${item.id}`}
                                                >
                                                    <DropdownMenuItem>
                                                        <Eye />{" "}
                                                        {t("common.details")}
                                                    </DropdownMenuItem>
                                                </Link>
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
                                                    module="stock"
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
                                    <TableCell>
                                        <MovementType
                                            movementType={item.movement_type}
                                        />
                                    </TableCell>
                                    <TableCell>
                                        {parseFloat(item.quantity)
                                            ? Math.abs(
                                                  parseFloat(item.quantity),
                                              )
                                            : "N/A"}
                                    </TableCell>
                                    {showCost && (
                                        <>
                                            <TableCell>
                                                {item.unit_price
                                                    ? formatNumber(
                                                          item.unit_price,
                                                      )
                                                    : "N/A"}
                                            </TableCell>
                                            <TableCell>
                                                {item.total_price
                                                    ? formatNumber(
                                                          item.total_price,
                                                      )
                                                    : "N/A"}
                                            </TableCell>
                                        </>
                                    )}
                                    <TableCell>
                                        <NavLink
                                            to={`/ado/reszletek/${item.tax_id}`}
                                        >
                                            {item.tax}{" "}
                                            <LinkIcon
                                                size={15}
                                                className="inline"
                                            />
                                        </NavLink>
                                    </TableCell>
                                    <TableCell>
                                        {formatDateLocal(
                                            item.movement_date,
                                            claims?.tz,
                                        )}
                                    </TableCell>
                                    <TableCell>{item.created_by}</TableCell>
                                    <TableCell>
                                        {formatDateLocal(
                                            item.created_at,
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
