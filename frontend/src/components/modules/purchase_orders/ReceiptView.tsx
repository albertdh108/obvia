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

import { parseDecimal, plainDecimal } from "@/lib/decimal";
import React, { useCallback, useEffect } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { FileText } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, Checkbox, Input } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { Field, FieldLabel } from "@/components/ui/field";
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
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useCan } from "@/components/modules/access/lib/use_access";
import { listWarehouses } from "@/components/modules/deliveries/lib/slice";
import {
    formatNumber,
    openPdf,
} from "@/components/modules/stock_valuation/lib/helpers";
import {
    deleteReceipt,
    getReceipt,
    printReceipt,
    returnReceipt,
    updateReceipt,
    validateReceipt,
} from "./lib/api";
import {
    RECEIPT_ROUTE,
    decimalToApi,
    documentLabel,
    orderLink,
} from "./lib/helpers";
import type { FieldErrors, Receipt } from "./lib/schemas";

/**
 * A receipt or return (Odoo stock.picking, incoming): the warehouse sets
 * the quantities and validates; what is not received goes to a backorder
 * unless "no backorder" is chosen. A validated receipt can be returned.
 * No prices.
 */
export default function ReceiptView() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"];
    const seesOrders = useCan("purchase_orders", "view");
    const canUpdate = useCan("receipts", "update");
    const canPost = useCan("receipts", "post");
    const canCreate = useCan("receipts", "create");
    const canDelete = useCan("receipts", "delete");
    const [receipt, setReceipt] = React.useState<Receipt | null>(null);
    const [quantities, setQuantities] = React.useState<Record<string, string>>(
        {},
    );
    const [warehouse, setWarehouse] = React.useState("");
    const [backorder, setBackorder] = React.useState(true);
    const [warehouses, setWarehouses] = React.useState<
        { value: string; title: string }[]
    >([]);
    const [errors, setErrors] = React.useState<FieldErrors | null>(null);
    const [busy, setBusy] = React.useState(false);

    const keep = useCallback((loaded: Receipt) => {
        setReceipt(loaded);
        setWarehouse(loaded.warehouse_id ?? "");
        setQuantities(
            Object.fromEntries(
                loaded.lines.map((l) => [
                    l.id,
                    plainDecimal(parseDecimal(l.quantity) ?? "0"),
                ]),
            ),
        );
    }, []);

    const load = useCallback(async () => {
        if (typeof id !== "string") return;
        const result = await dispatch(getReceipt({ uuid: id })).unwrap();
        handleApiResult(result, { onSuccess: ({ data }) => keep(data) });
    }, [dispatch, id, keep]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    const editable = receipt?.status === "ready" && canUpdate;
    useEffect(() => {
        if (!editable) return;
        dispatch(listWarehouses({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        setWarehouses(
                            (data ?? []).map((w) => ({
                                value: w.id,
                                title: w.name,
                            })),
                        ),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, editable]);

    if (receipt === null) return null;

    const save = async (): Promise<Receipt | null> => {
        const result = await dispatch(
            updateReceipt({
                input: {
                    id: receipt.id,
                    updated_at: receipt.updated_at,
                    warehouse_id: warehouse || null,
                    planned_date: receipt.planned_date,
                    notes: receipt.notes,
                    lines: receipt.lines.map((l) => ({
                        id: l.id,
                        quantity: decimalToApi(quantities[l.id] ?? "0") || "0",
                    })),
                },
            }),
        ).unwrap();
        let saved: Receipt | null = null;
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                saved = data;
            },
            onFieldErrors: setErrors,
        });
        if (saved !== null) keep(saved);
        if (result.kind === "http_error" && result.status === 409) await load();
        return saved;
    };

    const validate = async () => {
        setBusy(true);
        const saved = await save();
        if (saved === null) {
            setBusy(false);
            return;
        }
        const result = await dispatch(
            validateReceipt({
                id: (saved as Receipt).id,
                updated_at: (saved as Receipt).updated_at,
                backorder,
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                keep(data);
                toast.add({
                    type: "success",
                    title: t("purchase_orders.validated"),
                });
            },
            onFieldErrors: setErrors,
        });
    };

    const makeReturn = async () => {
        const result = await dispatch(
            returnReceipt({ id: receipt.id }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) =>
                void navigate(`${RECEIPT_ROUTE}/reszletek/${data.id}`),
        });
    };

    const remove = async () => {
        const result = await dispatch(
            deleteReceipt({ id: receipt.id }),
        ).unwrap();
        if (result.kind === "success") void navigate(`${RECEIPT_ROUTE}/lista`);
        else handleApiResult(result, {});
    };

    const isReturn = receipt.kind === "return";
    return (
        <Card>
            <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
                <CardTitle>
                    {t(documentLabel(receipt.kind))}{" "}
                    <span className="font-mono">
                        {receipt.display_number ?? ""}
                    </span>
                </CardTitle>
                <div className="flex flex-wrap gap-2">
                    <Button
                        variant="outline"
                        onClick={() =>
                            openPdf(() =>
                                dispatch(
                                    printReceipt({ uuid: receipt.id }),
                                ).unwrap(),
                            )
                        }
                    >
                        <FileText />
                        {t("purchase_orders.print")}
                    </Button>
                    {editable ? (
                        <Button
                            variant="outline"
                            disabled={busy}
                            onClick={() => void save()}
                        >
                            {t("common.save")}
                        </Button>
                    ) : null}
                    {receipt.status === "ready" && canPost ? (
                        <Button disabled={busy} onClick={() => void validate()}>
                            {t("purchase_orders.validate")}
                        </Button>
                    ) : null}
                    {receipt.status === "done" && !isReturn && canCreate ? (
                        <Button
                            variant="outline"
                            onClick={() => void makeReturn()}
                        >
                            {t("purchase_orders.return")}
                        </Button>
                    ) : null}
                    {receipt.status === "ready" && canDelete ? (
                        <Button
                            variant="destructive"
                            onClick={() => void remove()}
                        >
                            {t("common.delete")}
                        </Button>
                    ) : null}
                </div>
            </CardHeader>
            <CardContent className="space-y-6">
                <dl className="grid gap-x-6 gap-y-2 md:grid-cols-4">
                    <dt className="text-muted-foreground">
                        {t("purchase_orders.supplier")}
                    </dt>
                    <dd>{receipt.supplier_name}</dd>
                    <dt className="text-muted-foreground">
                        {t("purchase_orders.order")}
                    </dt>
                    <dd className="font-mono">
                        {seesOrders ? (
                            <Link
                                className="underline"
                                to={orderLink(receipt.purchase_order_id)}
                            >
                                {receipt.order_display_number}
                            </Link>
                        ) : (
                            receipt.order_display_number
                        )}
                    </dd>
                    <dt className="text-muted-foreground">
                        {receipt.status === "ready"
                            ? t("purchase_orders.planned_date")
                            : t("purchase_orders.done_date")}
                    </dt>
                    <dd>
                        {formatDate(
                            receipt.status === "ready"
                                ? receipt.planned_date
                                : receipt.done_date,
                        )}
                    </dd>
                    {receipt.origin_display_number ? (
                        <>
                            <dt className="text-muted-foreground">
                                {t("purchase_orders.origin")}
                            </dt>
                            <dd className="font-mono">
                                {receipt.origin_display_number}
                            </dd>
                        </>
                    ) : null}
                </dl>
                {editable && !isReturn ? (
                    <Field className="max-w-sm">
                        <FieldLabel htmlFor="receipt-warehouse">
                            {t("purchase_orders.warehouse")}
                        </FieldLabel>
                        <OptionSelect
                            id="receipt-warehouse"
                            options={warehouses}
                            value={warehouse}
                            onChange={setWarehouse}
                        />
                        {typeof errors?.["warehouse_id"] === "string" ? (
                            <p className="text-destructive text-sm">
                                {errors["warehouse_id"] as string}
                            </p>
                        ) : null}
                    </Field>
                ) : (
                    <p>
                        {t("purchase_orders.warehouse")}:{" "}
                        {receipt.warehouse_name ?? ""}
                    </p>
                )}
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>
                                {t("purchase_orders.description")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("purchase_orders.ordered")}
                            </TableHead>
                            <TableHead className="text-right">
                                {isReturn
                                    ? t("purchase_orders.to_return")
                                    : t("purchase_orders.to_receive")}
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {receipt.lines.map((line) => (
                            <TableRow key={line.id}>
                                <TableCell>{line.description}</TableCell>
                                <TableCell className="text-right">
                                    {formatNumber(line.ordered)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {editable ? (
                                        <div className="flex items-center justify-end gap-2">
                                            <Input
                                                aria-label={line.description}
                                                className="w-24 text-right"
                                                inputMode="decimal"
                                                value={
                                                    quantities[line.id] ?? ""
                                                }
                                                onChange={(e) =>
                                                    setQuantities(
                                                        (current) => ({
                                                            ...current,
                                                            [line.id]:
                                                                e.target.value,
                                                        }),
                                                    )
                                                }
                                            />
                                            <span className="text-muted-foreground text-xs">
                                                {t("purchase_orders.open", {
                                                    value: formatNumber(
                                                        line.open,
                                                    ),
                                                })}
                                            </span>
                                        </div>
                                    ) : (
                                        formatNumber(line.quantity)
                                    )}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
                {receipt.status === "ready" && canPost && !isReturn ? (
                    <label className="flex items-center gap-2 text-sm">
                        <Checkbox
                            checked={backorder}
                            onCheckedChange={(value) =>
                                setBackorder(value === true)
                            }
                        />
                        {t("purchase_orders.backorder")}
                    </label>
                ) : null}
                {typeof errors?.["message"] === "string" ? (
                    <p className="text-destructive text-sm">
                        {errors["message"] as string}
                    </p>
                ) : null}
            </CardContent>
        </Card>
    );
}
