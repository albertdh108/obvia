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
import { Plus } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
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
import { useDataDisplayCommon } from "@/hooks/use_data_display_common.ts";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { Can } from "@/components/modules/access/Can";
import { listOrders } from "./lib/api";
import {
    type OrderMenu,
    ORDER_ROUTE,
    menuQuery,
    orderLink,
} from "./lib/helpers";
import type { OrderHead } from "./lib/schemas";
import { BillingStatus, PurchaseStatus, ReceiptStatus } from "./Status";

const TITLES = {
    rfq: "nav.rfqs",
    order: "nav.purchase_orders",
    to_bill: "nav.purchase_to_bill",
} as const;

/**
 * The Requests for Quotation, the Purchase Orders, or the orders Waiting
 * Bills (Odoo Purchase > Orders, and Orders > To Bill).
 */
export function OrderList({ menu }: { menu: OrderMenu }) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<OrderHead[]>([]);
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
    } = useDataDisplayCommon({ defaultOrderBy: "", defaultOrder: "desc" });

    const refresh = useCallback(() => {
        dispatch(listOrders({ query: menuQuery(menu, rawQuery) }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ meta, data }) => {
                        if (meta) {
                            setPage(meta.page);
                            setLimit(meta.limit);
                            setTotal(meta.total);
                        }
                        setData(data ?? []);
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, menu, rawQuery, setLimit, setPage, setTotal]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    const sortable = (field: string, label: string) => (
        <SortableTableHead
            field={field}
            orderBy={orderBy}
            order={order}
            onOrderSelect={orderSelect}
        >
            {label}
        </SortableTableHead>
    );

    return (
        <Card>
            <CardHeader className="flex flex-row items-center justify-between">
                <CardTitle>{t(TITLES[menu])}</CardTitle>
                {menu === "rfq" ? (
                    <Can module="purchase_orders" action="create">
                        <Button asChild>
                            <Link to={`${ORDER_ROUTE}/letrehozas`}>
                                <Plus />
                                {t("purchase_orders.new")}
                            </Link>
                        </Button>
                    </Can>
                ) : null}
            </CardHeader>
            <CardContent>
                <Table>
                    <TableHeader>
                        <TableRow>
                            {sortable(
                                "display_number",
                                t("purchase_orders.number"),
                            )}
                            {sortable(
                                "order_date",
                                t("purchase_orders.order_date"),
                            )}
                            {sortable(
                                "supplier_name",
                                t("purchase_orders.supplier"),
                            )}
                            <TableHead>
                                {t("purchase_orders.vendor_reference")}
                            </TableHead>
                            {sortable(
                                "planned_date",
                                t("purchase_orders.planned_date"),
                            )}
                            {sortable("total", t("purchase_orders.total"))}
                            <TableHead>{t("common.status")}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.length === 0 ? (
                            <TableRow>
                                <TableCell
                                    colSpan={7}
                                    className="text-muted-foreground"
                                >
                                    {t("purchase_orders.nothing")}
                                </TableCell>
                            </TableRow>
                        ) : null}
                        {data.map((item) => (
                            <TableRow
                                key={item.id}
                                data-testid="purchase-order-row"
                            >
                                <TableCell className="font-mono">
                                    <Link
                                        className="underline"
                                        to={orderLink(item.id)}
                                    >
                                        {item.display_number}
                                    </Link>
                                </TableCell>
                                <TableCell>
                                    {formatDate(item.order_date)}
                                </TableCell>
                                <TableCell>{item.supplier_name}</TableCell>
                                <TableCell>{item.vendor_reference}</TableCell>
                                <TableCell>
                                    {formatDate(item.planned_date)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(item.total)}
                                </TableCell>
                                <TableCell className="space-x-1">
                                    <PurchaseStatus status={item.status} />
                                    <ReceiptStatus
                                        status={item.receipt_status ?? null}
                                    />
                                    <BillingStatus
                                        status={item.billing_status}
                                    />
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
