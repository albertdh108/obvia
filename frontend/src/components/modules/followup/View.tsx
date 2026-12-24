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

import React, { useCallback, useEffect, useMemo } from "react";
import { Link, useParams } from "react-router";
import { useTranslation } from "react-i18next";
import { Button, Input } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
import { Textarea } from "@/components/ui/textarea";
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
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import type { ApiResult } from "@/lib/api/types";
import { formatAmount } from "@/lib/amount";
import { openPopup, updateWindowWithPdfData } from "@/lib/utils.ts";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import { listTaxes } from "@/components/modules/sales/lib/slice";
import { taxTitle } from "@/components/modules/sales/document_helpers";
import type { SelectOptionList } from "@/lib/interface";
import {
    block,
    customer as loadCustomer,
    exclude,
    interestInvoice,
    letter,
    note as saveNote,
    postpone,
    preview,
    send,
} from "./lib/slice";
import type {
    Credit,
    CustomerDetail,
    FollowupItem,
    HistoryEntry,
} from "./lib/schemas";
import {
    creditKind,
    hasUnknownMail,
    skipReason,
    statusVariant,
} from "./lib/helpers";
import { FOLLOWUP_ROUTE } from "./List";

type PdfResult = ApiResult<Uint8Array<ArrayBuffer>>;

/** Opens a PDF answer in a new window. */
function openPdf(load: () => Promise<PdfResult>) {
    const handler = openPopup();
    if (!handler) return;
    load()
        .then((result) =>
            handleApiResult(result, {
                onSuccess: (data) => updateWindowWithPdfData(handler, data),
                onError: () => handler.close(),
            }),
        )
        .catch(() => handler.close());
}

function hasCharges(item: FollowupItem): boolean {
    const c = item.charges;
    return (
        c !== null &&
        c !== undefined &&
        (Number(c.interest) !== 0 || Number(c.indemnity) !== 0)
    );
}

/**
 * The follow-up of one customer (Odoo: the follow-up report of a partner):
 * his overdue items, what to send, and the history.
 */
export default function FollowupView() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const { id = "" } = useParams();
    const canUpdate = useCan("followup", "update");
    const canInvoice = useCan("sales_invoices", "create");
    const [detail, setDetail] = React.useState<CustomerDetail | null>(null);
    const [to, setTo] = React.useState("");
    const [until, setUntil] = React.useState("");
    const [noteText, setNoteText] = React.useState("");
    const [taxId, setTaxId] = React.useState("");
    const [taxes, setTaxes] = React.useState<SelectOptionList>([]);
    const [busy, setBusy] = React.useState(false);

    const reload = useCallback(() => {
        dispatch(loadCustomer({ id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setDetail(data);
                        setTo((current) => current || (data.email ?? ""));
                        setNoteText(data.note);
                        setUntil(data.postponed_until ?? "");
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, id]);

    useEffect(() => {
        reload();
    }, [reload]);

    const charged = useMemo(
        () => detail?.items.some(hasCharges) ?? false,
        [detail],
    );

    useEffect(() => {
        if (!charged || !canUpdate || !canInvoice) return;
        dispatch(listTaxes({ silent: true }))
            .unwrap()
            .then((result) => {
                if (result.kind !== "success") return;
                setTaxes(
                    result.data.data
                        .filter((tax) => tax.status === "active")
                        .map((tax) => ({
                            value: tax.id,
                            title: taxTitle(tax),
                        })),
                );
            })
            .catch(() => undefined);
    }, [charged, canUpdate, canInvoice, dispatch]);

    /** Runs an action, then shows `done` and reloads. */
    const act = (
        run: () => Promise<ApiResult<unknown, unknown>>,
        done: string,
    ) => {
        setBusy(true);
        run()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => {
                        toast.add({ type: "success", title: done });
                        reload();
                    },
                }),
            )
            .catch(() => undefined)
            .finally(() => setBusy(false));
    };

    if (detail === null) return null;

    const sendEmail = () =>
        act(
            () =>
                dispatch(
                    send({ customer_id: id, channel: "email", to }),
                ).unwrap(),
            t("followup.sent"),
        );

    const printLetter = () => {
        const handler = openPopup();
        if (!handler) return;
        setBusy(true);
        dispatch(send({ customer_id: id, channel: "letter" }))
            .unwrap()
            .then(async (result) => {
                if (result.kind !== "success") {
                    handler.close();
                    handleApiResult(result, {});
                    return;
                }
                const pdf = await dispatch(
                    letter({ id: result.data.data.communication_id }),
                ).unwrap();
                handleApiResult(pdf, {
                    onSuccess: (data) => updateWindowWithPdfData(handler, data),
                    onError: () => handler.close(),
                });
                reload();
            })
            .catch(() => handler.close())
            .finally(() => setBusy(false));
    };

    const lang = detail.language;
    const letterLevel = detail.levels.find(
        (level) => level.sequence === detail.letter_level,
    );
    const letterName = letterLevel
        ? (letterLevel.names[lang] ??
          letterLevel.names.nl ??
          String(letterLevel.sequence))
        : null;

    return (
        <div className="space-y-6">
            <Card>
                <CardHeader className="flex flex-row items-center justify-between gap-2">
                    <CardTitle className="flex items-center gap-3">
                        <Link
                            className="underline"
                            to={`/vevo/reszletek/${id}`}
                        >
                            {detail.customer_name}
                        </Link>
                        <Badge variant={statusVariant(detail.status)}>
                            {t(`followup.status.${detail.status}`)}
                        </Badge>
                        <Badge variant="outline">
                            {t(
                                `followup.debtor.${detail.debtor === "consumer" ? "consumer" : "enterprise"}`,
                            )}
                        </Badge>
                    </CardTitle>
                    <Button
                        variant="outline"
                        onClick={() =>
                            openPdf(() => dispatch(preview({ id })).unwrap())
                        }
                        disabled={detail.overdue_count === 0}
                    >
                        {t("followup.preview")}
                    </Button>
                </CardHeader>
                <CardContent className="space-y-4">
                    <dl className="grid gap-2 text-sm md:grid-cols-4">
                        <div>
                            <dt className="text-muted-foreground">
                                {t("followup.level")}
                            </dt>
                            <dd>{detail.level_name ?? "-"}</dd>
                        </div>
                        <div>
                            <dt className="text-muted-foreground">
                                {t("followup.next_reminder")}
                            </dt>
                            <dd>{formatDate(detail.next_reminder) || "-"}</dd>
                        </div>
                        <div>
                            <dt className="text-muted-foreground">
                                {t("followup.total_overdue")}
                            </dt>
                            <dd>{formatAmount(detail.total_overdue)}</dd>
                        </div>
                        <div>
                            <dt className="text-muted-foreground">
                                {t("followup.total_open")}
                            </dt>
                            <dd>{formatAmount(detail.total_open)}</dd>
                        </div>
                        {Number(detail.credit) !== 0 ? (
                            <div>
                                <dt className="text-muted-foreground">
                                    {t("followup.credit")}
                                </dt>
                                <dd>-{formatAmount(detail.credit)}</dd>
                            </div>
                        ) : null}
                    </dl>
                    {hasUnknownMail(detail.history) ? (
                        <p className="rounded-md border border-destructive p-2 text-sm text-destructive">
                            {t("followup.sending_warning")}
                        </p>
                    ) : null}
                    {letterName !== null ? (
                        <p className="text-sm">
                            {t("followup.letter_level", { level: letterName })}
                            {detail.level_due === null ||
                            detail.level_due === undefined
                                ? ` ${t("followup.repeat_hint")}`
                                : ""}
                        </p>
                    ) : null}
                    {canUpdate ? (
                        <FieldGroup className="grid items-end gap-4 md:grid-cols-4">
                            <Field className="md:col-span-2">
                                <FieldLabel htmlFor="followup_to">
                                    {t("followup.email_to")}
                                </FieldLabel>
                                <Input
                                    id="followup_to"
                                    type="email"
                                    value={to}
                                    onChange={(e) => setTo(e.target.value)}
                                />
                            </Field>
                            <Button
                                onClick={sendEmail}
                                disabled={
                                    busy ||
                                    detail.overdue_count === 0 ||
                                    to === ""
                                }
                            >
                                {t("followup.send_email")}
                            </Button>
                            <Button
                                variant="outline"
                                onClick={printLetter}
                                disabled={busy || detail.overdue_count === 0}
                            >
                                {t("followup.print")}
                            </Button>
                            <Field>
                                <FieldLabel htmlFor="followup_until">
                                    {t("followup.postpone_until")}
                                </FieldLabel>
                                <Input
                                    id="followup_until"
                                    type="date"
                                    min={today()}
                                    value={until}
                                    onChange={(e) => setUntil(e.target.value)}
                                />
                            </Field>
                            <Button
                                variant="outline"
                                disabled={busy}
                                onClick={() =>
                                    act(
                                        () =>
                                            dispatch(
                                                postpone({
                                                    customer_id: id,
                                                    until:
                                                        until === ""
                                                            ? null
                                                            : until,
                                                }),
                                            ).unwrap(),
                                        t("followup.saved"),
                                    )
                                }
                            >
                                {t("followup.do_it_later")}
                            </Button>
                            <Button
                                variant="outline"
                                disabled={busy}
                                onClick={() =>
                                    act(
                                        () =>
                                            dispatch(
                                                exclude({
                                                    customer_id: id,
                                                    excluded: !detail.excluded,
                                                }),
                                            ).unwrap(),
                                        t("followup.saved"),
                                    )
                                }
                            >
                                {detail.excluded
                                    ? t("followup.include")
                                    : t("followup.exclude")}
                            </Button>
                            <Field className="md:col-span-3">
                                <FieldLabel htmlFor="followup_note">
                                    {t("followup.note")}
                                </FieldLabel>
                                <Textarea
                                    id="followup_note"
                                    value={noteText}
                                    onChange={(e) =>
                                        setNoteText(e.target.value)
                                    }
                                />
                            </Field>
                            <Button
                                variant="outline"
                                disabled={busy || noteText === detail.note}
                                onClick={() =>
                                    act(
                                        () =>
                                            dispatch(
                                                saveNote({
                                                    customer_id: id,
                                                    note: noteText,
                                                }),
                                            ).unwrap(),
                                        t("followup.saved"),
                                    )
                                }
                            >
                                {t("followup.save_note")}
                            </Button>
                        </FieldGroup>
                    ) : null}
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle>{t("followup.items")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-4">
                    <Items
                        items={detail.items}
                        canUpdate={canUpdate}
                        busy={busy}
                        onBlock={(item) =>
                            act(
                                () =>
                                    dispatch(
                                        block({
                                            target: item.target,
                                            id: item.id,
                                            blocked: !item.blocked,
                                            note: "",
                                        }),
                                    ).unwrap(),
                                t("followup.saved"),
                            )
                        }
                    />
                    {detail.credits.length > 0 ? (
                        <Credits credits={detail.credits} />
                    ) : null}
                    {charged && canUpdate && canInvoice ? (
                        <FieldGroup className="grid items-end gap-4 md:grid-cols-3">
                            <Field>
                                <FieldLabel htmlFor="followup_tax">
                                    {t("followup.interest_tax")}
                                </FieldLabel>
                                <OptionSelect
                                    id="followup_tax"
                                    options={taxes}
                                    value={taxId}
                                    onChange={setTaxId}
                                />
                            </Field>
                            <Button
                                variant="outline"
                                disabled={busy || taxId === ""}
                                onClick={() =>
                                    act(
                                        () =>
                                            dispatch(
                                                interestInvoice({
                                                    customer_id: id,
                                                    tax_id: taxId,
                                                }),
                                            ).unwrap(),
                                        t("followup.interest_created"),
                                    )
                                }
                            >
                                {t("followup.interest_invoice")}
                            </Button>
                        </FieldGroup>
                    ) : null}
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle>{t("followup.history")}</CardTitle>
                </CardHeader>
                <CardContent>
                    <History
                        entries={detail.history}
                        onOpen={(communication) =>
                            openPdf(() =>
                                dispatch(
                                    letter({ id: communication }),
                                ).unwrap(),
                            )
                        }
                    />
                </CardContent>
            </Card>
            <p>
                <Link className="underline" to={`${FOLLOWUP_ROUTE}/lista`}>
                    {t("nav.followup")}
                </Link>
            </p>
        </div>
    );
}

function Items({
    items,
    canUpdate,
    busy,
    onBlock,
}: {
    items: FollowupItem[];
    canUpdate: boolean;
    busy: boolean;
    onBlock: (item: FollowupItem) => void;
}) {
    const { t } = useTranslation();
    if (items.length === 0) {
        return <p className="text-muted-foreground">{t("followup.nothing")}</p>;
    }
    return (
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>{t("followup.number")}</TableHead>
                    <TableHead>{t("followup.date")}</TableHead>
                    <TableHead>{t("followup.due_date")}</TableHead>
                    <TableHead className="text-right">
                        {t("followup.days_overdue")}
                    </TableHead>
                    <TableHead className="text-right">
                        {t("followup.amount")}
                    </TableHead>
                    <TableHead className="text-right">
                        {t("followup.open_amount")}
                    </TableHead>
                    <TableHead>{t("followup.level")}</TableHead>
                    <TableHead className="text-right">
                        {t("followup.interest")}
                    </TableHead>
                    <TableHead className="text-right">
                        {t("followup.indemnity")}
                    </TableHead>
                    <TableHead />
                </TableRow>
            </TableHeader>
            <TableBody>
                {items.map((item) => (
                    <TableRow key={item.id}>
                        <TableCell>
                            {item.target === "invoice" ? (
                                <Link
                                    className="underline"
                                    to={`/szamla/reszletek/${item.id}`}
                                >
                                    {item.number}
                                </Link>
                            ) : (
                                item.number
                            )}
                            {item.blocked ? (
                                <Badge variant="outline" className="ml-2">
                                    {t("followup.blocked")}
                                </Badge>
                            ) : null}
                        </TableCell>
                        <TableCell>{formatDate(item.date)}</TableCell>
                        <TableCell>{formatDate(item.due_date)}</TableCell>
                        <TableCell className="text-right">
                            {item.days_overdue > 0 ? item.days_overdue : ""}
                        </TableCell>
                        <TableCell className="text-right">
                            {formatAmount(item.amount)}
                        </TableCell>
                        <TableCell className="text-right">
                            {formatAmount(item.open_amount)}
                        </TableCell>
                        <TableCell>
                            {item.level > 0 ? item.level : ""}
                            {item.level_due
                                ? ` → ${item.level_due}${item.repeat ? ` (${t("followup.repeat")})` : ""}`
                                : ""}
                        </TableCell>
                        <TableCell className="text-right">
                            {item.charges
                                ? formatAmount(item.charges.interest)
                                : ""}
                            {item.charges?.waiting_until ? (
                                <div className="text-xs text-muted-foreground">
                                    {t("followup.waiting_until", {
                                        date: formatDate(
                                            item.charges.waiting_until,
                                        ),
                                    })}
                                </div>
                            ) : null}
                            {item.charges?.invoiced_until ? (
                                <div className="text-xs text-muted-foreground">
                                    {t("followup.invoiced_until", {
                                        date: formatDate(
                                            item.charges.invoiced_until,
                                        ),
                                    })}
                                </div>
                            ) : null}
                            {item.charges?.rate_missing_from ? (
                                <div className="text-xs text-muted-foreground">
                                    {t("followup.rate_missing", {
                                        date: formatDate(
                                            item.charges.rate_missing_from,
                                        ),
                                    })}
                                </div>
                            ) : null}
                        </TableCell>
                        <TableCell className="text-right">
                            {item.charges
                                ? formatAmount(item.charges.indemnity)
                                : ""}
                            {item.charges?.indemnity_invoiced ? (
                                <div className="text-xs text-muted-foreground">
                                    {t("followup.indemnity_invoiced")}
                                </div>
                            ) : null}
                        </TableCell>
                        <TableCell className="text-right">
                            {canUpdate ? (
                                <Button
                                    size="sm"
                                    variant="ghost"
                                    disabled={busy}
                                    onClick={() => onBlock(item)}
                                >
                                    {item.blocked
                                        ? t("followup.unblock")
                                        : t("followup.block")}
                                </Button>
                            ) : null}
                        </TableCell>
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    );
}

const WHAT = [
    "email",
    "letter",
    "postponed",
    "excluded",
    "included",
    "blocked",
    "unblocked",
    "note_changed",
    "levels_changed",
    "settings_changed",
    "interest_invoice",
    "auto_skipped",
] as const;

function History({
    entries,
    onOpen,
}: {
    entries: HistoryEntry[];
    onOpen: (communication: string) => void;
}) {
    const { t } = useTranslation();
    if (entries.length === 0) {
        return (
            <p className="text-muted-foreground">{t("followup.no_history")}</p>
        );
    }
    return (
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>{t("followup.date")}</TableHead>
                    <TableHead>{t("followup.what")}</TableHead>
                    <TableHead>{t("followup.level")}</TableHead>
                    <TableHead>{t("followup.by")}</TableHead>
                    <TableHead>{t("followup.email_to")}</TableHead>
                    <TableHead />
                </TableRow>
            </TableHeader>
            <TableBody>
                {entries.map((entry, index) => {
                    const what = (WHAT as readonly string[]).includes(
                        entry.what,
                    )
                        ? t(
                              `followup.history_what.${entry.what as (typeof WHAT)[number]}`,
                          )
                        : entry.what;
                    const reason = skipReason(entry);
                    const status =
                        entry.status === "sending" || entry.status === "failed"
                            ? entry.status
                            : null;
                    return (
                        <TableRow key={`${entry.at}-${index}`}>
                            <TableCell>
                                {new Date(entry.at).toLocaleString()}
                            </TableCell>
                            <TableCell>
                                {what}
                                {reason
                                    ? ` (${t(`followup.skip_reason.${reason}`)})`
                                    : ""}
                                {status ? (
                                    <Badge
                                        variant="destructive"
                                        className="ml-2"
                                    >
                                        {t(`followup.mail_status.${status}`)}
                                    </Badge>
                                ) : null}
                            </TableCell>
                            <TableCell>{entry.level_name ?? ""}</TableCell>
                            <TableCell>
                                {entry.by ?? t("followup.by_system")}
                            </TableCell>
                            <TableCell>{entry.email_to ?? ""}</TableCell>
                            <TableCell className="text-right">
                                {entry.communication_id ? (
                                    <Button
                                        size="sm"
                                        variant="ghost"
                                        onClick={() =>
                                            onOpen(entry.communication_id ?? "")
                                        }
                                    >
                                        PDF
                                    </Button>
                                ) : null}
                            </TableCell>
                        </TableRow>
                    );
                })}
            </TableBody>
        </Table>
    );
}

function Credits({ credits }: { credits: Credit[] }) {
    const { t } = useTranslation();
    return (
        <div className="space-y-2">
            <h3 className="font-medium">{t("followup.credits_title")}</h3>
            <p className="text-sm text-muted-foreground">
                {t("followup.credits_hint")}
            </p>
            <Table>
                <TableBody>
                    {credits.map((credit, index) => (
                        <TableRow
                            key={`${credit.kind}-${credit.number}-${index}`}
                        >
                            <TableCell>
                                {t(
                                    `followup.credit_kind.${creditKind(credit)}`,
                                )}
                            </TableCell>
                            <TableCell>{credit.number}</TableCell>
                            <TableCell>{formatDate(credit.date)}</TableCell>
                            <TableCell className="text-right">
                                -{formatAmount(credit.amount)}
                            </TableCell>
                        </TableRow>
                    ))}
                </TableBody>
            </Table>
        </div>
    );
}
