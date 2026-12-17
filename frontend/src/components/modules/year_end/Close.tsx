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
import { Link, useParams } from "react-router";
import { AlertTriangle, CircleCheck, CircleX, Lock } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input } from "@/components/ui";
import { Alert, AlertDescription } from "@/components/ui/alert";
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
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { apiToCents, formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import {
    ADDITION_FIELDS,
    ALLOCATION_ACCOUNT,
    type AllocationField,
    type AllocationForm,
    allocationToApi,
    blockingChecks,
    carryForward,
    counterAccount,
    emptyAllocation,
    invalidFields,
    WITHDRAWAL_FIELDS,
} from "./lib/allocation";
import type {
    YearEndClosed,
    YearEndPreview,
    YearEndSimulation,
} from "./lib/schemas";
import { close, preview, simulate } from "./lib/slice";
import { entryRoute } from "./lib/route";
import { PreviewLines } from "./PreviewLines";
import { Can } from "@/components/modules/access/Can";

const SIMULATE_DELAY_MS = 400;

/** Result, allocation and closing of a fiscal year. */
export default function Close() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const id = useParams()["id"];
    const [data, setData] = React.useState<YearEndPreview | null>(null);
    const [form, setForm] = React.useState<AllocationForm>(emptyAllocation);
    const [simulated, setSimulated] = React.useState<{
        key: string;
        data: YearEndSimulation;
    } | null>(null);
    const [confirm, setConfirm] = React.useState(false);
    const [busy, setBusy] = React.useState(false);
    const [closed, setClosed] = React.useState<YearEndClosed | null>(null);

    const load = useCallback(async () => {
        if (typeof id !== "string") return;
        const result = await dispatch(preview({ fiscal_year_id: id })).unwrap();
        handleApiResult(result, { onSuccess: ({ data }) => setData(data) });
    }, [dispatch, id]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    const invalid = invalidFields(form);
    const open = data?.fiscal_year.status === "open";

    // The entries are simulated on the server shortly after each change.
    useEffect(() => {
        if (typeof id !== "string" || !open || invalid.length > 0) return;
        const allocation = allocationToApi(form);
        const key = JSON.stringify(allocation);
        let request: { abort: () => void } | null = null;
        const timer = setTimeout(() => {
            const pending = dispatch(
                simulate({ fiscal_year_id: id, allocation, silent: true }),
            );
            request = pending;
            pending
                .unwrap()
                .then((result) =>
                    handleApiResult(result, {
                        onSuccess: ({ data }) => setSimulated({ key, data }),
                    }),
                )
                .catch(() => undefined);
        }, SIMULATE_DELAY_MS);
        return () => {
            clearTimeout(timer);
            request?.abort();
        };
        // `invalid` follows from `form`.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [dispatch, id, open, form]);

    if (data === null) return null;

    const year = data.fiscal_year;
    const blocking = blockingChecks(data.checks);
    // The simulation only counts when it is for the amounts on the screen.
    const current =
        invalid.length === 0 ? JSON.stringify(allocationToApi(form)) : null;
    const simulation =
        simulated && simulated.key === current ? simulated.data : null;
    // The previous simulation stays visible while a new one is computed.
    const shown = simulated?.data ?? null;
    const warnings = data.checks.filter((check) => check.level !== "error");
    // The server's figure once simulated, the local one while typing.
    const remainderCents = simulation
        ? apiToCents(simulation.carry_forward)
        : carryForward(data.result_to_allocate, form);
    // Errors only of the simulation of the amounts on the screen.
    const simulationErrors = simulation?.errors ?? [];
    const fieldErrors = simulation?.field_errors ?? {};
    const fieldError = (field: AllocationField) => fieldErrors[field] ?? null;
    const canClose =
        open &&
        !closed &&
        blocking.length === 0 &&
        invalid.length === 0 &&
        simulation !== null &&
        (simulation.errors ?? []).length === 0 &&
        Object.values(simulation.field_errors ?? {}).every((error) => !error) &&
        !busy;

    const set = (field: AllocationField, value: string) =>
        setForm((previous) => ({ ...previous, [field]: value }));

    const handleClose = async () => {
        setConfirm(false);
        setBusy(true);
        let result;
        try {
            result = await dispatch(
                close({
                    fiscal_year_id: year.id,
                    updated_at: year.updated_at ?? "",
                    result_to_allocate: data.result_to_allocate,
                    allocation: allocationToApi(form),
                }),
            ).unwrap();
        } finally {
            setBusy(false);
        }
        if (result.kind === "http_error" && result.status === 409) {
            // The year or its result changed since the preview: show the
            // current figures (the message says so).
            load().catch(() => undefined);
        }
        handleApiResult(result, {
            onSuccess: ({ data: done }) => {
                setClosed(done);
                toast.add({
                    type: "success",
                    title: t("year_end.closed_message"),
                });
                load().catch(() => undefined);
            },
        });
    };

    const amountField = (field: AllocationField) => {
        const counter = counterAccount(field, data.accounts);
        return (
            <Field
                key={field}
                data-invalid={invalid.includes(field) || !!fieldError(field)}
            >
                <FieldLabel htmlFor={`allocation_${field}`}>
                    {t(`year_end.fields.${field}`)}{" "}
                    <span className="text-muted-foreground font-normal">
                        ({ALLOCATION_ACCOUNT[field]}
                        {counter ? ` / ${counter}` : ""})
                    </span>
                </FieldLabel>
                <Input
                    id={`allocation_${field}`}
                    inputMode="decimal"
                    className="text-right"
                    value={form[field]}
                    disabled={!open || closed !== null}
                    onChange={(e) => set(field, e.target.value)}
                    aria-invalid={
                        invalid.includes(field) || !!fieldError(field)
                    }
                />
                <FieldErrorV2 error={fieldError(field)} />
            </Field>
        );
    };

    /** Links to the allocation and opening entry of a closed year. */
    const entryLinks = (entries: {
        allocation_entry_id?: string | null;
        opening_entry_id?: string | null;
    }) =>
        entries.allocation_entry_id || entries.opening_entry_id ? (
            <p className="flex gap-4">
                {entries.allocation_entry_id ? (
                    <Link
                        className="underline"
                        to={entryRoute(entries.allocation_entry_id)}
                    >
                        {t("year_end.allocation_entry")}
                    </Link>
                ) : null}
                {entries.opening_entry_id ? (
                    <Link
                        className="underline"
                        to={entryRoute(entries.opening_entry_id)}
                    >
                        {t("year_end.opening_entry")}
                    </Link>
                ) : null}
            </p>
        ) : null;

    const resultRow = (label: string, value: string, testId: string) => (
        <div className="flex justify-between py-1" data-testid={testId}>
            <span>{label}</span>
            <span className="tabular-nums">{formatAmount(value)}</span>
        </div>
    );

    return (
        <>
            <AlertDialog open={confirm}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("year_end.confirm_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {t("year_end.confirm_text", {
                                name: year.name,
                                next: data.next_fiscal_year?.name ?? "",
                            })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setConfirm(false)}>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction onClick={handleClose}>
                            {t("year_end.close")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <Card>
                <CardHeader>
                    <CardTitle>
                        {t("year_end.title", { name: year.name })}
                    </CardTitle>
                </CardHeader>
                <CardContent className="space-y-6">
                    <p className="text-sm text-muted-foreground">
                        {formatDate(year.start_date)} -{" "}
                        {formatDate(year.end_date)}
                        {data.next_fiscal_year
                            ? ` · ${t("year_end.next_year")}: ${data.next_fiscal_year.name}`
                            : ""}
                    </p>

                    {closed ? (
                        <Alert data-testid="year-end-done">
                            <Lock />
                            <AlertDescription>
                                <p>{t("year_end.closed_message")}</p>
                                {entryLinks(closed)}
                            </AlertDescription>
                        </Alert>
                    ) : !open ? (
                        <Alert data-testid="year-end-already-closed">
                            <Lock />
                            <AlertDescription>
                                <p>{t("year_end.already_closed")}</p>
                                {entryLinks(data)}
                            </AlertDescription>
                        </Alert>
                    ) : null}

                    {open && !closed && data.checks.length === 0 ? (
                        <p
                            className="flex items-center gap-2 text-green-700"
                            data-testid="checks-ok"
                        >
                            <CircleCheck className="size-4" />
                            {t("year_end.checks_ok")}
                        </p>
                    ) : null}

                    {open && data.checks.length > 0 ? (
                        <section>
                            <h3 className="font-semibold mb-2">
                                {t("year_end.checks")}
                            </h3>
                            <ul className="space-y-1" data-testid="checks">
                                {[...blocking, ...warnings].map((check) => (
                                    <li
                                        key={check.code}
                                        className={
                                            check.level === "error"
                                                ? "flex items-center gap-2 text-destructive"
                                                : "flex items-center gap-2 text-orange-600"
                                        }
                                        data-level={check.level}
                                    >
                                        {check.level === "error" ? (
                                            <CircleX className="size-4" />
                                        ) : (
                                            <AlertTriangle className="size-4" />
                                        )}
                                        <span>
                                            {check.message}
                                            {check.count != null &&
                                            String(check.count) !== "0"
                                                ? ` (${check.count})`
                                                : ""}
                                        </span>
                                    </li>
                                ))}
                            </ul>
                        </section>
                    ) : null}

                    <section className="max-w-md">
                        <h3 className="font-semibold mb-2">
                            {t("year_end.result")}
                        </h3>
                        {resultRow(
                            t("year_end.result_of_year"),
                            data.result_of_year,
                            "result-of-year",
                        )}
                        {resultRow(
                            t("year_end.carried_forward"),
                            data.carried_forward,
                            "carried-forward",
                        )}
                        <div className="border-t font-semibold">
                            {resultRow(
                                t("year_end.result_to_allocate"),
                                data.result_to_allocate,
                                "result-to-allocate",
                            )}
                        </div>
                    </section>

                    {open && !closed ? (
                        <section>
                            <h3 className="font-semibold mb-2">
                                {t("year_end.allocation")}
                            </h3>
                            <p className="text-sm text-muted-foreground mb-3">
                                {t("year_end.allocation_hint")}
                            </p>
                            <div className="grid gap-6 md:grid-cols-2">
                                <FieldGroup className="grid gap-3">
                                    <h4 className="text-sm font-medium">
                                        {t("year_end.withdrawals")}
                                    </h4>
                                    {WITHDRAWAL_FIELDS.map(amountField)}
                                </FieldGroup>
                                <FieldGroup className="grid gap-3">
                                    <h4 className="text-sm font-medium">
                                        {t("year_end.additions")}
                                    </h4>
                                    {ADDITION_FIELDS.map(amountField)}
                                </FieldGroup>
                            </div>
                            <div
                                className="mt-4 flex max-w-md justify-between border-t pt-2 font-semibold"
                                data-testid="carry-forward"
                            >
                                <span>
                                    {remainderCents === 0
                                        ? t("year_end.nothing_to_carry_forward")
                                        : remainderCents > 0
                                          ? `${t("year_end.profit_to_carry_forward")} (693)`
                                          : `${t("year_end.loss_to_carry_forward")} (793)`}
                                </span>
                                <span className="tabular-nums">
                                    {formatAmount(Math.abs(remainderCents))}
                                </span>
                            </div>
                            {invalid.length > 0 ? (
                                <p className="text-sm text-destructive mt-2">
                                    {t("year_end.invalid_amounts")}
                                </p>
                            ) : null}
                            {simulationErrors.length > 0 ? (
                                <Alert
                                    variant="destructive"
                                    className="mt-3"
                                    data-testid="simulation-errors"
                                >
                                    <CircleX />
                                    <AlertDescription>
                                        <ul>
                                            {simulationErrors.map((error) => (
                                                <li key={error}>{error}</li>
                                            ))}
                                        </ul>
                                    </AlertDescription>
                                </Alert>
                            ) : null}
                        </section>
                    ) : null}

                    {open && !closed && shown ? (
                        <>
                            <PreviewLines
                                title={t("year_end.allocation_entry_preview", {
                                    date: formatDate(year.end_date),
                                })}
                                empty={t("year_end.nothing_to_allocate")}
                                lines={shown.allocation_lines}
                                testId="allocation-lines"
                            />
                            <PreviewLines
                                title={t("year_end.opening_entry_preview", {
                                    date: formatDate(
                                        data.next_fiscal_year?.start_date,
                                    ),
                                })}
                                empty={t("year_end.nothing_to_open")}
                                lines={shown.opening_lines}
                                showContact
                                testId="opening-lines"
                            />
                        </>
                    ) : null}

                    {open && !closed ? (
                        <div className="flex justify-end">
                            <Can module="year_end" action="close">
                                <Button
                                    style={{ color: "green" }}
                                    variant="outline"
                                    disabled={!canClose}
                                    onClick={() => setConfirm(true)}
                                >
                                    {t("year_end.close")} <Lock color="green" />
                                </Button>
                            </Can>
                        </div>
                    ) : null}
                </CardContent>
            </Card>
        </>
    );
}
