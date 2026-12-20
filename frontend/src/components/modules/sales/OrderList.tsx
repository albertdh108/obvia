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
import { Link, useNavigate } from "react-router";
import { FileText, Funnel, Plus } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, Label } from "@/components/ui";
import { ButtonGroup } from "@/components/ui/button-group";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { Paginator } from "@/components/ui/pagination.tsx";
import {
    Popover,
    PopoverContent,
    PopoverTrigger,
} from "@/components/ui/popover.tsx";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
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
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectCustomers } from "@/components/modules/customers/lib/slice";
import { Can } from "@/components/modules/access/Can";
import type { OrderSummary } from "./lib/schemas";
import { listOrders, orderToInvoice } from "./lib/slice";
import { orderListQuery } from "./lib/orders";
import { DOCUMENT_ROUTE } from "./document_helpers";
import { DeliveryStatus, InvoiceStatus, OrderStatus } from "./DocumentStatus";
import { openDocumentPdf } from "./print";

const STATUSES = ["draft", "confirmed", "done", "cancelled"] as const;

/** The orders; `toInvoice`: only those with something to invoice. */
export function OrderList({ toInvoice = false }: { toInvoice?: boolean }) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const route = DOCUMENT_ROUTE.order;
    const [data, setData] = React.useState<OrderSummary[]>([]);
    const customers = useSelectOptions(
        useCallback(() => dispatch(selectCustomers({})).unwrap(), [dispatch]),
    );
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
        filterBy,
        filterValue,
    } = useDataDisplayCommon({
        defaultOrderBy: "display_number",
        defaultOrder: "desc",
    });

    const refresh = useCallback(() => {
        dispatch(listOrders({ query: orderListQuery(rawQuery, toInvoice) }))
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
    }, [dispatch, rawQuery, toInvoice, setLimit, setPage, setTotal]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    const handleInvoice = async (id: string) => {
        const result = await dispatch(orderToInvoice({ id })).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data: created }) => {
                toast.add({ type: "success", title: t("orders.invoiced") });
                navigate(`${DOCUMENT_ROUTE.invoice}/modositas/${created.id}`);
            },
        });
    };

    return (
        <Card>
            <CardHeader>
                <CardTitle>
                    {toInvoice ? t("nav.to_invoice") : t("nav.orders")}
                </CardTitle>
            </CardHeader>
            <CardContent>
                <ButtonGroup orientation="responsive" className="ml-auto mb-5">
                    {toInvoice ? null : (
                        <Popover>
                            <PopoverTrigger asChild>
                                <Button variant="outline">
                                    {t("common.filter")} <Funnel />
                                </Button>
                            </PopoverTrigger>
                            <PopoverContent className="w-80">
                                <div className="grid grid-cols-3 items-center gap-4">
                                    <Label htmlFor="filter_status">
                                        {t("common.status")}
                                    </Label>
                                    <Select
                                        value={
                                            filterBy === "status"
                                                ? filterValue
                                                : ""
                                        }
                                        onValueChange={(value) =>
                                            filterSelect("status", value)
                                        }
                                    >
                                        <SelectTrigger
                                            id="filter_status"
                                            className="col-span-2 h-8 w-full"
                                        >
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {STATUSES.map((status) => (
                                                <SelectItem
                                                    key={status}
                                                    value={status}
                                                >
                                                    {t(
                                                        `orders.status.${status}`,
                                                    )}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                    <Label htmlFor="filter_customer">
                                        {t("sales.customer")}
                                    </Label>
                                    <div className="col-span-2">
                                        <OptionCombobox
                                            id="filter_customer"
                                            options={customers}
                                            value={
                                                filterBy === "customer_id"
                                                    ? filterValue
                                                    : ""
                                            }
                                            onChange={(value) =>
                                                filterSelect(
                                                    "customer_id",
                                                    value,
                                                )
                                            }
                                            placeholder={t(
                                                "sales.choose_customer",
                                            )}
                                        />
                                    </div>
                                </div>
                            </PopoverContent>
                        </Popover>
                    )}
                    {toInvoice ? null : (
                        <Can module="sales_orders" action="create">
                            <Button
                                style={{ color: "green" }}
                                variant="outline"
                                asChild
                            >
                                <Link to={`${route}/letrehozas`}>
                                    {t("common.new")} <Plus color="green" />
                                </Link>
                            </Button>
                        </Can>
                    )}
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("sales.number")}</TableHead>
                            <SortableTableHead
                                field="order_date"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("sales.order_date")}
                            </SortableTableHead>
                            <TableHead>{t("sales.customer")}</TableHead>
                            <SortableTableHead
                                field="delivery_date"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("sales.delivery_date")}
                            </SortableTableHead>
                            <TableHead className="text-right">
                                {t("sales.total_incl")}
                            </TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                            <TableHead>{t("orders.delivery")}</TableHead>
                            <TableHead>{t("orders.invoicing")}</TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.map((item) => (
                            <TableRow key={item.id} data-testid="order-row">
                                <TableCell className="font-mono">
                                    <Link
                                        className="underline"
                                        to={`${route}/reszletek/${item.id}`}
                                    >
                                        {item.display_number ??
                                            t("sales.draft_number")}
                                    </Link>
                                </TableCell>
                                <TableCell>
                                    {formatDate(item.order_date)}
                                </TableCell>
                                <TableCell>
                                    {item.customer_name ?? ""}
                                </TableCell>
                                <TableCell>
                                    {formatDate(item.delivery_date)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(item.total)}
                                </TableCell>
                                <TableCell>
                                    <OrderStatus status={item.status} />
                                </TableCell>
                                <TableCell>
                                    <DeliveryStatus
                                        status={item.delivery_status}
                                    />
                                </TableCell>
                                <TableCell>
                                    <InvoiceStatus
                                        status={item.invoice_status}
                                    />
                                </TableCell>
                                <TableCell className="text-right space-x-1">
                                    <Button
                                        variant="ghost"
                                        size="icon"
                                        aria-label={t("sales.pdf")}
                                        onClick={() =>
                                            openDocumentPdf(
                                                dispatch,
                                                "order",
                                                item.id,
                                            )
                                        }
                                    >
                                        <FileText />
                                    </Button>
                                    {toInvoice ? (
                                        <Can
                                            module="sales_invoices"
                                            action="create"
                                        >
                                            <Button
                                                variant="outline"
                                                size="sm"
                                                onClick={() =>
                                                    void handleInvoice(item.id)
                                                }
                                            >
                                                {t("orders.to_invoice")}
                                            </Button>
                                        </Can>
                                    ) : null}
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
