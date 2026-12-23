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
import { useNavigate, useParams } from "react-router";
import { useTranslation } from "react-i18next";
import { Button, Checkbox, Input } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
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
import { toast } from "@/components/ui/toast-lib";
import { useAuth } from "@/hooks/use_auth";
import { handleApiResult } from "@/lib/api/handleApiResult";
import type { ApiResult } from "@/lib/api/types";
import { apiToCents, formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { Can } from "@/components/modules/access/Can";
import { useCan } from "@/components/modules/access/lib/use_access";
import { formatDate } from "@/components/modules/accounting_shared/format";
import type { BatchFull, OpenBankLine, Payment } from "./lib/schemas";
import type { BatchStep } from "./lib/service";
import {
    batch as getBatch,
    batchStep,
    downloadXml,
    list,
    openBankLines,
    reconcile,
    updateBatch,
} from "./lib/slice";
import { BATCH_ROUTE } from "./lib/route";
import { batchActions, eventLabel } from "./lib/helpers";
import { BatchStatusBadge } from "./Batches";
import { NotExecutedBadge, PaymentStatusBadge } from "./List";

const DONE = {
    submit: "payments.done_submit",
    approve: "payments.done_approve",
    validate: "payments.done_validate",
    cancel: "payments.done_cancel",
} as const;

type BatchResult = ApiResult<{ data: BatchFull }>;

/** Reconcile the batch with one bank line, without the payments not executed. */
function Reconcile({
    data,
    onDone,
}: {
    data: BatchFull;
    onDone: (result: BatchResult) => void;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [lines, setLines] = React.useState<OpenBankLine[]>([]);
    const [line, setLine] = React.useState("");
    const [exclude, setExclude] = React.useState<Set<string>>(new Set());
    useEffect(() => {
        dispatch(openBankLines({ uuid: data.id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setLines(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, data.id]);
    const open = data.payments.filter(
        (p) => p.status === "in_process" && p.not_executed !== true,
    );
    const total = open
        .filter((p) => !exclude.has(p.id))
        .reduce((sum, p) => sum + apiToCents(p.amount), 0);
    const submit = async () => {
        const result = await dispatch(
            reconcile({ id: data.id, line_id: line, exclude: [...exclude] }),
        ).unwrap();
        onDone(result);
    };
    return (
        <div className="grid gap-3 rounded-md border p-4">
            <h3 className="font-medium">{t("payments.reconcile")}</h3>
            <p className="text-sm text-muted-foreground">
                {t("payments.reconcile_hint", { amount: formatAmount(total) })}
            </p>
            <Select value={line} onValueChange={setLine}>
                <SelectTrigger
                    aria-label={t("payments.bank_line")}
                    className="w-full"
                >
                    <SelectValue placeholder={t("payments.bank_line")} />
                </SelectTrigger>
                <SelectContent>
                    {lines.map((l) => (
                        <SelectItem key={l.id} value={l.id}>
                            {[
                                formatDate(l.entry_date),
                                formatAmount(l.amount),
                                l.counterparty_name,
                                l.end_to_end_id ?? l.communication,
                            ]
                                .filter(Boolean)
                                .join(" · ")}
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
            {open.length > 1 ? (
                <div className="grid gap-1">
                    <span className="text-sm">
                        {t("payments.not_executed")}
                    </span>
                    {open.map((p) => (
                        <label key={p.id} className="flex items-center gap-2">
                            <Checkbox
                                checked={exclude.has(p.id)}
                                onCheckedChange={(checked) => {
                                    const next = new Set(exclude);
                                    if (checked === true) next.add(p.id);
                                    else next.delete(p.id);
                                    setExclude(next);
                                }}
                            />
                            <span className="font-mono text-sm">
                                {p.reference}
                            </span>
                            <span className="text-sm">
                                {p.creditor_name} {formatAmount(p.amount)}
                            </span>
                        </label>
                    ))}
                </div>
            ) : null}
            <div>
                <Button
                    disabled={line === ""}
                    onClick={() => {
                        void submit();
                    }}
                >
                    {t("payments.reconcile")}
                </Button>
            </div>
        </div>
    );
}

/** Add SEPA payments in payment, of the same journal, to an open batch. */
function AddPayments({
    data,
    onAdd,
}: {
    data: BatchFull;
    onAdd: (ids: string[]) => void;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [free, setFree] = React.useState<Payment[]>([]);
    const [picked, setPicked] = React.useState<Set<string>>(new Set());
    useEffect(() => {
        dispatch(
            list({
                status: "in_process",
                unbatched: true,
                payment_method: "sepa_ct",
            }),
        )
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data: rows }) =>
                        setFree(
                            rows.filter(
                                (p) => p.journal_id === data.journal_id,
                            ),
                        ),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, data.journal_id, data.updated_at]);
    if (free.length === 0) return null;
    return (
        <div className="grid gap-2 rounded-md border p-4">
            <h3 className="font-medium">{t("payments.add_payments")}</h3>
            {free.map((p) => (
                <label key={p.id} className="flex items-center gap-2">
                    <Checkbox
                        checked={picked.has(p.id)}
                        onCheckedChange={(checked) => {
                            const next = new Set(picked);
                            if (checked === true) next.add(p.id);
                            else next.delete(p.id);
                            setPicked(next);
                        }}
                    />
                    <span className="font-mono text-sm">{p.reference}</span>
                    <span className="text-sm">
                        {p.supplier_name} {formatAmount(p.amount)}
                    </span>
                </label>
            ))}
            <div>
                <Button
                    variant="outline"
                    disabled={picked.size === 0}
                    onClick={() => {
                        onAdd([...picked]);
                        setPicked(new Set());
                    }}
                >
                    {t("payments.add")}
                </Button>
            </div>
        </div>
    );
}

/** One batch payment: approve, validate (the SEPA file), reconcile. */
export default function BatchView() {
    const { t } = useTranslation();
    const { id } = useParams();
    const navigate = useNavigate();
    const dispatch = useAppDispatch();
    const { claims } = useAuth();
    const canUpdate = useCan("payments", "update");
    const canReconcile = useCan("bank", "update");
    const [data, setData] = React.useState<BatchFull | null>(null);
    const [date, setDate] = React.useState("");

    const show = useCallback((result: BatchResult) => {
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setData(data);
                setDate(data.execution_date);
            },
        });
    }, []);

    const load = useCallback(async () => {
        if (typeof id !== "string") return;
        show(await dispatch(getBatch({ uuid: id })).unwrap());
    }, [dispatch, id, show]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    if (data === null) return null;
    const actions = batchActions(data, claims?.sub ?? null);
    const editable = actions.edit && canUpdate;

    const change = async (add: string[], remove: string[]) => {
        const result = await dispatch(
            updateBatch({
                id: data.id,
                updated_at: data.updated_at,
                execution_date: date,
                add,
                remove,
            }),
        ).unwrap();
        show(result);
        if (result.kind !== "success" && result.kind !== "aborted") void load();
    };

    const step = async (name: BatchStep) => {
        const result = await dispatch(
            batchStep({ step: name, id: data.id }),
        ).unwrap();
        if (result.kind === "success") {
            toast.add({ type: "success", title: t(DONE[name]) });
            if (name === "cancel") {
                navigate(`${BATCH_ROUTE}/lista`);
                return;
            }
            show(result);
        } else if (result.kind !== "aborted") void load();
    };

    const download = async () => {
        const result = await dispatch(downloadXml({ id: data.id })).unwrap();
        if (result.kind !== "success") return;
        const url = URL.createObjectURL(result.data);
        const link = document.createElement("a");
        link.href = url;
        link.download = `${data.reference}.xml`.replaceAll("/", "-");
        link.click();
        setTimeout(() => URL.revokeObjectURL(url), 60_000);
    };

    const info: [string, React.ReactNode][] = [
        [t("common.status"), <BatchStatusBadge status={data.status} />],
        [t("bank.journal"), `${data.journal_code} ${data.journal_iban ?? ""}`],
        [t("payments.method"), t("payments.method_sepa_ct")],
        [
            t("payments.execution_date"),
            editable ? (
                <span className="flex gap-2">
                    <Input
                        type="date"
                        aria-label={t("payments.execution_date")}
                        className="w-44"
                        value={date}
                        onChange={(e) => setDate(e.target.value)}
                    />
                    {date !== data.execution_date ? (
                        <Button
                            variant="outline"
                            onClick={() => {
                                void change([], []);
                            }}
                        >
                            {t("common.save")}
                        </Button>
                    ) : null}
                </span>
            ) : (
                formatDate(data.execution_date)
            ),
        ],
        [t("bank.amount"), formatAmount(data.total)],
        [t("payments.prepared_by"), data.submitted_by ?? data.created_by],
    ];
    if (data.approved_by)
        info.push([t("payments.approved_by"), data.approved_by]);
    if (data.validated_by)
        info.push([t("payments.validated_by"), data.validated_by]);

    return (
        <Card>
            <CardHeader>
                <CardTitle>
                    {t("payments.batch")} {data.reference}
                </CardTitle>
            </CardHeader>
            <CardContent className="grid gap-6">
                <dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2">
                    {info.map(([label, value]) => (
                        <React.Fragment key={label}>
                            <dt className="text-muted-foreground">{label}</dt>
                            <dd>{value}</dd>
                        </React.Fragment>
                    ))}
                </dl>
                {data.approval_required && data.status === "draft" ? (
                    <p className="text-sm text-muted-foreground">
                        {t("payments.approval_note")}
                    </p>
                ) : null}
                {actions.approveOwn ? (
                    <p className="text-sm text-muted-foreground">
                        {t("payments.approve_own")}
                    </p>
                ) : null}
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>{t("payments.reference")}</TableHead>
                            <TableHead>{t("payments.vendor")}</TableHead>
                            <TableHead>IBAN</TableHead>
                            <TableHead>{t("bank.communication")}</TableHead>
                            <TableHead className="text-right">
                                {t("bank.amount")}
                            </TableHead>
                            <TableHead>{t("common.status")}</TableHead>
                            <TableHead />
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {data.payments.map((p) => (
                            <TableRow key={p.id} data-testid="batch-payment">
                                <TableCell className="font-mono">
                                    {p.reference}
                                </TableCell>
                                <TableCell>{p.creditor_name}</TableCell>
                                <TableCell className="font-mono">
                                    {p.creditor_iban}
                                </TableCell>
                                <TableCell>{p.communication}</TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(p.amount)}
                                </TableCell>
                                <TableCell>
                                    <PaymentStatusBadge status={p.status} />{" "}
                                    <NotExecutedBadge payment={p} />
                                </TableCell>
                                <TableCell>
                                    {editable ? (
                                        <Button
                                            variant="ghost"
                                            size="sm"
                                            onClick={() => {
                                                void change([], [p.id]);
                                            }}
                                        >
                                            {t("payments.remove")}
                                        </Button>
                                    ) : null}
                                </TableCell>
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
                {editable ? (
                    <AddPayments
                        data={data}
                        onAdd={(ids) => {
                            void change(ids, []);
                        }}
                    />
                ) : null}
                <div className="flex flex-wrap justify-end gap-3">
                    <Button variant="outline" onClick={() => navigate(-1)}>
                        {t("common.back")}
                    </Button>
                    {actions.cancel ? (
                        <Can module="payments" action="delete">
                            <Button
                                variant="outline"
                                onClick={() => {
                                    void step("cancel");
                                }}
                            >
                                {t("payments.cancel_batch")}
                            </Button>
                        </Can>
                    ) : null}
                    {actions.submit ? (
                        <Can module="payments" action="update">
                            <Button
                                onClick={() => {
                                    void step("submit");
                                }}
                            >
                                {t("payments.submit")}
                            </Button>
                        </Can>
                    ) : null}
                    {actions.approve ? (
                        <Can module="payments" action="approve">
                            <Button
                                onClick={() => {
                                    void step("approve");
                                }}
                            >
                                {t("payments.approve")}
                            </Button>
                        </Can>
                    ) : null}
                    {actions.validate ? (
                        <Can module="payments" action="post">
                            <Button
                                onClick={() => {
                                    void step("validate");
                                }}
                            >
                                {t("payments.validate")}
                            </Button>
                        </Can>
                    ) : null}
                    {actions.download ? (
                        <Can module="payments" action="export">
                            <Button
                                variant="outline"
                                onClick={() => {
                                    void download();
                                }}
                            >
                                {t("payments.download")}
                            </Button>
                        </Can>
                    ) : null}
                </div>
                {actions.reconcile && canReconcile ? (
                    <Reconcile
                        data={data}
                        onDone={(result) => {
                            if (result.kind === "success")
                                toast.add({
                                    type: "success",
                                    title: t("payments.done_reconcile"),
                                });
                            show(result);
                        }}
                    />
                ) : null}
                <div>
                    <h3 className="mb-2 font-medium">
                        {t("payments.history")}
                    </h3>
                    <Table>
                        <TableBody>
                            {data.events.map((e, index) => (
                                <TableRow key={`${e.at}-${index}`}>
                                    <TableCell>
                                        {new Date(e.at).toLocaleString()}
                                    </TableCell>
                                    <TableCell>
                                        {eventLabel(t, e.event)}
                                    </TableCell>
                                    <TableCell className="font-mono">
                                        {e.payment_reference ?? ""}
                                    </TableCell>
                                    <TableCell>{e.actor ?? ""}</TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </div>
            </CardContent>
        </Card>
    );
}
