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
import { Button, Checkbox, Input } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import {
    Field,
    FieldDescription,
    FieldGroup,
    FieldLabel,
} from "@/components/ui/field";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { useCan } from "@/components/modules/access/lib/use_access";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { saveSettings, settings as loadSettings } from "./lib/api";
import { decimalToApi, policyLabel } from "./lib/helpers";
import { BILL_POLICIES, type FieldErrors } from "./lib/schemas";

interface Form {
    bill_policy: string;
    lock_confirmed: boolean;
    approval_enabled: boolean;
    approval_amount: string;
    price_tolerance_percent: string;
    price_tolerance_block: boolean;
    expense_account_id: string;
}

/**
 * Purchase > Configuration > Settings: bill control (ordered or received
 * quantities), lock confirmed orders, order approval above an amount, the
 * price tolerance of bills and the expense account of bills from orders.
 */
export default function Settings() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const administers = useCan("purchase_orders", "administer");
    // The approval of orders: only who may approve changes it (decision 31).
    const approves = useCan("purchase_orders", "approve");
    const seesAccounts = useCan("accounts", "view");
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const [form, setForm] = React.useState<Form | null>(null);
    const [errors, setErrors] = React.useState<FieldErrors | null>(null);

    useEffect(() => {
        dispatch(loadSettings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        setForm({
                            bill_policy: data.bill_policy,
                            lock_confirmed: data.lock_confirmed,
                            approval_enabled: data.approval_enabled,
                            approval_amount: data.approval_amount,
                            price_tolerance_percent:
                                data.price_tolerance_percent,
                            price_tolerance_block: data.price_tolerance_block,
                            expense_account_id: data.expense_account_id ?? "",
                        }),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    if (form === null) return null;
    const set = (patch: Partial<Form>) => setForm({ ...form, ...patch });

    const save = async () => {
        const result = await dispatch(
            saveSettings({
                input: {
                    ...form,
                    approval_amount: decimalToApi(form.approval_amount),
                    price_tolerance_percent: decimalToApi(
                        form.price_tolerance_percent,
                    ),
                    expense_account_id: form.expense_account_id || null,
                },
            }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: () =>
                toast.add({ type: "success", title: t("common.saved") }),
            onFieldErrors: setErrors,
        });
    };
    const error = (key: string) =>
        typeof errors?.[key] === "string" ? (
            <p className="text-destructive text-sm">{errors[key] as string}</p>
        ) : null;

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("nav.purchase_settings")}</CardTitle>
            </CardHeader>
            <CardContent>
                <FieldGroup className="max-w-xl">
                    <Field>
                        <FieldLabel htmlFor="ps-policy">
                            {t("purchase_orders.bill_control")}
                        </FieldLabel>
                        <OptionSelect
                            id="ps-policy"
                            options={BILL_POLICIES.map((p) => ({
                                value: p,
                                title: t(policyLabel(p)),
                            }))}
                            value={form.bill_policy}
                            onChange={(value) => set({ bill_policy: value })}
                        />
                        <FieldDescription>
                            {t("purchase_orders.bill_control_hint")}
                        </FieldDescription>
                    </Field>
                    <label className="flex items-center gap-2">
                        <Checkbox
                            checked={form.lock_confirmed}
                            onCheckedChange={(v) =>
                                set({ lock_confirmed: v === true })
                            }
                        />
                        {t("purchase_orders.lock_confirmed")}
                    </label>
                    <label className="flex items-center gap-2">
                        <Checkbox
                            checked={form.approval_enabled}
                            disabled={!approves}
                            onCheckedChange={(v) =>
                                set({ approval_enabled: v === true })
                            }
                        />
                        {t("purchase_orders.approval_enabled")}
                    </label>
                    {approves ? null : (
                        <p className="text-sm text-muted-foreground">
                            {t("purchase_orders.approval_only_approvers")}
                        </p>
                    )}
                    {form.approval_enabled ? (
                        <Field>
                            <FieldLabel htmlFor="ps-amount">
                                {t("purchase_orders.approval_amount")}
                            </FieldLabel>
                            <Input
                                id="ps-amount"
                                inputMode="decimal"
                                disabled={!approves}
                                value={form.approval_amount}
                                onChange={(e) =>
                                    set({ approval_amount: e.target.value })
                                }
                            />
                            {error("approval_amount")}
                        </Field>
                    ) : null}
                    <Field>
                        <FieldLabel htmlFor="ps-tolerance">
                            {t("purchase_orders.price_tolerance")}
                        </FieldLabel>
                        <Input
                            id="ps-tolerance"
                            inputMode="decimal"
                            value={form.price_tolerance_percent}
                            onChange={(e) =>
                                set({ price_tolerance_percent: e.target.value })
                            }
                        />
                        {error("price_tolerance_percent")}
                    </Field>
                    <label className="flex items-center gap-2">
                        <Checkbox
                            checked={form.price_tolerance_block}
                            onCheckedChange={(v) =>
                                set({ price_tolerance_block: v === true })
                            }
                        />
                        {t("purchase_orders.price_tolerance_block")}
                    </label>
                    {seesAccounts ? (
                        <Field>
                            <FieldLabel htmlFor="ps-account">
                                {t("purchase_orders.expense_account")}
                            </FieldLabel>
                            <OptionCombobox
                                id="ps-account"
                                options={accounts}
                                value={form.expense_account_id}
                                onChange={(value) =>
                                    set({ expense_account_id: value })
                                }
                            />
                        </Field>
                    ) : null}
                    {administers ? (
                        <div>
                            <Button onClick={() => void save()}>
                                {t("common.save")}
                            </Button>
                        </div>
                    ) : null}
                </FieldGroup>
            </CardContent>
        </Card>
    );
}
