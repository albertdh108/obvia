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
import { FileText } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, Input } from "@/components/ui";
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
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
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { useCan } from "@/components/modules/access/lib/use_access";
import {
    formatNumber,
    openPdf,
} from "@/components/modules/stock_valuation/lib/helpers";
import {
    type OrderStep,
    getOrder,
    orderStep,
    printOrder,
    sendOrder,
    toBill,
    toReceipt,
} from "./lib/api";
import {
    ORDER_ROUTE,
    RECEIPT_ROUTE,
    RFQ_ROUTE,
    documentLabel,
    isEditable,
    policyLabel,
    orderActions,
} from "./lib/helpers";
import type { Order } from "./lib/schemas";
import { BillingStatus, PurchaseStatus, ReceiptStatus } from "./Status";

/**
 * A request for quotation or purchase order with the buttons of Odoo's
 * form: Send, Print, Confirm Order, Approve, Receive Products, Create
 * Bill, Lock, Unlock, Cancel, Set to Draft. Per line what is received and
 * billed.
 */
export default function View() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"];
    const [order, setOrder] = React.useState<Order | null>(null);
    const [sending, setSending] = React.useState<string | null>(null);
    const [busy, setBusy] = React.useState(false);
    const canUpdate = useCan("purchase_orders", "update");
    const canPost = useCan("purchase_orders", "post");
    const canApprove = useCan("purchase_orders", "approve");
    const canDelete = useCan("purchase_orders", "delete");
    const canReceive = useCan("receipts", "create");
    const canBill = useCan("purchase_invoices", "create");

    const load = useCallback(async () => {
        if (typeof id !== "string") return;
        const result = await dispatch(getOrder({ uuid: id })).unwrap();
        handleApiResult(result, { onSuccess: ({ data }) => setOrder(data) });
    }, [dispatch, id]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    if (order === null) return null;
    const actions = orderActions(order.status, order.approval_needed);

    const step = async (name: OrderStep) => {
        setBusy(true);
        const result = await dispatch(
            orderStep({
                step: name,
                id: order.id,
                updated_at: order.updated_at,
            }),
        ).unwrap();
        setBusy(false);
        if (name === "delete") {
            if (result.kind === "success") void navigate(`${RFQ_ROUTE}/lista`);
            else handleApiResult(result, {});
            return;
        }
        handleApiResult(result, {
            onSuccess: ({ data }) => setOrder(data as Order),
        });
        if (result.kind === "http_error" && result.status === 409) await load();
    };

    const receive = async () => {
        const open = order.receipts.find(
            (r) => r.kind === "receipt" && r.status === "ready",
        );
        if (open) {
            void navigate(`${RECEIPT_ROUTE}/reszletek/${open.id}`);
            return;
        }
        const result = await dispatch(toReceipt({ id: order.id })).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) =>
                void navigate(`${RECEIPT_ROUTE}/reszletek/${data.id}`),
        });
    };

    const bill = async () => {
        setBusy(true);
        const result = await dispatch(toBill({ id: order.id })).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) =>
                void navigate(`/bejovo-szamla/modositas/${data.id}`),
        });
    };

    const send = async () => {
        if (sending === null) return;
        setBusy(true);
        const result = await dispatch(
            sendOrder({ id: order.id, to: sending }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setOrder(data);
                setSending(null);
                toast.add({
                    type: "success",
                    title: t("purchase_orders.sent"),
                });
            },
        });
    };

    return (
        <Card>
            <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
                <CardTitle className="flex items-center gap-2">
                    <span className="font-mono">{order.display_number}</span>
                    <PurchaseStatus status={order.status} />
                    <ReceiptStatus status={order.receipt_status ?? null} />
                    <BillingStatus status={order.billing_status} />
                </CardTitle>
                <div className="flex flex-wrap gap-2">
                    {isEditable(order.status) && canUpdate ? (
                        <Button variant="outline" asChild>
                            <Link to={`${ORDER_ROUTE}/modositas/${order.id}`}>
                                {t("common.edit")}
                            </Link>
                        </Button>
                    ) : null}
                    <Button
                        variant="outline"
                        aria-label={t("purchase_orders.pdf")}
                        onClick={() =>
                            openPdf(() =>
                                dispatch(
                                    printOrder({ uuid: order.id }),
                                ).unwrap(),
                            )
                        }
                    >
                        <FileText />
                        {t("purchase_orders.print")}
                    </Button>
                    {actions.send && canPost ? (
                        <Button
                            variant="outline"
                            onClick={() =>
                                setSending(order.supplier_email ?? "")
                            }
                        >
                            {t("purchase_orders.send")}
                        </Button>
                    ) : null}
                    {actions.confirm && canPost ? (
                        <Button
                            disabled={busy}
                            onClick={() => void step("confirm")}
                        >
                            {t("purchase_orders.confirm")}
                        </Button>
                    ) : null}
                    {actions.approve && canApprove ? (
                        <Button
                            disabled={busy}
                            onClick={() => void step("approve")}
                        >
                            {t("purchase_orders.approve")}
                        </Button>
                    ) : null}
                    {actions.receive &&
                    canReceive &&
                    order.receipt_status !== "full" ? (
                        <Button
                            variant="outline"
                            onClick={() => void receive()}
                        >
                            {t("purchase_orders.receive")}
                        </Button>
                    ) : null}
                    {actions.bill &&
                    canBill &&
                    order.billing_status === "to_bill" ? (
                        <Button disabled={busy} onClick={() => void bill()}>
                            {t("purchase_orders.create_bill")}
                        </Button>
                    ) : null}
                    {actions.lock && canPost ? (
                        <Button
                            variant="outline"
                            onClick={() => void step("lock")}
                        >
                            {t("purchase_orders.lock")}
                        </Button>
                    ) : null}
                    {actions.unlock && canPost ? (
                        <Button
                            variant="outline"
                            onClick={() => void step("unlock")}
                        >
                            {t("purchase_orders.unlock")}
                        </Button>
                    ) : null}
                    {actions.cancel && canPost ? (
                        <Button
                            variant="outline"
                            onClick={() => void step("cancel")}
                        >
                            {t("purchase_orders.cancel")}
                        </Button>
                    ) : null}
                    {actions.draft && canUpdate ? (
                        <Button
                            variant="outline"
                            onClick={() => void step("draft")}
                        >
                            {t("purchase_orders.set_draft")}
                        </Button>
                    ) : null}
                    {actions.remove && canDelete ? (
                        <Button
                            variant="destructive"
                            onClick={() => void step("delete")}
                        >
                            {t("common.delete")}
                        </Button>
                    ) : null}
                </div>
            </CardHeader>
            <CardContent className="space-y-6">
                {actions.waitsApproval ? (
                    <p className="text-muted-foreground text-sm">
                        {t("purchase_orders.approval_hint")}
                    </p>
                ) : null}
                <dl className="grid gap-x-6 gap-y-2 md:grid-cols-4">
                    <dt className="text-muted-foreground">
                        {t("purchase_orders.supplier")}
                    </dt>
                    <dd>{order.supplier_name}</dd>
                    <dt className="text-muted-foreground">
                        {t("purchase_orders.vendor_reference")}
                    </dt>
                    <dd>{order.vendor_reference}</dd>
                    <dt className="text-muted-foreground">
                        {t("purchase_orders.order_date")}
                    </dt>
                    <dd>{formatDate(order.order_date)}</dd>
                    <dt className="text-muted-foreground">
                        {t("purchase_orders.planned_date")}
                    </dt>
                    <dd>{formatDate(order.planned_date)}</dd>
                    <dt className="text-muted-foreground">
                        {t("purchase_orders.warehouse")}
                    </dt>
                    <dd>{order.warehouse_name ?? ""}</dd>
                    <dt className="text-muted-foreground">
                        {t("purchase_orders.currency")}
                    </dt>
                    <dd>{order.currency_code}</dd>
                </dl>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>
                                {t("purchase_orders.description")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.quantity")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.received")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.billed")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.unit_price")}
                            </TableHead>
                            <TableHead>
                                {t("purchase_orders.vat_rate")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.net")}
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {order.lines.map((line) => (
                            <TableRow key={line.id}>
                                <TableCell>
                                    {line.description}
                                    <span className="text-muted-foreground block text-xs">
                                        {t(policyLabel(line.bill_policy))}
                                    </span>
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatNumber(line.quantity)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {line.product_id
                                        ? formatNumber(line.received)
                                        : ""}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatNumber(line.billed)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatNumber(line.unit_price, 4)}
                                </TableCell>
                                <TableCell>{line.tax_label}</TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(line.net)}
                                </TableCell>
                            </TableRow>
                        ))}
                        <TableRow>
                            <TableCell colSpan={6} className="text-right">
                                {t("purchase_orders.total_net")}
                            </TableCell>
                            <TableCell className="text-right">
                                {formatAmount(order.total_net)}
                            </TableCell>
                        </TableRow>
                        <TableRow>
                            <TableCell
                                colSpan={6}
                                className="text-right font-medium"
                            >
                                {t("purchase_orders.total")}
                            </TableCell>
                            <TableCell className="text-right font-medium">
                                {formatAmount(order.total)}
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
                {order.receipts.length + order.bills.length > 0 ? (
                    <ul className="space-y-1">
                        {[...order.receipts, ...order.bills].map((doc) => (
                            <li key={doc.id}>
                                <Link
                                    className="underline"
                                    to={
                                        doc.kind === "receipt" ||
                                        doc.kind === "return"
                                            ? `${RECEIPT_ROUTE}/reszletek/${doc.id}`
                                            : `/bejovo-szamla/reszletek/${doc.id}`
                                    }
                                >
                                    {t(documentLabel(doc.kind))}{" "}
                                    {doc.display_number ??
                                        t("purchase_orders.draft_number")}
                                </Link>{" "}
                                <span className="text-muted-foreground">
                                    {formatDate(doc.date)}
                                </span>
                            </li>
                        ))}
                    </ul>
                ) : null}
                {order.notes ? (
                    <p className="whitespace-pre-wrap">{order.notes}</p>
                ) : null}
            </CardContent>
            <AlertDialog
                open={sending !== null}
                onOpenChange={(open) => (open ? undefined : setSending(null))}
            >
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("purchase_orders.send_title")}
                        </AlertDialogTitle>
                    </AlertDialogHeader>
                    <Input
                        aria-label={t("purchase_orders.email")}
                        type="email"
                        value={sending ?? ""}
                        onChange={(e) => setSending(e.target.value)}
                    />
                    <AlertDialogFooter>
                        <AlertDialogCancel>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction
                            disabled={busy}
                            onClick={() => void send()}
                        >
                            {t("purchase_orders.send")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </Card>
    );
}
