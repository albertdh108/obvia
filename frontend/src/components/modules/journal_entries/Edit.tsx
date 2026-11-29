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
import { Plus, Trash } from "lucide-react";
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
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount, parseAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { today } from "@/components/modules/accounting_shared/format";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { select_list as selectJournals } from "@/components/modules/journals/lib/slice";
import { select_list as selectWorksheetLists } from "@/components/modules/worksheets/lib/slice";
import { get, post, save } from "./lib/slice";
import type { EntryError } from "./lib/schemas";
import {
    computeTotals,
    emptyLine,
    isBlank,
    lineFromEntry,
    type LineForm,
    toInputLines,
} from "./lib/lines";

interface Header {
    journal_id: string;
    entry_date: string;
    description: string;
}

type LineErrors = NonNullable<NonNullable<EntryError["line_errors"]>[number]>;

export default function Edit() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"] ?? null;
    const [header, setHeader] = React.useState<Header>({
        journal_id: "",
        entry_date: today(),
        description: "",
    });
    const [lines, setLines] = React.useState<LineForm[]>(() => [
        emptyLine(),
        emptyLine(),
    ]);
    const [errors, setErrors] = React.useState<EntryError | null>(null);
    // Keys of the lines sent with the last save, to match the per-line errors.
    const [submittedKeys, setSubmittedKeys] = React.useState<string[]>([]);
    const [confirmPost, setConfirmPost] = React.useState(false);
    const [busy, setBusy] = React.useState(false);

    const journals = useSelectOptions(
        useCallback(() => dispatch(selectJournals({})).unwrap(), [dispatch]),
    );
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const customers = useSelectOptions(
        useCallback(
            () =>
                dispatch(selectWorksheetLists({ list: "customers" })).unwrap(),
            [dispatch],
        ),
    );

    const totals = computeTotals(lines);

    useEffect(() => {
        if (id === null) return;
        dispatch(get({ uuid: id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (data.status !== "draft") {
                            // Posted entries cannot be changed.
                            navigate(`/konyveles/reszletek/${data.id}`, {
                                replace: true,
                            });
                            return;
                        }
                        setHeader({
                            journal_id: data.journal_id,
                            entry_date: data.entry_date,
                            description: data.description,
                        });
                        const loaded = data.lines.map(lineFromEntry);
                        setLines(
                            loaded.length >= 2
                                ? loaded
                                : [...loaded, emptyLine(), emptyLine()].slice(
                                      0,
                                      2,
                                  ),
                        );
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, id, navigate]);

    const setHeaderField = (field: keyof Header, value: string) => {
        setErrors((previous) =>
            previous ? { ...previous, [field]: null } : null,
        );
        setHeader((previous) => ({ ...previous, [field]: value }));
    };

    const setLineField = (
        key: string,
        field: keyof Omit<LineForm, "key">,
        value: string,
    ) => {
        setErrors((previous) =>
            previous ? { ...previous, lines: null, line_errors: null } : null,
        );
        setLines((previous) =>
            previous.map((line) => {
                if (line.key !== key) return line;
                const updated = { ...line, [field]: value };
                // A line is either debit or credit: typing one clears the other.
                if (field === "debit" && value.trim() !== "")
                    updated.credit = "";
                if (field === "credit" && value.trim() !== "")
                    updated.debit = "";
                return updated;
            }),
        );
    };

    const addLine = () => setLines((previous) => [...previous, emptyLine()]);
    const removeLine = (key: string) =>
        setLines((previous) =>
            previous.length > 1
                ? previous.filter((line) => line.key !== key)
                : previous,
        );

    const lineError = (key: string): LineErrors | null => {
        const index = submittedKeys.indexOf(key);
        return index >= 0 ? (errors?.line_errors?.[index] ?? null) : null;
    };

    /** Saves the draft; returns its id, or null when the save failed. */
    const saveDraft = async (): Promise<string | null> => {
        const filled = lines.filter((line) => !isBlank(line));
        setSubmittedKeys(filled.map((line) => line.key));
        const result = await dispatch(
            save({ input: { ...header, id, lines: toInputLines(lines) } }),
        ).unwrap();
        let savedId: string | null = null;
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                savedId = data.id;
            },
            onFieldErrors: setErrors,
        });
        return savedId;
    };

    const handleSaveDraft = async (e: React.SubmitEvent) => {
        e.preventDefault();
        setBusy(true);
        const savedId = await saveDraft();
        setBusy(false);
        if (savedId !== null) {
            toast.add({ type: "success", title: t("common.saved") });
            navigate(`/konyveles/reszletek/${savedId}`);
        }
    };

    const handlePost = async () => {
        setConfirmPost(false);
        setBusy(true);
        const savedId = await saveDraft();
        if (savedId === null) {
            setBusy(false);
            return;
        }
        const result = await dispatch(post({ id: savedId })).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({
                    type: "success",
                    title: t("journal_entries.posted"),
                });
                navigate(`/konyveles/reszletek/${savedId}`);
            },
            onFieldErrors: setErrors,
        });
        if (result.kind !== "success") {
            // The draft is saved; continue on its own page.
            navigate(`/konyveles/modositas/${savedId}`, { replace: true });
        }
    };

    const amountCell = (line: LineForm, field: "debit" | "credit") => {
        const invalidAmount = parseAmount(line[field]) === null;
        const serverError = lineError(line.key)?.[field];
        return (
            <TableCell className="align-top">
                <Input
                    aria-label={t(`accounting.${field}`)}
                    inputMode="decimal"
                    className="text-right"
                    value={line[field]}
                    onChange={(e) =>
                        setLineField(line.key, field, e.target.value)
                    }
                    aria-invalid={invalidAmount || !!serverError}
                />
                <FieldErrorV2
                    error={
                        invalidAmount
                            ? t("accounting.invalid_amount")
                            : serverError
                    }
                />
            </TableCell>
        );
    };

    return (
        <>
            <AlertDialog open={confirmPost}>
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
                        <AlertDialogCancel
                            onClick={() => setConfirmPost(false)}
                        >
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction onClick={handlePost}>
                            {t("journal_entries.post")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <Card>
                <CardHeader>
                    <CardTitle>
                        {id
                            ? t("breadcrumb.journal_entry.edit")
                            : t("breadcrumb.journal_entry.create")}
                    </CardTitle>
                </CardHeader>
                <CardContent>
                    <form
                        onSubmit={handleSaveDraft}
                        className="space-y-6"
                        autoComplete="off"
                    >
                        <FieldGroup className="grid gap-4 md:grid-cols-3">
                            <Field data-invalid={!!errors?.journal_id}>
                                <FieldLabel htmlFor="journal_id">
                                    {t("journals.entity")}
                                </FieldLabel>
                                <OptionCombobox
                                    id="journal_id"
                                    options={journals}
                                    value={header.journal_id}
                                    onChange={(value) =>
                                        setHeaderField("journal_id", value)
                                    }
                                    placeholder={t(
                                        "journal_entries.choose_journal",
                                    )}
                                    invalid={!!errors?.journal_id}
                                />
                                <FieldErrorV2 error={errors?.journal_id} />
                            </Field>
                            <Field data-invalid={!!errors?.entry_date}>
                                <FieldLabel htmlFor="entry_date">
                                    {t("accounting.date")}
                                </FieldLabel>
                                <Input
                                    id="entry_date"
                                    type="date"
                                    value={header.entry_date}
                                    onChange={(e) =>
                                        setHeaderField(
                                            "entry_date",
                                            e.target.value,
                                        )
                                    }
                                    aria-invalid={!!errors?.entry_date}
                                />
                                <FieldErrorV2 error={errors?.entry_date} />
                            </Field>
                            <Field data-invalid={!!errors?.description}>
                                <FieldLabel htmlFor="description">
                                    {t("common.description")}
                                </FieldLabel>
                                <Input
                                    id="description"
                                    placeholder={t(
                                        "journal_entries.example_description",
                                    )}
                                    value={header.description}
                                    onChange={(e) =>
                                        setHeaderField(
                                            "description",
                                            e.target.value,
                                        )
                                    }
                                    aria-invalid={!!errors?.description}
                                />
                                <FieldErrorV2 error={errors?.description} />
                            </Field>
                        </FieldGroup>

                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead className="min-w-56">
                                        {t("accounts.entity")}
                                    </TableHead>
                                    <TableHead>
                                        {t("common.description")}
                                    </TableHead>
                                    <TableHead className="min-w-48">
                                        {t("entity.customer")}
                                    </TableHead>
                                    <TableHead className="w-36 text-right">
                                        {t("accounting.debit")}
                                    </TableHead>
                                    <TableHead className="w-36 text-right">
                                        {t("accounting.credit")}
                                    </TableHead>
                                    <TableHead className="w-10" />
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {lines.map((line, index) => (
                                    <TableRow
                                        key={line.key}
                                        data-testid="entry-line"
                                    >
                                        <TableCell className="align-top">
                                            <OptionCombobox
                                                id={`account_${index}`}
                                                aria-label={t(
                                                    "accounts.entity",
                                                )}
                                                options={accounts}
                                                value={line.account_id}
                                                onChange={(value) =>
                                                    setLineField(
                                                        line.key,
                                                        "account_id",
                                                        value,
                                                    )
                                                }
                                                placeholder={t(
                                                    "journal_entries.choose_account",
                                                )}
                                                invalid={
                                                    !!lineError(line.key)
                                                        ?.account_id
                                                }
                                            />
                                            <FieldErrorV2
                                                error={
                                                    lineError(line.key)
                                                        ?.account_id
                                                }
                                            />
                                        </TableCell>
                                        <TableCell className="align-top">
                                            <Input
                                                aria-label={t(
                                                    "common.description",
                                                )}
                                                value={line.description}
                                                onChange={(e) =>
                                                    setLineField(
                                                        line.key,
                                                        "description",
                                                        e.target.value,
                                                    )
                                                }
                                            />
                                            <FieldErrorV2
                                                error={
                                                    lineError(line.key)
                                                        ?.description
                                                }
                                            />
                                        </TableCell>
                                        <TableCell className="align-top">
                                            <OptionCombobox
                                                id={`customer_${index}`}
                                                aria-label={t(
                                                    "entity.customer",
                                                )}
                                                options={customers}
                                                value={line.customer_id}
                                                onChange={(value) =>
                                                    setLineField(
                                                        line.key,
                                                        "customer_id",
                                                        value,
                                                    )
                                                }
                                                placeholder={t(
                                                    "journal_entries.choose_customer",
                                                )}
                                            />
                                        </TableCell>
                                        {amountCell(line, "debit")}
                                        {amountCell(line, "credit")}
                                        <TableCell className="align-top">
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="icon"
                                                onClick={() =>
                                                    removeLine(line.key)
                                                }
                                                disabled={lines.length <= 1}
                                            >
                                                <Trash />
                                                <span className="sr-only">
                                                    {t(
                                                        "journal_entries.remove_line",
                                                    )}
                                                </span>
                                            </Button>
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                            <TableFooter>
                                <TableRow>
                                    <TableCell colSpan={3}>
                                        <Button
                                            type="button"
                                            variant="outline"
                                            onClick={addLine}
                                        >
                                            <Plus />{" "}
                                            {t("journal_entries.add_line")}
                                        </Button>
                                    </TableCell>
                                    <TableCell
                                        className="text-right"
                                        data-testid="total-debit"
                                    >
                                        {formatAmount(totals.debit)}
                                    </TableCell>
                                    <TableCell
                                        className="text-right"
                                        data-testid="total-credit"
                                    >
                                        {formatAmount(totals.credit)}
                                    </TableCell>
                                    <TableCell />
                                </TableRow>
                                <TableRow>
                                    <TableCell
                                        colSpan={3}
                                        className="text-right"
                                    >
                                        {totals.balanced
                                            ? t("accounting.balanced")
                                            : t("accounting.difference")}
                                    </TableCell>
                                    <TableCell
                                        colSpan={2}
                                        className="text-right"
                                        data-testid="difference"
                                    >
                                        {totals.balanced
                                            ? ""
                                            : formatAmount(totals.difference)}
                                    </TableCell>
                                    <TableCell />
                                </TableRow>
                            </TableFooter>
                        </Table>
                        <FieldErrorV2 error={errors?.lines} />
                        {!totals.balanced &&
                        totals.debit + totals.credit > 0 ? (
                            <p className="text-sm text-muted-foreground">
                                {t("journal_entries.unbalanced")}
                            </p>
                        ) : null}

                        <div className="flex justify-end gap-3">
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => navigate(-1)}
                            >
                                {t("common.cancel")}
                            </Button>
                            <Button
                                type="submit"
                                variant="outline"
                                disabled={busy}
                            >
                                {t("journal_entries.save_draft")}
                            </Button>
                            <Button
                                type="button"
                                disabled={busy || !totals.canPost}
                                onClick={() => setConfirmPost(true)}
                            >
                                {t("journal_entries.post")}
                            </Button>
                        </div>
                    </form>
                </CardContent>
            </Card>
        </>
    );
}
