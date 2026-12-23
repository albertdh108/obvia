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

import React, { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { Button, Checkbox, Input, Label } from "@/components/ui";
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
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount, formatAmountInput, apiToCents } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { today } from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectJournals } from "@/components/modules/journals/lib/slice";
import type { Payable } from "./lib/schemas";
import { register } from "./lib/slice";
import { availableCents, sepaBlock } from "./lib/helpers";

/**
 * Pay (Betalen), as in Odoo: one payment per bill, or with "Group
 * payments" one per vendor. The amount is the balance; a partial amount
 * only for one bill. The bill is "In betaling" until the bank line is
 * reconciled.
 */
export function PayDialog({
    rows,
    onClose,
    onDone,
}: {
    rows: Payable[];
    onClose: () => void;
    onDone: () => void;
}) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const journals = useSelectOptions(
        useCallback(() => dispatch(selectJournals({})).unwrap(), [dispatch]),
    );
    const methods = new Set(rows.map((row) => row.payment_method));
    const suppliers = new Set(rows.map((row) => row.supplier_id));
    const single = rows.length === 1;
    const [journal, setJournal] = React.useState("");
    const [date, setDate] = React.useState(today());
    const [method, setMethod] = React.useState(
        methods.size === 1 ? [...methods][0] : "manual",
    );
    const [group, setGroup] = React.useState(true);
    const [amount, setAmount] = React.useState(
        single ? formatAmountInput(apiToCents(rows[0].available)) : "",
    );
    const [communication, setCommunication] = React.useState("");
    const [busy, setBusy] = React.useState(false);
    const blocked =
        method === "sepa_ct"
            ? rows.map((row) => sepaBlock(t, row)).find((b) => b !== null)
            : null;

    const submit = async () => {
        setBusy(true);
        const result = await dispatch(
            register({
                input: {
                    documents: rows.map((row) => ({
                        target: row.target,
                        id: row.id,
                    })),
                    journal_id: journal,
                    payment_date: date,
                    group: !single && group,
                    amount: single ? amount : "",
                    communication: single ? communication : "",
                    payment_method: method,
                },
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                toast.add({
                    type: "success",
                    title: t("payments.registered", { count: data.length }),
                });
                onDone();
            },
        });
    };

    return (
        <Dialog open onOpenChange={(open) => (open ? null : onClose())}>
            <DialogContent className="sm:max-w-lg">
                <DialogHeader>
                    <DialogTitle>{t("payments.pay_title")}</DialogTitle>
                    <DialogDescription>
                        {t("payments.pay_summary", {
                            count: rows.length,
                            amount: formatAmount(availableCents(rows)),
                        })}
                    </DialogDescription>
                </DialogHeader>
                <div className="grid grid-cols-3 items-center gap-4">
                    <Label htmlFor="pay_journal">{t("bank.journal")}</Label>
                    <div className="col-span-2">
                        <OptionCombobox
                            id="pay_journal"
                            options={journals}
                            value={journal}
                            onChange={setJournal}
                            placeholder={t("invoicing_settings.choose_journal")}
                        />
                    </div>
                    <Label htmlFor="pay_method">{t("payments.method")}</Label>
                    <Select value={method} onValueChange={setMethod}>
                        <SelectTrigger
                            id="pay_method"
                            className="col-span-2 w-full"
                        >
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="manual">
                                {t("payments.method_manual")}
                            </SelectItem>
                            <SelectItem value="sepa_ct">
                                {t("payments.method_sepa_ct")}
                            </SelectItem>
                        </SelectContent>
                    </Select>
                    <Label htmlFor="pay_date">{t("payments.date")}</Label>
                    <Input
                        id="pay_date"
                        type="date"
                        className="col-span-2"
                        value={date}
                        onChange={(e) => setDate(e.target.value)}
                    />
                    {single ? (
                        <>
                            <Label htmlFor="pay_amount">
                                {t("bank.amount")}
                            </Label>
                            <Input
                                id="pay_amount"
                                className="col-span-2"
                                inputMode="decimal"
                                value={amount}
                                onChange={(e) => setAmount(e.target.value)}
                            />
                            <Label htmlFor="pay_communication">
                                {t("bank.communication")}
                            </Label>
                            <Input
                                id="pay_communication"
                                className="col-span-2"
                                maxLength={140}
                                placeholder={rows[0].communication}
                                value={communication}
                                onChange={(e) =>
                                    setCommunication(e.target.value)
                                }
                            />
                        </>
                    ) : (
                        <>
                            <Label htmlFor="pay_group">
                                {t("payments.group")}
                            </Label>
                            <div className="col-span-2 flex items-center gap-2">
                                <Checkbox
                                    id="pay_group"
                                    checked={group}
                                    onCheckedChange={(checked) =>
                                        setGroup(checked === true)
                                    }
                                />
                                <span className="text-sm text-muted-foreground">
                                    {t("payments.group_hint", {
                                        count: suppliers.size,
                                    })}
                                </span>
                            </div>
                        </>
                    )}
                </div>
                {blocked ? (
                    <p className="text-sm text-destructive" role="alert">
                        {blocked}
                    </p>
                ) : null}
                <DialogFooter>
                    <Button variant="outline" onClick={onClose}>
                        {t("common.cancel")}
                    </Button>
                    <Button
                        disabled={busy || journal === "" || !!blocked}
                        onClick={() => {
                            void submit();
                        }}
                    >
                        {t("payments.pay")}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}
