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
import { useTranslation } from "react-i18next";
import { Button, Checkbox, Input, Label } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
import { ButtonGroup } from "@/components/ui/button-group";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import {
    Dialog,
    DialogContent,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { Can } from "@/components/modules/access/Can";
import { useCan } from "@/components/modules/access/lib/use_access";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectJournals } from "@/components/modules/journals/lib/slice";
import type { Payable, Payment } from "./lib/schemas";
import { cancel, createBatch, list, payables } from "./lib/slice";
import { BATCH_ROUTE } from "./lib/route";
import { methodLabel, paymentStatusLabel } from "./lib/helpers";
import { PayDialog } from "./PayDialog";

const STATUSES = ["in_process", "paid", "cancelled"] as const;

function toggle(set: Set<string>, id: string, on: boolean): Set<string> {
    const next = new Set(set);
    if (on) next.add(id);
    else next.delete(id);
    return next;
}

export function PaymentStatusBadge({ status }: { status: string }) {
    const { t } = useTranslation();
    return (
        <Badge variant={status === "paid" ? "default" : "outline"}>
            {paymentStatusLabel(t, status)}
        </Badge>
    );
}

/** The bank did not execute it when its batch was reconciled. */
export function NotExecutedBadge({ payment }: { payment: Payment }) {
    const { t } = useTranslation();
    return payment.not_executed === true ? (
        <Badge variant="destructive">{t("payments.not_executed_badge")}</Badge>
    ) : null;
}

/** The bills still to pay, with Betalen for the ones ticked. */
function Payables({ onPaid }: { onPaid: () => void }) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [rows, setRows] = React.useState<Payable[]>([]);
    const [picked, setPicked] = React.useState<Set<string>>(new Set());
    const [paying, setPaying] = React.useState<Payable[] | null>(null);

    const refresh = useCallback(() => {
        dispatch(payables({ all: true }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setRows(data);
                        setPicked(new Set());
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    const chosen = rows.filter((row) => picked.has(row.id));
    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("payments.to_pay")}</CardTitle>
            </CardHeader>
            <CardContent>
                <ButtonGroup orientation="responsive" className="ml-auto mb-5">
                    <Can module="payments" action="create">
                        <Button
                            disabled={chosen.length === 0}
                            onClick={() => setPaying(chosen)}
                        >
                            {t("payments.pay")}
                        </Button>
                    </Can>
                </ButtonGroup>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead />
                            <TableHead>{t("bank.document")}</TableHead>
                            <TableHead>{t("payments.vendor")}</TableHead>
                            <TableHead>{t("sales.due_date")}</TableHead>
                            <TableHead>{t("payments.method")}</TableHead>
                            <TableHead className="text-right">
                                {t("bank.open_amount")}
                            </TableHead>
                            <TableHead className="text-right">
                                {t("payments.status_in_process")}
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {rows.map((row) => (
                            <TableRow key={row.id} data-testid="payable-row">
                                <TableCell>
                                    <Checkbox
                                        aria-label={row.display_number}
                                        checked={picked.has(row.id)}
                                        disabled={
                                            Number(row.available) === 0 &&
                                            !picked.has(row.id)
                                        }
                                        onCheckedChange={(checked) =>
                                            setPicked(
                                                toggle(
                                                    picked,
                                                    row.id,
                                                    checked === true,
                                                ),
                                            )
                                        }
                                    />
                                </TableCell>
                                <TableCell className="font-mono">
                                    {row.display_number}{" "}
                                    <span className="text-muted-foreground">
                                        {row.supplier_number}
                                    </span>
                                </TableCell>
                                <TableCell>
                                    {row.supplier_name}{" "}
                                    {row.payment_method === "sepa_ct" &&
                                    !row.iban_trusted ? (
                                        <Badge variant="destructive">
                                            {t("payments.untrusted_short")}
                                        </Badge>
                                    ) : null}
                                </TableCell>
                                <TableCell>
                                    {formatDate(row.due_date)}
                                </TableCell>
                                <TableCell>
                                    {methodLabel(t, row.payment_method)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(row.open_amount)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {Number(row.in_payment) !== 0
                                        ? formatAmount(row.in_payment)
                                        : ""}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
                {paying ? (
                    <PayDialog
                        rows={paying}
                        onClose={() => setPaying(null)}
                        onDone={() => {
                            setPaying(null);
                            refresh();
                            onPaid();
                        }}
                    />
                ) : null}
            </CardContent>
        </Card>
    );
}

/** A new batch payment (Batchbetaling) with the ticked payments. */
function NewBatchDialog({
    paymentIds,
    onClose,
}: {
    paymentIds: string[];
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const journals = useSelectOptions(
        useCallback(() => dispatch(selectJournals({})).unwrap(), [dispatch]),
    );
    const [journal, setJournal] = React.useState("");
    const [date, setDate] = React.useState(today());

    const submit = async () => {
        const result = await dispatch(
            createBatch({
                journal_id: journal,
                execution_date: date,
                payment_ids: paymentIds,
            }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) =>
                navigate(`${BATCH_ROUTE}/reszletek/${data.id}`),
        });
    };

    return (
        <Dialog open onOpenChange={(open) => (open ? null : onClose())}>
            <DialogContent className="sm:max-w-lg">
                <DialogHeader>
                    <DialogTitle>{t("payments.new_batch")}</DialogTitle>
                </DialogHeader>
                <div className="grid grid-cols-3 items-center gap-4">
                    <Label htmlFor="batch_journal">{t("bank.journal")}</Label>
                    <div className="col-span-2">
                        <OptionCombobox
                            id="batch_journal"
                            options={journals}
                            value={journal}
                            onChange={setJournal}
                            placeholder={t("invoicing_settings.choose_journal")}
                        />
                    </div>
                    <Label htmlFor="batch_date">
                        {t("payments.execution_date")}
                    </Label>
                    <Input
                        id="batch_date"
                        type="date"
                        className="col-span-2"
                        value={date}
                        onChange={(e) => setDate(e.target.value)}
                    />
                </div>
                <DialogFooter>
                    <Button variant="outline" onClick={onClose}>
                        {t("common.cancel")}
                    </Button>
                    <Button
                        disabled={journal === ""}
                        onClick={() => {
                            void submit();
                        }}
                    >
                        {t("payments.new_batch")}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}

/** The payments (Betalingen): to pay, in payment, paid. */
export default function List() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canPay = useCan("payments", "create");
    const [status, setStatus] = React.useState<string>("in_process");
    const [data, setData] = React.useState<Payment[]>([]);
    const [picked, setPicked] = React.useState<Set<string>>(new Set());
    const [newBatch, setNewBatch] = React.useState(false);

    const refresh = useCallback(() => {
        dispatch(list({ status }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setData(data);
                        setPicked(new Set());
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, status]);

    useEffect(() => {
        refresh();
    }, [refresh]);

    const handleCancel = (id: string) => {
        dispatch(cancel({ id }))
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: refresh }))
            .catch(() => undefined);
    };

    const batchable = (p: Payment) =>
        p.status === "in_process" &&
        p.payment_method === "sepa_ct" &&
        !p.batch_id;

    return (
        <div className="grid gap-6">
            {canPay ? <Payables onPaid={refresh} /> : null}
            <Card>
                <CardHeader>
                    <CardTitle>{t("payments.payments")}</CardTitle>
                </CardHeader>
                <CardContent>
                    <ButtonGroup
                        orientation="responsive"
                        className="ml-auto mb-5"
                    >
                        <Select value={status} onValueChange={setStatus}>
                            <SelectTrigger
                                aria-label={t("common.status")}
                                className="h-9 w-44"
                            >
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {STATUSES.map((s) => (
                                    <SelectItem key={s} value={s}>
                                        {paymentStatusLabel(t, s)}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                        <Can module="payments" action="create">
                            <Button
                                variant="outline"
                                disabled={picked.size === 0}
                                onClick={() => setNewBatch(true)}
                            >
                                {t("payments.new_batch")}
                            </Button>
                        </Can>
                    </ButtonGroup>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead />
                                <TableHead>{t("payments.reference")}</TableHead>
                                <TableHead>{t("payments.date")}</TableHead>
                                <TableHead>{t("payments.vendor")}</TableHead>
                                <TableHead>{t("payments.method")}</TableHead>
                                <TableHead>{t("bank.communication")}</TableHead>
                                <TableHead>{t("payments.batch")}</TableHead>
                                <TableHead className="text-right">
                                    {t("bank.amount")}
                                </TableHead>
                                <TableHead>{t("common.status")}</TableHead>
                                <TableHead />
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {data.map((p) => (
                                <TableRow key={p.id} data-testid="payment-row">
                                    <TableCell>
                                        {batchable(p) ? (
                                            <Checkbox
                                                aria-label={p.reference}
                                                checked={picked.has(p.id)}
                                                onCheckedChange={(checked) =>
                                                    setPicked(
                                                        toggle(
                                                            picked,
                                                            p.id,
                                                            checked === true,
                                                        ),
                                                    )
                                                }
                                            />
                                        ) : null}
                                    </TableCell>
                                    <TableCell className="font-mono">
                                        {p.reference}
                                    </TableCell>
                                    <TableCell>
                                        {formatDate(p.payment_date)}
                                    </TableCell>
                                    <TableCell>{p.supplier_name}</TableCell>
                                    <TableCell>
                                        {methodLabel(t, p.payment_method)}
                                    </TableCell>
                                    <TableCell>{p.communication}</TableCell>
                                    <TableCell className="font-mono">
                                        {p.batch_id ? (
                                            <Link
                                                className="underline"
                                                to={`${BATCH_ROUTE}/reszletek/${p.batch_id}`}
                                            >
                                                {p.batch_reference}
                                            </Link>
                                        ) : null}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {formatAmount(p.amount)}
                                    </TableCell>
                                    <TableCell>
                                        <PaymentStatusBadge status={p.status} />{" "}
                                        <NotExecutedBadge payment={p} />
                                    </TableCell>
                                    <TableCell>
                                        {p.status === "in_process" &&
                                        (p.not_executed === true ||
                                            ![
                                                "validated",
                                                "reconciled",
                                            ].includes(
                                                p.batch_status ?? "",
                                            )) ? (
                                            <Can
                                                module="payments"
                                                action="delete"
                                            >
                                                <Button
                                                    variant="ghost"
                                                    size="sm"
                                                    onClick={() =>
                                                        handleCancel(p.id)
                                                    }
                                                >
                                                    {t("common.cancel")}
                                                </Button>
                                            </Can>
                                        ) : null}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    {newBatch ? (
                        <NewBatchDialog
                            paymentIds={[...picked]}
                            onClose={() => setNewBatch(false)}
                        />
                    ) : null}
                </CardContent>
            </Card>
        </div>
    );
}
