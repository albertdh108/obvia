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

import React, { useEffect } from "react";
import { useNavigate, useParams } from "react-router";
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input } from "@/components/ui";
import { ConditionalCard } from "@/components/ui/card.tsx";
import {
    Field,
    FieldGroup,
    FieldLabel,
    FieldLegend,
    FieldSet,
} from "@/components/ui/field";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import { YesNoSelect } from "@/components/modules/accounting_shared/YesNoSelect";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
import { get, save } from "./lib/slice";
import {
    FICHE_28150_BOXES,
    REFERENCE_CODE_MAX,
    type AccountError,
} from "./lib/schemas";

/** The select cannot hold "": this stands for "no box". */
const NO_BOX = "none";

interface AccountForm {
    code: string;
    name: string;
    allows_posting: boolean;
    is_active: boolean;
    fiche_28150_box: string;
    reference_code: string;
}

export default function Edit() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"] ?? null;
    const [form, setForm] = React.useState<AccountForm>({
        code: "",
        name: "",
        allows_posting: true,
        is_active: true,
        fiche_28150_box: "",
        reference_code: "",
    });
    const scheme = useCompanyPack()?.account_reference_scheme;
    // The code is shown when the pack has a scheme, or the account has one
    // already (it stays editable after a change of country).
    const [hadCode, setHadCode] = React.useState(false);
    const showReference = !!scheme || hadCode;
    const [errors, setErrors] = React.useState<AccountError | null>(null);
    const isInvalid = (field: keyof AccountError) => !!errors?.[field];
    const setField = <K extends keyof AccountForm>(
        field: K,
        value: AccountForm[K],
    ) => {
        setErrors((previous) =>
            previous ? { ...previous, [field]: null } : null,
        );
        setForm((previous) => ({ ...previous, [field]: value }));
    };

    useEffect(() => {
        if (id === null) return;
        dispatch(get({ uuid: id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setHadCode(!!data.reference_code);
                        setForm({
                            code: data.code,
                            name: data.name,
                            allows_posting: data.allows_posting,
                            is_active: data.is_active,
                            fiche_28150_box: data.fiche_28150_box ?? "",
                            reference_code: data.reference_code ?? "",
                        });
                    },
                }),
            )
            .catch(() => undefined);
    }, [dispatch, id]);

    const handleSubmit = async (e: React.SubmitEvent) => {
        e.preventDefault();
        // A hidden reference code is left out, so the server keeps it.
        const { reference_code, ...rest } = form;
        const input = showReference
            ? { ...rest, reference_code, id }
            : { ...rest, id };
        const result = await dispatch(save({ input })).unwrap();
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({ type: "success", title: t("common.saved") });
                navigate("/fokonyvi-szamla/lista");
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
                            ? t("breadcrumb.account.edit")
                            : t("breadcrumb.account.create")}
                    </FieldLegend>
                    <FieldGroup>
                        <Field data-invalid={isInvalid("code")}>
                            <FieldLabel htmlFor="code">
                                {t("accounts.code")}
                            </FieldLabel>
                            <Input
                                id="code"
                                inputMode="numeric"
                                placeholder={t("accounts.example_code")}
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
                                placeholder={t("accounts.example_name")}
                                value={form.name}
                                onChange={(e) =>
                                    setField("name", e.target.value)
                                }
                                aria-invalid={isInvalid("name")}
                            />
                            <FieldErrorV2 error={errors?.name} />
                        </Field>
                        <Field data-invalid={isInvalid("allows_posting")}>
                            <FieldLabel htmlFor="allows_posting">
                                {t("accounts.allows_posting")}
                            </FieldLabel>
                            <YesNoSelect
                                id="allows_posting"
                                value={form.allows_posting}
                                onChange={(value) =>
                                    setField("allows_posting", value)
                                }
                                invalid={isInvalid("allows_posting")}
                            />
                            <FieldErrorV2 error={errors?.allows_posting} />
                        </Field>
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
                        <Field data-invalid={isInvalid("fiche_28150_box")}>
                            <FieldLabel htmlFor="fiche_28150_box">
                                {t("accounts.fiche_28150_box")}
                            </FieldLabel>
                            <Select
                                value={form.fiche_28150_box || NO_BOX}
                                onValueChange={(value) =>
                                    setField(
                                        "fiche_28150_box",
                                        value === NO_BOX ? "" : value,
                                    )
                                }
                            >
                                <SelectTrigger
                                    id="fiche_28150_box"
                                    className="w-full"
                                    aria-invalid={isInvalid("fiche_28150_box")}
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={NO_BOX}>
                                        {t("accounts.fiche_28150_none")}
                                    </SelectItem>
                                    {FICHE_28150_BOXES.map((code) => (
                                        <SelectItem key={code} value={code}>
                                            {t(`fiches_28150.box_${code}`)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                            <FieldErrorV2 error={errors?.fiche_28150_box} />
                        </Field>
                        {showReference && (
                            <Field data-invalid={isInvalid("reference_code")}>
                                <FieldLabel htmlFor="reference_code">
                                    {scheme
                                        ? t("accounts.reference_code_scheme", {
                                              scheme,
                                          })
                                        : t("accounts.reference_code")}
                                </FieldLabel>
                                <Input
                                    id="reference_code"
                                    maxLength={REFERENCE_CODE_MAX}
                                    value={form.reference_code}
                                    onChange={(e) =>
                                        setField(
                                            "reference_code",
                                            e.target.value,
                                        )
                                    }
                                    aria-invalid={isInvalid("reference_code")}
                                />
                                <FieldErrorV2 error={errors?.reference_code} />
                            </Field>
                        )}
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
