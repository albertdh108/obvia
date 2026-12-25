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
import { FileText } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui";
import { ButtonGroup } from "@/components/ui/button-group";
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
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import {
    AGENDA,
    agendaOf,
    deliveryListQuery,
} from "@/components/modules/deliveries/lib/agenda";
import { openPdf } from "@/components/modules/stock_valuation/lib/helpers";
import { listReceipts, printReceipt } from "./lib/api";
import { RECEIPT_ROUTE, documentLabel, receiptStateLabel } from "./lib/helpers";
import type { ReceiptHead } from "./lib/schemas";

/**
 * The receipts and returns as the warehouse's agenda (Odoo Inventory >
 * Receipts): the ready ones by planned day. No prices.
 */
export default function ReceiptList() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [data, setData] = React.useState<ReceiptHead[]>([]);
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
    } = useDataDisplayCommon({ defaultOrderBy: "", defaultOrder: "asc" });
    const agenda = agendaOf(rawQuery);

    const refresh = useCallback(() => {
        dispatch(listReceipts({ query: deliveryListQuery(rawQuery) }))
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
    }, [dispatch, rawQuery, setLimit, setPage, setTotal]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.receipts")}</CardTitle>
            </CardHeader>
            <CardContent>
                <ButtonGroup
                    className="mb-5"
                    aria-label={t("deliveries.agenda")}
                >
                    {AGENDA.map((choice) => (
                        <Button
                            key={choice}
                            variant={agenda === choice ? "default" : "outline"}
                            aria-pressed={agenda === choice}
                            onClick={() => filterSelect("agenda", choice)}
                        >
                            {t(`deliveries.agenda_${choice}`)}
                        </Button>
                    ))}
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <SortableTableHead
                                field="planned_date"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("purchase_orders.planned_date")}
                            </SortableTableHead>
                            <TableHead>{t("purchase_orders.number")}</TableHead>
                            <SortableTableHead
                                field="supplier_name"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("purchase_orders.supplier")}
                            </SortableTableHead>
                            <TableHead>{t("purchase_orders.order")}</TableHead>
                            <TableHead>
                                {t("purchase_orders.warehouse")}
                            </TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.length === 0 ? (
                            <TableRow>
                                <TableCell
                                    colSpan={7}
                                    className="text-muted-foreground"
                                >
                                    {t("purchase_orders.no_receipts")}
                                </TableCell>
                            </TableRow>
                        ) : null}
                        {data.map((item) => (
                            <TableRow key={item.id} data-testid="receipt-row">
                                <TableCell>
                                    {formatDate(
                                        item.status === "ready"
                                            ? item.planned_date
                                            : item.done_date,
                                    )}
                                </TableCell>
                                <TableCell className="font-mono">
                                    <Link
                                        className="underline"
                                        to={`${RECEIPT_ROUTE}/reszletek/${item.id}`}
                                    >
                                        {item.display_number ??
                                            t(documentLabel(item.kind))}
                                    </Link>
                                </TableCell>
                                <TableCell>{item.supplier_name}</TableCell>
                                <TableCell className="font-mono">
                                    {item.order_display_number}
                                </TableCell>
                                <TableCell>
                                    {item.warehouse_name ?? ""}
                                </TableCell>
                                <TableCell className="space-x-1">
                                    {item.kind === "return" ? (
                                        <Badge variant="outline">
                                            {t(
                                                "purchase_orders.document.return",
                                            )}
                                        </Badge>
                                    ) : null}
                                    <Badge
                                        variant={
                                            item.status === "ready"
                                                ? "secondary"
                                                : "default"
                                        }
                                    >
                                        {t(receiptStateLabel(item.status))}
                                    </Badge>
                                </TableCell>
                                <TableCell className="text-right">
                                    <Button
                                        variant="ghost"
                                        size="icon"
                                        aria-label={t("purchase_orders.pdf")}
                                        onClick={() =>
                                            openPdf(() =>
                                                dispatch(
                                                    printReceipt({
                                                        uuid: item.id,
                                                    }),
                                                ).unwrap(),
                                            )
                                        }
                                    >
                                        <FileText />
                                    </Button>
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
