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
import { Link, useNavigate, useParams } from "react-router";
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
import { toast } from "@/components/ui/toast-lib";
import { useAuth } from "@/hooks/use_auth";
import { currentLocale } from "@/i18n";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { DocumentCurrencySummary } from "@/components/modules/currency/DocumentCurrencySummary";
import { formatDateLocal } from "@/lib/utils.ts";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { Can } from "@/components/modules/access/Can";
import type { LinkedDocument, Order, OrderLine } from "./lib/schemas";
import {
    cancelOrder,
    deleteDocument,
    finalizeDocument,
    getCustomer,
    getOrder,
    orderToDelivery,
    orderToInvoice,
} from "./lib/slice";
import { DOCUMENT_ROUTE } from "./document_helpers";
import { DELIVERY_ROUTE, orderWork } from "./lib/orders";
import { FinalizeDialog } from "./FinalizeDialog";
import {
    DeliveryNoteStatus,
    DeliveryStatus,
    DocumentStatus,
    InvoiceStatus,
    KindBadge,
    OrderStatus,
} from "./DocumentStatus";
import { openDocumentPdf } from "./print";
import { SendDialog } from "./SendDialog";

function quantity(value: string): string {
    return Number(value).toLocaleString(currentLocale());
}

export function OrderView() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const { claims } = useAuth();
    const id = useParams()["id"];
    const route = DOCUMENT_ROUTE.order;
    const [data, setData] = React.useState<Order | null>(null);
    const [confirm, setConfirm] = React.useState(false);
    const [cancel, setCancel] = React.useState(false);
    const [sendOpen, setSendOpen] = React.useState(false);
    const [sendKey, setSendKey] = React.useState(0);
    const [sendTo, setSendTo] = React.useState("");

    const load = useCallback(async () => {
        if (typeof id !== "string") return;
        const result = await dispatch(getOrder({ uuid: id })).unwrap();
        handleApiResult(result, { onSuccess: ({ data }) => setData(data) });
    }, [dispatch, id]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    if (data === null) return null;
    const draft = data.status === "draft";
    const work = orderWork(data);

    const handleConfirm = async () => {
        setConfirm(false);
        const result = await dispatch(
            finalizeDocument({
                kind: "order",
                id: data.id,
                updated_at: data.updated_at,
            }),
        ).unwrap();
        if (result.kind === "success")
            toast.add({ type: "success", title: t("orders.confirmed") });
        if (result.kind !== "aborted") void load();
    };

    const handleCancel = async () => {
        setCancel(false);
        const result = await dispatch(cancelOrder({ id: data.id })).unwrap();
        if (result.kind === "success")
            toast.add({ type: "success", title: t("orders.cancelled") });
        if (result.kind !== "aborted") void load();
    };

    const handleDelivery = async () => {
        const result = await dispatch(
            orderToDelivery({ id: data.id }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data: created }) => {
                toast.add({
                    type: "success",
                    title: t("orders.delivery_made"),
                });
                navigate(`${DELIVERY_ROUTE}/reszletek/${created.id}`);
            },
        });
    };

    const handleInvoice = async () => {
        const result = await dispatch(orderToInvoice({ id: data.id })).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data: created }) => {
                toast.add({ type: "success", title: t("orders.invoiced") });
                navigate(`${DOCUMENT_ROUTE.invoice}/modositas/${created.id}`);
            },
        });
    };

    const handleDelete = async () => {
        const result = await dispatch(
            deleteDocument({ kind: "order", uuid: data.id }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: () => navigate(`${route}/lista`),
        });
    };

    const openSend = async () => {
        const result = await dispatch(
            getCustomer({ uuid: data.customer_id, silent: true }),
        ).unwrap();
        setSendTo(
            result.kind === "success" ? (result.data.data.email ?? "") : "",
        );
        setSendKey((key) => key + 1);
        setSendOpen(true);
    };

    const info: [string, React.ReactNode][] = [
        [t("sales.number"), data.display_number ?? t("sales.draft_number")],
        [
            t("common.status"),
            <span className="flex flex-wrap gap-2">
                <OrderStatus status={data.status} />
                <DeliveryStatus status={data.delivery_status} />
                <InvoiceStatus status={data.invoice_status} />
            </span>,
        ],
        [
            t("sales.customer"),
            <Link
                className="underline"
                to={`/vevo/reszletek/${data.customer_id}`}
            >
                {data.customer_name ?? ""}
            </Link>,
        ],
        [t("sales.order_date"), formatDate(data.order_date)],
        [t("sales.delivery_date"), formatDate(data.delivery_date)],
    ];
    if (data.quote_id)
        info.push([
            t("invoices.quote"),
            <Link
                className="underline font-mono"
                to={`${DOCUMENT_ROUTE.quote}/reszletek/${data.quote_id}`}
            >
                {data.quote_display_number ?? t("common.details")}
            </Link>,
        ]);
    info.push([
        t("sales.language"),
        t(`sales.languages.${languageCode(data.language)}`),
    ]);
    if (data.notes) info.push([t("sales.notes"), data.notes]);
    info.push([t("common.created_by"), data.created_by ?? ""]);
    info.push([
        t("common.created_at"),
        formatDateLocal(data.created_at, claims?.tz),
    ]);

    const progress = (line: OrderLine, value: string) =>
        line.is_goods ? quantity(value) : "–";

    const linked = (
        documents: LinkedDocument[],
        base: string,
        label: string,
    ) =>
        documents.length === 0 ? null : (
            <div className="space-y-2">
                <h3 className="font-medium">{label}</h3>
                <Table className="w-auto min-w-96">
                    <TableBody>
                        {documents.map((document) => (
                            <TableRow
                                key={document.id}
                                data-testid="linked-document"
                            >
                                <TableCell className="font-mono">
                                    <Link
                                        className="underline"
                                        to={`${base}/reszletek/${document.id}`}
                                    >
                                        {document.display_number ??
                                            t("sales.draft_number")}
                                    </Link>{" "}
                                    <KindBadge kind={document.kind} />
                                </TableCell>
                                <TableCell>
                                    {formatDate(document.date)}
                                </TableCell>
                                <TableCell>
                                    {document.kind === "delivery_note" ? (
                                        <DeliveryNoteStatus
                                            status={document.status}
                                        />
                                    ) : (
                                        <DocumentStatus
                                            status={document.status}
                                        />
                                    )}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
            </div>
        );

    return (
        <>
            <FinalizeDialog
                kind="order"
                open={confirm}
                customerId={data.customer_id}
                onCancel={() => setConfirm(false)}
                onConfirm={() => void handleConfirm()}
            />
            <AlertDialog open={cancel}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("orders.cancel_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {t("orders.cancel_text")}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setCancel(false)}>
                            {t("common.back")}
                        </AlertDialogCancel>
                        <AlertDialogAction onClick={() => void handleCancel()}>
                            {t("orders.cancel")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <SendDialog
                key={sendKey}
                kind="order"
                id={data.id}
                open={sendOpen}
                defaultTo={sendTo}
                onClose={() => setSendOpen(false)}
            />
            <Card>
                <CardHeader>
                    <CardTitle>{t("breadcrumb.order.view")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-6">
                    <Table>
                        <TableBody>
                            {info.map(([label, value]) => (
                                <TableRow key={label}>
                                    <TableCell className="w-56">
                                        {label}
                                    </TableCell>
                                    <TableCell>{value}</TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>

                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("common.description")}</TableHead>
                                <TableHead className="text-right">
                                    {t("orders.ordered")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("orders.delivered")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("orders.invoiced_quantity")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("orders.to_deliver_quantity")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("orders.to_invoice_quantity")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("sales.amount_excl")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {data.lines.map((line) => (
                                <TableRow
                                    key={line.id}
                                    data-testid="order-line"
                                >
                                    <TableCell>{line.description}</TableCell>
                                    <TableCell className="text-right">
                                        {quantity(line.quantity)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {progress(line, line.delivered)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {quantity(line.invoiced)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {progress(line, line.to_deliver)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {quantity(line.to_invoice)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(line.net)}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    <p className="text-sm text-muted-foreground">
                        {t("orders.policy")}
                    </p>

                    <Table className="w-auto min-w-72 ml-auto">
                        <TableBody>
                            <TableRow>
                                <TableCell>{t("sales.total_excl")}</TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(data.total_net)}
                                </TableCell>
                            </TableRow>
                            <TableRow>
                                <TableCell>{t("sales.total_vat")}</TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(data.total_vat)}
                                </TableCell>
                            </TableRow>
                            <TableRow className="font-semibold">
                                <TableCell>{t("sales.total_incl")}</TableCell>
                                <TableCell
                                    className="text-right"
                                    data-testid="view-total"
                                >
                                    {formatAmount(data.total)}
                                </TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                    {__OBVIA_CURRENCY__ ? (
                        <DocumentCurrencySummary document={data} />
                    ) : null}

                    {linked(
                        data.delivery_notes,
                        DELIVERY_ROUTE,
                        t("orders.delivery_notes"),
                    )}
                    {linked(
                        data.invoices,
                        DOCUMENT_ROUTE.invoice,
                        t("orders.invoices"),
                    )}

                    <div className="flex flex-wrap justify-end gap-3">
                        <Button variant="outline" onClick={() => navigate(-1)}>
                            {t("common.back")}
                        </Button>
                        <Button
                            variant="outline"
                            onClick={() =>
                                openDocumentPdf(dispatch, "order", data.id)
                            }
                        >
                            {t("sales.pdf")}
                        </Button>
                        {draft ? null : (
                            <Can module="sales_orders" action="post">
                                <Button
                                    variant="outline"
                                    onClick={() => void openSend()}
                                >
                                    {t("sales.send")}
                                </Button>
                            </Can>
                        )}
                        {draft ? (
                            <>
                                <Can module="sales_orders" action="delete">
                                    <Button
                                        variant="outline"
                                        onClick={() => void handleDelete()}
                                    >
                                        {t("common.delete")}
                                    </Button>
                                </Can>
                                <Can module="sales_orders" action="update">
                                    <Button variant="outline" asChild>
                                        <Link
                                            to={`${route}/modositas/${data.id}`}
                                        >
                                            {t("common.edit")}
                                        </Link>
                                    </Button>
                                </Can>
                                <Can module="sales_orders" action="post">
                                    <Button onClick={() => setConfirm(true)}>
                                        {t("orders.confirm")}
                                    </Button>
                                </Can>
                            </>
                        ) : null}
                        {data.status === "confirmed" ? (
                            <Can module="sales_orders" action="post">
                                <Button
                                    variant="outline"
                                    onClick={() => setCancel(true)}
                                >
                                    {t("orders.cancel")}
                                </Button>
                            </Can>
                        ) : null}
                        {work.toDeliver ? (
                            <Can module="deliveries" action="create">
                                <Button
                                    variant="outline"
                                    onClick={() => void handleDelivery()}
                                >
                                    {t("orders.to_delivery")}
                                </Button>
                            </Can>
                        ) : null}
                        {work.toInvoice ? (
                            <Can module="sales_invoices" action="create">
                                <Button onClick={() => void handleInvoice()}>
                                    {t("orders.to_invoice")}
                                </Button>
                            </Can>
                        ) : null}
                    </div>
                </CardContent>
            </Card>
        </>
    );
}

function languageCode(value: string): "hu" | "en" | "nl" | "fr" {
    return value === "hu" || value === "en" || value === "fr" ? value : "nl";
}
