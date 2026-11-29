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
import { get, save } from "./lib/slice";
import type { FiscalYearError } from "./lib/schemas";

interface FiscalYearForm {
    name: string;
    start_date: string;
    end_date: string;
}

export default function Edit() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"] ?? null;
    const [form, setForm] = React.useState<FiscalYearForm>({
        name: "",
        start_date: "",
        end_date: "",
    });
    const [errors, setErrors] = React.useState<FiscalYearError | null>(null);
    const isInvalid = (field: keyof FiscalYearError) => !!errors?.[field];
    const setField = (field: keyof FiscalYearForm, value: string) => {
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
                    onSuccess: ({ data }) =>
                        setForm({
                            name: data.name,
                            start_date: data.start_date,
                            end_date: data.end_date,
                        }),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, id]);

    const handleSubmit = async (e: React.SubmitEvent) => {
        e.preventDefault();
        const result = await dispatch(
            save({ input: { ...form, id } }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({ type: "success", title: t("common.saved") });
                navigate("/uzleti-ev/lista");
            },
            onFieldErrors: setErrors,
        });
    };

    const dateField = (field: "start_date" | "end_date", label: string) => (
        <Field data-invalid={isInvalid(field)}>
            <FieldLabel htmlFor={field}>{label}</FieldLabel>
            <Input
                id={field}
                type="date"
                value={form[field]}
                onChange={(e) => setField(field, e.target.value)}
                aria-invalid={isInvalid(field)}
            />
            <FieldErrorV2 error={errors?.[field]} />
        </Field>
    );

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
                            ? t("breadcrumb.fiscal_year.edit")
                            : t("breadcrumb.fiscal_year.create")}
                    </FieldLegend>
                    <FieldGroup>
                        <Field data-invalid={isInvalid("name")}>
                            <FieldLabel htmlFor="name">
                                {t("common.name")}
                            </FieldLabel>
                            <Input
                                id="name"
                                placeholder={t("fiscal_years.example_name")}
                                value={form.name}
                                onChange={(e) =>
                                    setField("name", e.target.value)
                                }
                                aria-invalid={isInvalid("name")}
                            />
                            <FieldErrorV2 error={errors?.name} />
                        </Field>
                        {dateField("start_date", t("fiscal_years.start_date"))}
                        {dateField("end_date", t("fiscal_years.end_date"))}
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
