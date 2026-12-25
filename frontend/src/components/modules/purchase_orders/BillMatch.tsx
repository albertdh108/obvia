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
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useAccess, useCan } from "@/components/modules/access/lib/use_access";
import { moduleActive } from "@/components/modules/access/lib/modules";
import { formatNumber } from "@/components/modules/stock_valuation/lib/helpers";
import { encode_url_encoded_get_query } from "@/lib/get_query";
import {
    billMatch,
    getOrder,
    linkBill,
    listOrders,
    unlinkBill,
} from "./lib/api";
import { orderLink } from "./lib/helpers";
import type { BillMatch as Match, Order, OrderHead } from "./lib/schemas";

/**
 * The three-way match on a vendor bill: per line what was ordered, what
 * was received and the order price, with a warning when more is billed
 * than received (received policy) or the price is outside the tolerance.
 * A draft bill of the supplier can be linked to one of his confirmed
 * orders, line by line.
 */
export function BillMatch({
    invoiceId,
    supplierId,
    draft,
    isInvoice,
}: {
    invoiceId: string;
    supplierId: string;
    draft: boolean;
    isInvoice: boolean;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const active = moduleActive(useAccess(), "purchase_orders");
    const seesOrders = useCan("purchase_orders", "view") && active;
    const canLink = useCan("purchase_invoices", "update");
    const [match, setMatch] = React.useState<Match | null>(null);
    const [orders, setOrders] = React.useState<OrderHead[]>([]);
    const [orderId, setOrderId] = React.useState("");
    const [order, setOrder] = React.useState<Order | null>(null);
    const [links, setLinks] = React.useState<Record<string, string>>({});

    const load = useCallback(() => {
        dispatch(billMatch({ uuid: invoiceId, silent: true }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setMatch(data);
                        setLinks(
                            Object.fromEntries(
                                data.lines.map((l) => [
                                    l.line_id,
                                    l.purchase_order_line_id ?? "",
                                ]),
                            ),
                        );
                        if (data.purchase_order_id)
                            setOrderId(data.purchase_order_id);
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, invoiceId]);

    useEffect(() => {
        if (seesOrders) load();
    }, [load, seesOrders]);

    const linking = draft && isInvoice && canLink;
    useEffect(() => {
        if (!seesOrders || !linking) return;
        const query = encode_url_encoded_get_query({
            paging: { page: 1, limit: 100 },
            filtering: { filter_by: "supplier_id", value: supplierId },
        });
        dispatch(listOrders({ query }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        setOrders(
                            (data ?? []).filter((o) => o.stage === "order"),
                        ),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, linking, seesOrders, supplierId]);

    useEffect(() => {
        if (orderId === "" || !linking) return;
        dispatch(getOrder({ uuid: orderId }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setOrder(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, orderId, linking]);

    if (!seesOrders || match === null) return null;
    if (match.purchase_order_id === null && !linking) return null;

    const save = async () => {
        const result = await dispatch(
            linkBill({
                purchase_order_id: orderId,
                purchase_invoice_id: invoiceId,
                lines: match.lines.map((l) => ({
                    line_id: l.line_id,
                    purchase_order_line_id: links[l.line_id] || null,
                })),
            }),
        ).unwrap();
        handleApiResult(result, { onSuccess: ({ data }) => setMatch(data) });
    };

    /** A draft linked to the wrong order: its order links go. */
    const unlink = async () => {
        const result = await dispatch(unlinkBill({ id: invoiceId })).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setMatch(data);
                setOrderId("");
                setOrder(null);
                setLinks({});
            },
        });
    };

    const orderLines = [
        { value: "-", title: t("purchase_orders.not_linked") },
        ...(order?.lines ?? []).map((l) => ({
            value: l.id,
            title: `${l.line_no}. ${l.description}`,
        })),
    ];

    return (
        <Card data-testid="bill-match">
            <CardHeader>
                <CardTitle className="flex items-center gap-2">
                    {t("purchase_orders.match_title")}
                    {match.purchase_order_id ? (
                        <Link
                            className="font-mono underline"
                            to={orderLink(match.purchase_order_id)}
                        >
                            {match.purchase_order_display_number}
                        </Link>
                    ) : null}
                </CardTitle>
            </CardHeader>
            <CardContent className="space-y-4">
                {linking ? (
                    <OptionSelect
                        id="bill-order"
                        aria-label={t("purchase_orders.order")}
                        placeholder={t("purchase_orders.choose_order")}
                        options={orders.map((o) => ({
                            value: o.id,
                            title: `${o.display_number} ${o.vendor_reference}`,
                        }))}
                        value={orderId}
                        onChange={setOrderId}
                    />
                ) : null}
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>
                                {t("purchase_orders.description")}
                            </TableHead>
                            {linking ? (
                                <TableHead>
                                    {t("purchase_orders.order_line")}
                                </TableHead>
                            ) : null}
                            <TableHead className="text-right">
                                {t("purchase_orders.billed")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.ordered")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.received")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.order_price")}
                            </TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {match.lines.map((line) => (
                            <TableRow key={line.line_id}>
                                <TableCell>{line.description}</TableCell>
                                {linking ? (
                                    <TableCell className="min-w-48">
                                        <OptionSelect
                                            id={`link-${line.line_id}`}
                                            aria-label={t(
                                                "purchase_orders.order_line",
                                            )}
                                            options={orderLines}
                                            value={links[line.line_id] || "-"}
                                            onChange={(value) =>
                                                setLinks((current) => ({
                                                    ...current,
                                                    [line.line_id]:
                                                        value === "-"
                                                            ? ""
                                                            : value,
                                                }))
                                            }
                                        />
                                    </TableCell>
                                ) : null}
                                <TableCell className="text-right">
                                    {formatNumber(line.billed_quantity)} x{" "}
                                    {formatNumber(line.billed_price, 4)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {line.ordered
                                        ? formatNumber(line.ordered)
                                        : ""}
                                </TableCell>
                                <TableCell className="text-right">
                                    {line.received
                                        ? formatNumber(line.received)
                                        : ""}
                                </TableCell>
                                <TableCell className="text-right">
                                    {line.order_price
                                        ? formatNumber(line.order_price, 4)
                                        : ""}
                                </TableCell>
                                <TableCell className="space-x-1">
                                    {line.over_received ? (
                                        <Badge variant="destructive">
                                            {t("purchase_orders.over_received")}
                                        </Badge>
                                    ) : null}
                                    {line.price_off ? (
                                        <Badge variant="destructive">
                                            {t("purchase_orders.price_off")}
                                        </Badge>
                                    ) : null}
                                    {line.difference_error ? (
                                        <Badge
                                            variant="destructive"
                                            title={line.difference_error}
                                        >
                                            {t(
                                                "purchase_orders.difference_failed",
                                            )}
                                        </Badge>
                                    ) : null}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
                {match.lines
                    .filter((l) => l.difference_error)
                    .map((l) => (
                        <p
                            key={l.line_id}
                            className="text-sm text-destructive"
                            role="alert"
                        >
                            {l.description}: {l.difference_error}
                        </p>
                    ))}
                {linking && orderId !== "" ? (
                    <div className="flex gap-2">
                        <Button onClick={() => void save()}>
                            {t("purchase_orders.link_bill")}
                        </Button>
                        {match.purchase_order_id ? (
                            <Button
                                variant="outline"
                                onClick={() => void unlink()}
                            >
                                {t("purchase_orders.unlink_bill")}
                            </Button>
                        ) : null}
                    </div>
                ) : null}
            </CardContent>
        </Card>
    );
}
