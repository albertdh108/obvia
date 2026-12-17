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
import { Button, Input, Label } from "@/components/ui";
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
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { toast } from "@/components/ui/toast-lib";
import { useAuth } from "@/hooks/use_auth";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { formatDateLocal } from "@/lib/utils.ts";
import { useAppDispatch } from "@/store/hooks.ts";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import { deleteItem, get, post, reverse } from "./lib/slice";
import type { Entry } from "./lib/schemas";
import { EntryStatus } from "./EntryStatus";
import { Can } from "@/components/modules/access/Can";

type Dialog = "post" | "reverse" | null;

export default function View() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const { claims } = useAuth();
    const id = useParams()["id"];
    const [data, setData] = React.useState<Entry | null>(null);
    const [dialog, setDialog] = React.useState<Dialog>(null);
    const [reverseDate, setReverseDate] = React.useState(today());

    const load = useCallback(async (): Promise<Entry | null> => {
        if (typeof id !== "string") return null;
        const result = await dispatch(get({ uuid: id })).unwrap();
        let loaded: Entry | null = null;
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                loaded = data;
                setData(data);
            },
        });
        return loaded;
    }, [dispatch, id]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    if (data === null) return null;
    const draft = data.status === "draft";

    // Errors (409 when the draft changed, 422 when it cannot be posted) are
    // shown by the thunk with the server's message; reloading shows the
    // current content.
    const handlePost = async () => {
        setDialog(null);
        const result = await dispatch(
            post({ id: data.id, updated_at: data.updated_at }),
        ).unwrap();
        if (result.kind === "success") {
            toast.add({ type: "success", title: t("journal_entries.posted") });
        }
        if (result.kind !== "aborted") void load();
    };

    const handleReverse = async () => {
        setDialog(null);
        const result = await dispatch(
            reverse({ id: data.id, entry_date: reverseDate }),
        ).unwrap();
        if (result.kind === "aborted") return;
        const reloaded = await load();
        if (result.kind !== "success") return;
        toast.add({ type: "success", title: t("journal_entries.reversed") });
        // The reversal is linked from the original entry.
        if (reloaded?.reversed_by_id)
            navigate(`/konyveles/reszletek/${reloaded.reversed_by_id}`);
    };

    const handleDelete = async () => {
        const result = await dispatch(deleteItem({ uuid: data.id })).unwrap();
        handleApiResult(result, {
            onSuccess: () => navigate("/konyveles/lista"),
        });
    };

    const info: [string, React.ReactNode][] = [
        [t("journal_entries.number"), data.display_number ?? "–"],
        [t("common.status"), <EntryStatus status={data.status} />],
        [t("journals.entity"), `${data.journal_code} ${data.journal_name}`],
        [t("fiscal_years.entity"), data.fiscal_year_name],
        [t("accounting.date"), formatDate(data.entry_date)],
        [t("common.description"), data.description],
        [t("common.created_by"), data.created_by ?? ""],
        [t("common.created_at"), formatDateLocal(data.created_at, claims?.tz)],
    ];
    if (data.posted_at) {
        info.push([
            t("journal_entries.posted_at"),
            formatDateLocal(data.posted_at, claims?.tz),
        ]);
        info.push([t("journal_entries.posted_by"), data.posted_by ?? ""]);
    }
    if (data.reversal_of_id) {
        info.push([
            t("journal_entries.reversal_of"),
            <Link
                className="underline"
                to={`/konyveles/reszletek/${data.reversal_of_id}`}
            >
                {t("common.details")}
            </Link>,
        ]);
    }
    if (data.reversed_by_id) {
        info.push([
            t("journal_entries.reversed_by"),
            <Link
                className="underline"
                to={`/konyveles/reszletek/${data.reversed_by_id}`}
            >
                {t("common.details")}
            </Link>,
        ]);
    }

    return (
        <>
            <AlertDialog open={dialog === "post"}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("journal_entries.post_confirm_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {t("journal_entries.post_confirm_text")}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setDialog(null)}>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction onClick={handlePost}>
                            {t("journal_entries.post")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <AlertDialog open={dialog === "reverse"}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("journal_entries.reverse_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {t("journal_entries.reverse_text")}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <div className="grid gap-2">
                        <Label htmlFor="reverse_date">
                            {t("journal_entries.reverse_date")}
                        </Label>
                        <Input
                            id="reverse_date"
                            type="date"
                            value={reverseDate}
                            onChange={(e) => setReverseDate(e.target.value)}
                        />
                    </div>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setDialog(null)}>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction
                            onClick={handleReverse}
                            disabled={reverseDate === ""}
                        >
                            {t("journal_entries.reverse")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <Card className="max-w-5xl mx-auto">
                <CardHeader>
                    <CardTitle>{t("journal_entries.entity")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-6">
                    <Table>
                        <TableBody>
                            {info.map(([label, value]) => (
                                <TableRow key={label}>
                                    <TableCell className="w-1/3">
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
                                <TableHead>{t("accounts.entity")}</TableHead>
                                <TableHead>{t("common.description")}</TableHead>
                                <TableHead>{t("entity.customer")}</TableHead>
                                <TableHead className="text-right">
                                    {t("accounting.debit")}
                                </TableHead>
                                <TableHead className="text-right">
                                    {t("accounting.credit")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {data.lines.map((line) => (
                                <TableRow key={line.id}>
                                    <TableCell>
                                        <span className="font-mono">
                                            {line.account_code}
                                        </span>{" "}
                                        {line.account_name}
                                    </TableCell>
                                    <TableCell>{line.description}</TableCell>
                                    <TableCell>
                                        {line.customer_name ?? ""}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {Number(line.debit) !== 0
                                            ? formatAmount(line.debit)
                                            : ""}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {Number(line.credit) !== 0
                                            ? formatAmount(line.credit)
                                            : ""}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                        <TableFooter>
                            <TableRow>
                                <TableCell colSpan={3}>
                                    {t("accounting.total")}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(data.total_debit)}
                                </TableCell>
                                <TableCell className="text-right">
                                    {formatAmount(data.total_credit)}
                                </TableCell>
                            </TableRow>
                        </TableFooter>
                    </Table>
                    <div className="flex flex-wrap justify-between gap-3">
                        <Button variant="outline" onClick={() => navigate(-1)}>
                            {t("common.back")}
                        </Button>
                        <div className="flex gap-3">
                            {draft ? (
                                <>
                                    <Can
                                        module="journal_entries"
                                        action="delete"
                                    >
                                        <Button
                                            variant="outline"
                                            onClick={handleDelete}
                                        >
                                            {t("common.delete")}
                                        </Button>
                                    </Can>
                                    <Can
                                        module="journal_entries"
                                        action="update"
                                    >
                                        <Button variant="outline" asChild>
                                            <Link
                                                to={`/konyveles/modositas/${data.id}`}
                                            >
                                                {t("common.edit")}
                                            </Link>
                                        </Button>
                                    </Can>
                                    <Can module="journal_entries" action="post">
                                        <Button
                                            onClick={() => setDialog("post")}
                                            disabled={
                                                data.total_debit !==
                                                    data.total_credit ||
                                                data.lines.length < 2
                                            }
                                        >
                                            {t("journal_entries.post")}
                                        </Button>
                                    </Can>
                                </>
                            ) : data.reversed_by_id ? null : (
                                <Can module="journal_entries" action="post">
                                    <Button
                                        variant="outline"
                                        onClick={() => {
                                            setReverseDate(today());
                                            setDialog("reverse");
                                        }}
                                    >
                                        {t("journal_entries.reverse")}
                                    </Button>
                                </Can>
                            )}
                        </div>
                    </div>
                </CardContent>
            </Card>
        </>
    );
}
