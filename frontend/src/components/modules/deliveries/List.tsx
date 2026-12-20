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
import { useCan } from "@/components/modules/access/lib/use_access";
import { DeliveryNoteStatus } from "@/components/modules/sales/DocumentStatus";
import { DELIVERY_ROUTE } from "@/components/modules/sales/lib/orders";
import { openDeliveryPdf } from "./lib/print";
import type { DeliveryNoteSummary } from "./lib/schemas";
import { listDeliveryNotes } from "./lib/slice";
import { AGENDA, agendaOf, deliveryListQuery } from "./lib/agenda";

/**
 * The deliveries as the warehouse's agenda: the open notes by planned
 * day, with today, this week, all open or every note.
 */
export default function List() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const seesOrders = useCan("sales_orders", "view");
    const [data, setData] = React.useState<DeliveryNoteSummary[]>([]);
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
        dispatch(listDeliveryNotes({ query: deliveryListQuery(rawQuery) }))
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
                <CardTitle>{t("nav.deliveries")}</CardTitle>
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
                                {t("deliveries.planned_date")}
                            </SortableTableHead>
                            <TableHead>{t("sales.number")}</TableHead>
                            <SortableTableHead
                                field="customer_name"
                                orderBy={orderBy}
                                order={order}
                                onOrderSelect={orderSelect}
                            >
                                {t("sales.customer")}
                            </SortableTableHead>
                            <TableHead>{t("deliveries.order")}</TableHead>
                            <TableHead>{t("deliveries.warehouse")}</TableHead>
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
                                    {t("deliveries.nothing")}
                                </TableCell>
                            </TableRow>
                        ) : null}
                        {data.map((item) => (
                            <TableRow key={item.id} data-testid="delivery-row">
                                <TableCell>
                                    {formatDate(
                                        item.status === "draft"
                                            ? item.planned_date
                                            : item.delivery_date,
                                    )}
                                </TableCell>
                                <TableCell className="font-mono">
                                    <Link
                                        className="underline"
                                        to={`${DELIVERY_ROUTE}/reszletek/${item.id}`}
                                    >
                                        {item.display_number ??
                                            t("sales.draft_number")}
                                    </Link>
                                </TableCell>
                                <TableCell>{item.customer_name}</TableCell>
                                <TableCell className="font-mono">
                                    {seesOrders ? (
                                        <Link
                                            className="underline"
                                            to={`/rendeles/reszletek/${item.sales_order_id}`}
                                        >
                                            {item.order_display_number ?? ""}
                                        </Link>
                                    ) : (
                                        (item.order_display_number ?? "")
                                    )}
                                </TableCell>
                                <TableCell>
                                    {item.warehouse_name ?? ""}
                                </TableCell>
                                <TableCell>
                                    <DeliveryNoteStatus status={item.status} />
                                </TableCell>
                                <TableCell className="text-right">
                                    <Button
                                        variant="ghost"
                                        size="icon"
                                        aria-label={t("sales.pdf")}
                                        onClick={() =>
                                            openDeliveryPdf(dispatch, item.id)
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
