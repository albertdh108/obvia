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
import { Button, FieldErrorV2, Input } from "@/components/ui";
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
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { Textarea } from "@/components/ui/textarea";
import { toast } from "@/components/ui/toast-lib";
import { currentLocale } from "@/i18n";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { Can } from "@/components/modules/access/Can";
import { useCan } from "@/components/modules/access/lib/use_access";
import { DeliveryNoteStatus } from "@/components/modules/sales/DocumentStatus";
import { DELIVERY_ROUTE } from "@/components/modules/sales/lib/orders";
import { apiDecimalToInput } from "@/components/modules/sales/lib/lines";
import { quantityToApi } from "@/components/modules/sales/lib/calc";
import type {
    DeliveryNote,
    DeliveryNoteError,
    WarehouseOption,
} from "./lib/schemas";
import {
    cancelDeliveryNote,
    deleteDeliveryNote,
    getDeliveryNote,
    listWarehouses,
    updateDeliveryNote,
    validateDeliveryNote,
} from "./lib/slice";
import { openDeliveryPdf } from "./lib/print";
import { openQuantity } from "./lib/agenda";

interface Draft {
    warehouse_id: string;
    planned_date: string;
    notes: string;
    /** Per line id, the quantity as typed. */
    quantities: Record<string, string>;
}

function draftOf(note: DeliveryNote): Draft {
    return {
        warehouse_id: note.warehouse_id ?? "",
        planned_date: note.planned_date,
        notes: note.notes ?? "",
        quantities: Object.fromEntries(
            note.lines.map((line) => [
                line.id,
                apiDecimalToInput(line.quantity) || "0",
            ]),
        ),
    };
}

function quantity(value: string): string {
    return Number(value).toLocaleString(currentLocale());
}

/**
 * A delivery note: what goes to whom, without prices. A draft is the work
 * of the warehouse: warehouse, planned day and quantities, then validate.
 */
export default function View() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"];
    const seesOrders = useCan("sales_orders", "view");
    const canUpdate = useCan("deliveries", "update");
    const [note, setNote] = React.useState<DeliveryNote | null>(null);
    const [draft, setDraft] = React.useState<Draft | null>(null);
    const [errors, setErrors] = React.useState<DeliveryNoteError | null>(null);
    const [warehouses, setWarehouses] = React.useState<WarehouseOption[]>([]);
    const [busy, setBusy] = React.useState(false);
    const [cancel, setCancel] = React.useState(false);

    const keep = useCallback((loaded: DeliveryNote) => {
        setNote(loaded);
        setDraft(draftOf(loaded));
    }, []);

    const load = useCallback(async () => {
        if (typeof id !== "string") return;
        const result = await dispatch(getDeliveryNote({ uuid: id })).unwrap();
        handleApiResult(result, { onSuccess: ({ data }) => keep(data) });
    }, [dispatch, id, keep]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    const editable = note?.status === "draft" && canUpdate;
    useEffect(() => {
        if (!editable) return;
        dispatch(listWarehouses({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setWarehouses(data ?? []),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, editable]);

    if (note === null || draft === null) return null;

    const input = () => ({
        id: note.id,
        updated_at: note.updated_at,
        warehouse_id: draft.warehouse_id,
        planned_date: draft.planned_date,
        notes: draft.notes,
        lines: note.lines.map((line) => ({
            id: line.id,
            quantity: quantityToApi(draft.quantities[line.id] ?? "0"),
        })),
    });

    /** Saves the draft; the saved note, or null when refused. */
    const save = async (): Promise<DeliveryNote | null> => {
        const result = await dispatch(
            updateDeliveryNote({ input: input() }),
        ).unwrap();
        let saved: DeliveryNote | null = null;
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

    const handleSave = async () => {
        setBusy(true);
        const saved = await save();
        setBusy(false);
        if (saved !== null)
            toast.add({ type: "success", title: t("common.saved") });
    };

    // Validates exactly the version just saved.
    const handleValidate = async () => {
        setBusy(true);
        const saved = await save();
        if (saved === null) {
            setBusy(false);
            return;
        }
        const result = await dispatch(
            validateDeliveryNote({
                id: (saved as DeliveryNote).id,
                updated_at: (saved as DeliveryNote).updated_at,
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                keep(data);
                toast.add({
                    type: "success",
                    title: t("deliveries.validated"),
                });
            },
            onFieldErrors: setErrors,
        });
    };

    const handleCancel = async () => {
        setCancel(false);
        const result = await dispatch(
            cancelDeliveryNote({ id: note.id }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                keep(data);
                toast.add({
                    type: "success",
                    title: t("deliveries.cancelled"),
                });
            },
        });
    };

    const handleDelete = async () => {
        const result = await dispatch(
            deleteDeliveryNote({ uuid: note.id }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: () => navigate(`${DELIVERY_ROUTE}/lista`),
        });
    };

    const warehouseOptions = withCurrent(
        warehouses
            .filter((w) => w.status !== "inactive")
            .map((w) => ({ value: w.id, title: w.name })),
        note.warehouse_id
            ? { value: note.warehouse_id, title: note.warehouse_name ?? "" }
            : null,
    );

    const info: [string, React.ReactNode][] = [
        [t("sales.number"), note.display_number ?? t("sales.draft_number")],
        [t("common.status"), <DeliveryNoteStatus status={note.status} />],
        [t("sales.customer"), note.customer_name],
        [t("deliveries.address"), note.delivery_address || "–"],
        [
            t("deliveries.order"),
            seesOrders ? (
                <Link
                    className="underline font-mono"
                    to={`/rendeles/reszletek/${note.sales_order_id}`}
                >
                    {note.order_display_number ?? ""}
                </Link>
            ) : (
                <span className="font-mono">
                    {note.order_display_number ?? ""}
                </span>
            ),
        ],
    ];
    if (!editable) {
        info.push([
            t("deliveries.planned_date"),
            formatDate(note.planned_date),
        ]);
        info.push([t("deliveries.warehouse"), note.warehouse_name ?? "–"]);
        if (note.status !== "draft")
            info.push([
                t("deliveries.delivery_date"),
                formatDate(note.delivery_date),
            ]);
        if (note.notes) info.push([t("sales.notes"), note.notes]);
    }

    const lineError = (index: number) =>
        errors?.line_errors?.[index]?.quantity ?? null;

    return (
        <>
            <AlertDialog open={cancel}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("deliveries.cancel_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {t("deliveries.cancel_text")}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setCancel(false)}>
                            {t("common.back")}
                        </AlertDialogCancel>
                        <AlertDialogAction onClick={() => void handleCancel()}>
                            {t("deliveries.cancel")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <Card>
                <CardHeader>
                    <CardTitle>{t("breadcrumb.delivery.view")}</CardTitle>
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

                    {editable ? (
                        <FieldGroup className="grid gap-4 md:grid-cols-3">
                            <Field data-invalid={!!errors?.warehouse_id}>
                                <FieldLabel htmlFor="warehouse_id">
                                    {t("deliveries.warehouse")}
                                </FieldLabel>
                                <OptionSelect
                                    id="warehouse_id"
                                    options={warehouseOptions}
                                    value={draft.warehouse_id}
                                    onChange={(value) =>
                                        setDraft({
                                            ...draft,
                                            warehouse_id: value,
                                        })
                                    }
                                />
                                <FieldErrorV2 error={errors?.warehouse_id} />
                            </Field>
                            <Field data-invalid={!!errors?.planned_date}>
                                <FieldLabel htmlFor="planned_date">
                                    {t("deliveries.planned_date")}
                                </FieldLabel>
                                <Input
                                    id="planned_date"
                                    type="date"
                                    value={draft.planned_date}
                                    onChange={(e) =>
                                        setDraft({
                                            ...draft,
                                            planned_date: e.target.value,
                                        })
                                    }
                                />
                                <FieldErrorV2 error={errors?.planned_date} />
                            </Field>
                            <Field className="md:col-span-3">
                                <FieldLabel htmlFor="notes">
                                    {t("sales.notes")}
                                </FieldLabel>
                                <Textarea
                                    id="notes"
                                    value={draft.notes}
                                    onChange={(e) =>
                                        setDraft({
                                            ...draft,
                                            notes: e.target.value,
                                        })
                                    }
                                />
                                <FieldErrorV2 error={errors?.notes} />
                            </Field>
                        </FieldGroup>
                    ) : null}

                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("common.description")}</TableHead>
                                <TableHead className="text-right">
                                    {t("orders.ordered")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("deliveries.delivered_before")}
                                </TableHead>
                                <TableHead className="text-right w-40">
                                    {t("deliveries.quantity")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {note.lines.map((line, index) => (
                                <TableRow
                                    key={line.id}
                                    data-testid="delivery-line"
                                >
                                    <TableCell>{line.description}</TableCell>
                                    <TableCell className="text-right">
                                        {quantity(line.ordered)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {quantity(line.delivered_before)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {editable ? (
                                            <>
                                                <Input
                                                    aria-label={`${t("deliveries.quantity")} ${line.description}`}
                                                    inputMode="decimal"
                                                    className="text-right"
                                                    value={
                                                        draft.quantities[
                                                            line.id
                                                        ] ?? ""
                                                    }
                                                    onChange={(e) =>
                                                        setDraft({
                                                            ...draft,
                                                            quantities: {
                                                                ...draft.quantities,
                                                                [line.id]:
                                                                    e.target
                                                                        .value,
                                                            },
                                                        })
                                                    }
                                                    aria-invalid={
                                                        !!lineError(index)
                                                    }
                                                />
                                                <p className="text-xs text-muted-foreground">
                                                    {t("deliveries.open", {
                                                        value: quantity(
                                                            String(
                                                                openQuantity(
                                                                    line,
                                                                ),
                                                            ),
                                                        ),
                                                    })}
                                                </p>
                                                <FieldErrorV2
                                                    error={lineError(index)}
                                                />
                                            </>
                                        ) : (
                                            quantity(line.quantity)
                                        )}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    {editable ? (
                        <p className="text-sm text-muted-foreground">
                            {t("deliveries.backorder_hint")}
                        </p>
                    ) : null}

                    <div className="flex flex-wrap justify-end gap-3">
                        <Button variant="outline" onClick={() => navigate(-1)}>
                            {t("common.back")}
                        </Button>
                        <Button
                            variant="outline"
                            onClick={() => openDeliveryPdf(dispatch, note.id)}
                        >
                            {t("sales.pdf")}
                        </Button>
                        {note.status === "draft" ? (
                            <Can module="deliveries" action="delete">
                                <Button
                                    variant="outline"
                                    onClick={() => void handleDelete()}
                                >
                                    {t("common.delete")}
                                </Button>
                            </Can>
                        ) : null}
                        {editable ? (
                            <Button
                                variant="outline"
                                disabled={busy}
                                onClick={() => void handleSave()}
                            >
                                {t("common.save")}
                            </Button>
                        ) : null}
                        {editable ? (
                            <Can module="deliveries" action="post">
                                <Button
                                    disabled={busy}
                                    onClick={() => void handleValidate()}
                                >
                                    {t("deliveries.validate")}
                                </Button>
                            </Can>
                        ) : null}
                        {note.status === "validated" ? (
                            <Can module="deliveries" action="post">
                                <Button
                                    variant="outline"
                                    onClick={() => setCancel(true)}
                                >
                                    {t("deliveries.cancel")}
                                </Button>
                            </Can>
                        ) : null}
                    </div>
                </CardContent>
            </Card>
        </>
    );
}

/** The options with the current value, also when it is no longer listed. */
function withCurrent(
    options: { value: string; title: string }[],
    current: { value: string; title: string } | null,
) {
    if (current === null || options.some((o) => o.value === current.value))
        return options;
    return [current, ...options];
}
