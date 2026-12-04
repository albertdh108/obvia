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
import { Button, FieldErrorV2, Input } from "@/components/ui";
import { ConditionalCard } from "@/components/ui/card.tsx";
import {
    Field,
    FieldDescription,
    FieldGroup,
    FieldLabel,
    FieldLegend,
    FieldSet,
} from "@/components/ui/field";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { YesNoSelect } from "@/components/modules/accounting_shared/YesNoSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { get, save } from "./lib/slice";
import { JOURNAL_TYPES, type JournalError } from "./lib/schemas";
import { journalTypeLabel } from "./journal_type";

interface JournalForm {
    code: string;
    name: string;
    journal_type: string;
    account_id: string;
    iban: string;
    is_active: boolean;
}

export default function Edit() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"] ?? null;
    const [form, setForm] = React.useState<JournalForm>({
        code: "",
        name: "",
        journal_type: "sale",
        account_id: "",
        iban: "",
        is_active: true,
    });
    const [errors, setErrors] = React.useState<JournalError | null>(null);
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const isInvalid = (field: keyof JournalError) => !!errors?.[field];
    const setField = <K extends keyof JournalForm>(
        field: K,
        value: JournalForm[K],
    ) => {
        setErrors((previous) =>
            previous ? { ...previous, [field]: null } : null,
        );
        setForm((previous) => ({ ...previous, [field]: value }));
    };
    const financial = form.journal_type === "financial";

    useEffect(() => {
        if (id === null) return;
        dispatch(get({ uuid: id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        setForm({
                            code: data.code,
                            name: data.name,
                            journal_type: data.journal_type,
                            account_id: data.account_id ?? "",
                            iban: data.iban ?? "",
                            is_active: data.is_active,
                        }),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, id]);

    const handleSubmit = async (e: React.SubmitEvent) => {
        e.preventDefault();
        const input = {
            ...form,
            id,
            // Only financial journals have a bank or cash account.
            account_id:
                financial && form.account_id !== "" ? form.account_id : null,
            // Only financial journals have an own bank account (IBAN).
            iban: financial ? form.iban.replace(/\s+/g, "").toUpperCase() : "",
        };
        const result = await dispatch(save({ input })).unwrap();
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({ type: "success", title: t("common.saved") });
                navigate("/naplo/lista");
            },
            onFieldErrors: setErrors,
        });
    };

    return (
        <ConditionalCard showCard className="max-w-lg mx-auto">
            <form
                onSubmit={handleSubmit}
                className="space-y-4"
                autoComplete="off"
            >
                <FieldSet>
                    <FieldLegend>
                        {id
                            ? t("breadcrumb.journal.edit")
                            : t("breadcrumb.journal.create")}
                    </FieldLegend>
                    <FieldGroup>
                        <Field data-invalid={isInvalid("code")}>
                            <FieldLabel htmlFor="code">
                                {t("journals.code")}
                            </FieldLabel>
                            <Input
                                id="code"
                                placeholder={t("journals.example_code")}
                                value={form.code}
                                onChange={(e) =>
                                    setField("code", e.target.value)
                                }
                                aria-invalid={isInvalid("code")}
                            />
                            <FieldErrorV2 error={errors?.code} />
                        </Field>
                        <Field data-invalid={isInvalid("name")}>
                            <FieldLabel htmlFor="name">
                                {t("common.name")}
                            </FieldLabel>
                            <Input
                                id="name"
                                placeholder={t("journals.example_name")}
                                value={form.name}
                                onChange={(e) =>
                                    setField("name", e.target.value)
                                }
                                aria-invalid={isInvalid("name")}
                            />
                            <FieldErrorV2 error={errors?.name} />
                        </Field>
                        <Field data-invalid={isInvalid("journal_type")}>
                            <FieldLabel htmlFor="journal_type">
                                {t("common.type")}
                            </FieldLabel>
                            <Select
                                value={form.journal_type}
                                onValueChange={(value) =>
                                    setField("journal_type", value)
                                }
                            >
                                <SelectTrigger
                                    id="journal_type"
                                    className="w-full"
                                    aria-invalid={isInvalid("journal_type")}
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {JOURNAL_TYPES.map((journalType) => (
                                        <SelectItem
                                            key={journalType}
                                            value={journalType}
                                        >
                                            {journalTypeLabel(t, journalType)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                            <FieldErrorV2 error={errors?.journal_type} />
                        </Field>
                        {financial ? (
                            <Field data-invalid={isInvalid("account_id")}>
                                <FieldLabel htmlFor="account_id">
                                    {t("journals.account")}
                                </FieldLabel>
                                <OptionCombobox
                                    id="account_id"
                                    options={accounts}
                                    value={form.account_id}
                                    onChange={(value) =>
                                        setField("account_id", value)
                                    }
                                    placeholder={t(
                                        "journal_entries.choose_account",
                                    )}
                                    invalid={isInvalid("account_id")}
                                />
                                <FieldErrorV2 error={errors?.account_id} />
                            </Field>
                        ) : null}
                        {financial ? (
                            <Field data-invalid={isInvalid("iban")}>
                                <FieldLabel htmlFor="iban">
                                    {t("journals.iban")}
                                </FieldLabel>
                                <Input
                                    id="iban"
                                    placeholder="BE68 5390 0754 7034"
                                    value={form.iban}
                                    onChange={(e) =>
                                        setField("iban", e.target.value)
                                    }
                                    aria-invalid={isInvalid("iban")}
                                />
                                <FieldDescription>
                                    {t("journals.iban_hint")}
                                </FieldDescription>
                                <FieldErrorV2 error={errors?.iban} />
                            </Field>
                        ) : null}
                        <Field data-invalid={isInvalid("is_active")}>
                            <FieldLabel htmlFor="is_active">
                                {t("common.active")}
                            </FieldLabel>
                            <YesNoSelect
                                id="is_active"
                                value={form.is_active}
                                onChange={(value) =>
                                    setField("is_active", value)
                                }
                                invalid={isInvalid("is_active")}
                            />
                            <FieldErrorV2 error={errors?.is_active} />
                        </Field>
                    </FieldGroup>
                </FieldSet>
                <Field orientation="horizontal">
                    <div className="text-right mt-8 w-full">
                        <Button
                            className="mr-3"
                            variant="outline"
                            onClick={(e) => {
                                e.preventDefault();
                                navigate(-1);
                            }}
                        >
                            {t("common.cancel")}
                        </Button>
                        <Button type="submit">
                            {id ? t("common.update") : t("common.create")}
                        </Button>
                    </div>
                </Field>
            </form>
        </ConditionalCard>
    );
}
