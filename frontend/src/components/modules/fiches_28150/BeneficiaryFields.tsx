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

import type React from "react";
import { useTranslation } from "react-i18next";
import { Checkbox, FieldErrorV2, Input } from "@/components/ui";
import {
    Field,
    FieldDescription,
    FieldGroup,
    FieldLabel,
    FieldLegend,
    FieldSet,
} from "@/components/ui/field";
import type { BeneficiaryForm } from "./lib/beneficiary";
import type { BeneficiaryErrors } from "./lib/schemas";

interface Props {
    /** natural | legal */
    customerType: string;
    value: BeneficiaryForm;
    onChange: (value: BeneficiaryForm) => void;
    errors: BeneficiaryErrors | null;
}

/**
 * The 281.50 flag of a supplier and, when set, the data of the fiche: for
 * a natural person the national register number, names and birth.
 */
export default function BeneficiaryFields({
    customerType,
    value,
    onChange,
    errors,
}: Props) {
    const { t } = useTranslation();
    const set = <K extends keyof BeneficiaryForm>(
        field: K,
        fieldValue: BeneficiaryForm[K],
    ) => onChange({ ...value, [field]: fieldValue });
    const text = (
        field: Exclude<keyof BeneficiaryForm, "is_beneficiary">,
        label: string,
        props: React.ComponentProps<typeof Input> = {},
    ) => (
        <Field data-invalid={!!errors?.[field]}>
            <FieldLabel htmlFor={`fiche_${field}`}>{label}</FieldLabel>
            <Input
                id={`fiche_${field}`}
                type="text"
                value={value[field]}
                onChange={(e) => set(field, e.target.value)}
                aria-invalid={!!errors?.[field]}
                {...props}
            />
            <FieldErrorV2 error={errors?.[field]} />
        </Field>
    );
    return (
        <FieldSet className="mt-8" data-testid="fiche-28150">
            <FieldLegend>{t("fiches_28150.title")}</FieldLegend>
            <FieldGroup>
                <Field orientation="horizontal">
                    <Checkbox
                        id="is_beneficiary"
                        checked={value.is_beneficiary}
                        onCheckedChange={(checked) =>
                            set("is_beneficiary", checked === true)
                        }
                    />
                    <FieldLabel htmlFor="is_beneficiary">
                        {t("fiches_28150.is_beneficiary")}
                    </FieldLabel>
                </Field>
                {value.is_beneficiary ? (
                    <>
                        <FieldDescription>
                            {t("fiches_28150.beneficiary_hint")}
                        </FieldDescription>
                        {customerType === "natural" ? (
                            <>
                                {text(
                                    "national_number",
                                    t("fiches_28150.national_number"),
                                    {
                                        inputMode: "numeric",
                                        placeholder: "00.00.00-000.00",
                                        autoComplete: "off",
                                    },
                                )}
                                {text(
                                    "first_name",
                                    t("fiches_28150.first_name"),
                                )}
                                {text("last_name", t("fiches_28150.last_name"))}
                                {text(
                                    "birth_date",
                                    t("fiches_28150.birth_date"),
                                    { type: "date" },
                                )}
                                {text(
                                    "birth_place",
                                    t("fiches_28150.birth_place"),
                                )}
                            </>
                        ) : null}
                        {text("profession", t("fiches_28150.profession"))}
                    </>
                ) : null}
            </FieldGroup>
        </FieldSet>
    );
}
