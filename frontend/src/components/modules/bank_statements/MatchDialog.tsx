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
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input, Label } from "@/components/ui";
import {
    Dialog,
    DialogContent,
    DialogDescription,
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
import {
    apiToCents,
    centsToApi,
    formatAmount,
    formatAmountInput,
    parseAmount,
} from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { select_list as selectContacts } from "@/components/modules/customers/lib/slice";
import type {
    AllocationError,
    AllocationTarget,
    OpenDocument,
    StatementLine,
} from "./lib/schemas";
import { allocate, openDocuments } from "./lib/slice";
import { lineRest } from "./lib/helpers";

type Mode = "document" | "account";

/** Match one bank line with an open document or book it to an account. */
export function MatchDialog({
    line,
    onClose,
    onDone,
}: {
    line: StatementLine;
    onClose: () => void;
    onDone: () => void;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const rest = lineRest(line);
    const sign = rest < 0 ? -1 : 1;
    const direction = sign > 0 ? "in" : "out";
    const [mode, setMode] = React.useState<Mode>("document");
    const [search, setSearch] = React.useState("");
    const [documents, setDocuments] = React.useState<OpenDocument[]>([]);
    const [chosen, setChosen] = React.useState<OpenDocument | null>(null);
    const [accountId, setAccountId] = React.useState("");
    const [contactId, setContactId] = React.useState("");
    const [amount, setAmount] = React.useState(
        formatAmountInput(Math.abs(rest)),
    );
    const [errors, setErrors] = React.useState<AllocationError | null>(null);
    const [busy, setBusy] = React.useState(false);

    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const contacts = useSelectOptions(
        useCallback(() => dispatch(selectContacts({})).unwrap(), [dispatch]),
    );

    useEffect(() => {
        if (mode !== "document") return;
        let active = true;
        const timer = setTimeout(() => {
            dispatch(openDocuments({ direction, customer_id: "", q: search }))
                .unwrap()
                .then((result) =>
                    handleApiResult(result, {
                        onSuccess: ({ data }) => {
                            if (active) setDocuments(data);
                        },
                    }),
                )
                .catch(() => undefined);
        }, 250);
        return () => {
            active = false;
            clearTimeout(timer);
        };
    }, [dispatch, direction, mode, search]);

    const choose = (document: OpenDocument) => {
        setChosen(document);
        const open = Math.abs(apiToCents(document.open_amount));
        setAmount(formatAmountInput(Math.min(open, Math.abs(rest))));
        setErrors(null);
    };

    const cents = parseAmount(amount);
    const amountValid = cents !== null && cents > 0 && cents <= Math.abs(rest);
    const ready =
        amountValid &&
        (mode === "document" ? chosen !== null : accountId !== "");

    const submit = async () => {
        if (!ready || cents === null) return;
        const target: AllocationTarget =
            mode === "account"
                ? "account"
                : chosen?.target === "invoice" ||
                    chosen?.target === "purchase_invoice" ||
                    chosen?.target === "opening_item"
                  ? chosen.target
                  : direction === "in"
                    ? "invoice"
                    : "purchase_invoice";
        setBusy(true);
        const result = await dispatch(
            allocate({
                input: {
                    line_id: line.id,
                    target,
                    target_id:
                        mode === "account" ? accountId : (chosen?.id ?? ""),
                    amount: centsToApi(cents),
                    customer_id:
                        mode === "account"
                            ? contactId
                            : (chosen?.customer_id ?? ""),
                },
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onFieldErrors: setErrors,
            onSuccess: onDone,
        });
    };

    return (
        <Dialog open onOpenChange={(open) => (open ? null : onClose())}>
            <DialogContent className="sm:max-w-3xl">
                <DialogHeader>
                    <DialogTitle>{t("bank.match_title")}</DialogTitle>
                    <DialogDescription>
                        {[
                            formatDate(line.entry_date),
                            line.counterparty_name ?? "",
                            formatAmount(line.amount),
                        ]
                            .filter(Boolean)
                            .join(" · ")}
                    </DialogDescription>
                </DialogHeader>
                <div className="grid gap-4">
                    <div className="grid grid-cols-3 items-center gap-4">
                        <Label htmlFor="match_mode">
                            {t("bank.match_with")}
                        </Label>
                        <Select
                            value={mode}
                            onValueChange={(value) => {
                                if (value === "document" || value === "account")
                                    setMode(value);
                                setErrors(null);
                            }}
                        >
                            <SelectTrigger
                                id="match_mode"
                                className="col-span-2 w-full"
                            >
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="document">
                                    {direction === "in"
                                        ? t("bank.match_invoice")
                                        : t("bank.match_purchase_invoice")}
                                </SelectItem>
                                <SelectItem value="account">
                                    {t("bank.match_account")}
                                </SelectItem>
                            </SelectContent>
                        </Select>
                    </div>
                    {mode === "document" ? (
                        <>
                            <Input
                                aria-label={t("bank.search_document")}
                                placeholder={t("bank.search_document")}
                                value={search}
                                onChange={(e) => setSearch(e.target.value)}
                            />
                            <div className="max-h-72 overflow-y-auto">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>
                                                {t("bank.document")}
                                            </TableHead>
                                            <TableHead>
                                                {t("bank.counterparty")}
                                            </TableHead>
                                            <TableHead>
                                                {t("sales.due_date")}
                                            </TableHead>
                                            <TableHead className="text-right">
                                                {t("bank.open_amount")}
                                            </TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {documents.length === 0 ? (
                                            <TableRow>
                                                <TableCell
                                                    colSpan={4}
                                                    className="text-muted-foreground"
                                                >
                                                    {t(
                                                        "bank.no_open_documents",
                                                    )}
                                                </TableCell>
                                            </TableRow>
                                        ) : null}
                                        {documents.map((document) => (
                                            <TableRow
                                                key={document.id}
                                                data-testid="open-document"
                                                data-state={
                                                    chosen?.id === document.id
                                                        ? "selected"
                                                        : undefined
                                                }
                                                className="cursor-pointer"
                                                onClick={() => choose(document)}
                                            >
                                                <TableCell className="font-mono">
                                                    {document.display_number ??
                                                        ""}
                                                    {document.target ===
                                                    "opening_item" ? (
                                                        <div className="text-xs text-muted-foreground">
                                                            {t(
                                                                "bank.opening_item",
                                                            )}
                                                        </div>
                                                    ) : null}
                                                    {document.supplier_number ? (
                                                        <div className="text-xs text-muted-foreground">
                                                            {
                                                                document.supplier_number
                                                            }
                                                        </div>
                                                    ) : null}
                                                </TableCell>
                                                <TableCell>
                                                    {document.customer_name ??
                                                        document.supplier_name ??
                                                        ""}
                                                </TableCell>
                                                <TableCell>
                                                    {formatDate(
                                                        document.due_date,
                                                    )}
                                                </TableCell>
                                                <TableCell className="text-right">
                                                    {formatAmount(
                                                        document.open_amount,
                                                    )}
                                                </TableCell>
                                            </TableRow>
                                        ))}
                                    </TableBody>
                                </Table>
                            </div>
                            <FieldErrorV2 error={errors?.target_id} />
                        </>
                    ) : (
                        <>
                            <div className="grid grid-cols-3 items-center gap-4">
                                <Label htmlFor="match_account">
                                    {t("bank.account")}
                                </Label>
                                <div className="col-span-2">
                                    <OptionCombobox
                                        id="match_account"
                                        options={accounts}
                                        value={accountId}
                                        onChange={setAccountId}
                                        placeholder={t(
                                            "journal_entries.choose_account",
                                        )}
                                        invalid={!!errors?.target_id}
                                    />
                                    <FieldErrorV2 error={errors?.target_id} />
                                </div>
                            </div>
                            <div className="grid grid-cols-3 items-center gap-4">
                                <Label htmlFor="match_contact">
                                    {t("bank.contact")}
                                </Label>
                                <div className="col-span-2">
                                    <OptionCombobox
                                        id="match_contact"
                                        options={contacts}
                                        value={contactId}
                                        onChange={setContactId}
                                        placeholder={t("bank.contact_optional")}
                                    />
                                    <FieldErrorV2 error={errors?.customer_id} />
                                </div>
                            </div>
                        </>
                    )}
                    <div className="grid grid-cols-3 items-center gap-4">
                        <Label htmlFor="match_amount">{t("bank.amount")}</Label>
                        <div className="col-span-2">
                            <Input
                                id="match_amount"
                                inputMode="decimal"
                                value={amount}
                                onChange={(e) => {
                                    setAmount(e.target.value);
                                    setErrors(null);
                                }}
                                aria-invalid={!amountValid || !!errors?.amount}
                            />
                            <p className="text-sm text-muted-foreground">
                                {t("bank.amount_hint", {
                                    rest: formatAmount(Math.abs(rest)),
                                })}
                            </p>
                            <FieldErrorV2 error={errors?.amount} />
                        </div>
                    </div>
                </div>
                <DialogFooter>
                    <Button variant="outline" onClick={onClose}>
                        {t("common.cancel")}
                    </Button>
                    <Button
                        disabled={!ready || busy}
                        onClick={() => void submit()}
                    >
                        {t("bank.match")}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}
