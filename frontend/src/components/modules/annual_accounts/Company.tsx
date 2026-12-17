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
import { Plus, Trash } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input, Label } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { listLabel } from "./lib/helpers";
import type {
    CompanySettings,
    FieldErrors,
    ListItem,
    Officer,
} from "./lib/schemas";
import type { OfficerInput } from "./lib/service";
import { getCompany, saveCompany } from "./lib/slice";
import { Can } from "@/components/modules/access/Can";

const OFFICER_FIELDS = [
    "street",
    "number",
    "box",
    "postal_code",
    "city",
    "country",
] as const;

const emptyOfficer = (): OfficerInput => ({
    kind: "person",
    name: "",
    first_name: "",
    enterprise_number: "",
    function: "",
    mandate_start: "",
    mandate_end: "",
    street: "",
    number: "",
    box: "",
    postal_code: "",
    city: "",
    country: "BE",
});

const toInput = (officer: Officer): OfficerInput => ({
    kind: officer.kind,
    name: officer.name ?? "",
    first_name: officer.first_name ?? "",
    enterprise_number: officer.enterprise_number ?? "",
    function: officer.function ?? "",
    mandate_start: officer.mandate_start ?? "",
    mandate_end: officer.mandate_end ?? "",
    street: officer.street ?? "",
    number: officer.number ?? "",
    box: officer.box ?? "",
    postal_code: officer.postal_code ?? "",
    city: officer.city ?? "",
    country: officer.country ?? "",
});

function TextField({
    id,
    label,
    value,
    onChange,
    error,
    type = "text",
    className = "",
}: {
    id: string;
    label: string;
    value: string;
    onChange: (value: string) => void;
    error?: string;
    type?: string;
    className?: string;
}) {
    return (
        <div className={`grid gap-1 ${className}`}>
            <Label htmlFor={id}>{label}</Label>
            <Input
                id={id}
                type={type}
                value={value}
                onChange={(e) => onChange(e.target.value)}
                aria-invalid={!!error}
            />
            <FieldErrorV2 error={error} />
        </div>
    );
}

/**
 * The company data of the annual account that Obvia does not keep elsewhere:
 * legal form, court, last deed, directors and auditors. Saved for the
 * company; each annual account keeps the copy it was saved with.
 */
export default function Company({ onSaved }: { onSaved: () => void }) {
    const { t, i18n } = useTranslation();
    const dispatch = useAppDispatch();
    const [settings, setSettings] = React.useState<CompanySettings | null>(
        null,
    );
    const [legalForm, setLegalForm] = React.useState("");
    const [court, setCourt] = React.useState("");
    const [lastDeed, setLastDeed] = React.useState("");
    const [officers, setOfficers] = React.useState<OfficerInput[]>([]);
    const [errors, setErrors] = React.useState<FieldErrors | null>(null);
    const [saving, setSaving] = React.useState(false);

    const apply = (data: CompanySettings) => {
        setSettings(data);
        setLegalForm(data.company.legal_form ?? "");
        setCourt(data.company.court ?? "");
        setLastDeed(data.company.last_deed_date ?? "");
        setOfficers(data.officers.map(toInput));
    };

    useEffect(() => {
        const request = dispatch(getCompany({}));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => apply(data),
                    onError: (message) =>
                        toast.add({ type: "error", title: message }),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch]);

    if (settings === null) return null;

    const options = (items: ListItem[]) =>
        items.map((item) => ({
            value: item.code,
            title: listLabel(item, i18n.language),
        }));

    const setOfficer = (
        index: number,
        field: keyof OfficerInput,
        value: string,
    ) =>
        setOfficers((list) =>
            list.map((o, i) => (i === index ? { ...o, [field]: value } : o)),
        );

    const handleSave = async () => {
        setErrors(null);
        setSaving(true);
        const result = await dispatch(
            saveCompany({
                input: {
                    legal_form: legalForm,
                    court,
                    last_deed_date: lastDeed,
                    officers,
                },
            }),
        ).unwrap();
        setSaving(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                apply(data);
                toast.add({
                    type: "success",
                    title: t("annual_accounts.company_saved"),
                });
                onSaved();
            },
            onFieldErrors: setErrors,
            onError: (message) => toast.add({ type: "error", title: message }),
        });
    };

    const company = settings.company;
    const address = [
        [company.street, company.number, company.box].filter(Boolean).join(" "),
        [company.postal_code, company.city].filter(Boolean).join(" "),
        company.country,
    ]
        .filter(Boolean)
        .join(", ");

    return (
        <Card>
            <CardHeader>
                <CardTitle>{t("annual_accounts.company")}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-6">
                <div className="grid gap-1 text-sm" data-testid="company">
                    <span className="font-semibold">
                        {company.name}
                        {company.enterprise_number
                            ? ` (${company.enterprise_number})`
                            : ""}
                    </span>
                    <span>{address}</span>
                    <span className="text-xs text-muted-foreground">
                        {t("annual_accounts.company_hint")}
                    </span>
                </div>
                <div className="grid gap-4 md:grid-cols-3">
                    <div className="grid gap-1">
                        <Label htmlFor="legal_form">
                            {t("annual_accounts.legal_form")}
                        </Label>
                        <OptionSelect
                            id="legal_form"
                            options={options(settings.legal_forms)}
                            value={legalForm}
                            onChange={setLegalForm}
                        />
                        <FieldErrorV2 error={errors?.legal_form} />
                    </div>
                    <div className="grid gap-1">
                        <Label htmlFor="court">
                            {t("annual_accounts.court")}
                        </Label>
                        <OptionSelect
                            id="court"
                            options={options(settings.courts)}
                            value={court}
                            onChange={setCourt}
                        />
                        <FieldErrorV2 error={errors?.court} />
                    </div>
                    <TextField
                        id="last_deed_date"
                        type="date"
                        label={t("annual_accounts.last_deed_date")}
                        value={lastDeed}
                        onChange={setLastDeed}
                        error={errors?.last_deed_date}
                    />
                </div>
                <div className="space-y-4">
                    <p className="text-sm font-semibold">
                        {t("annual_accounts.officers")}
                    </p>
                    {officers.map((officer, index) => {
                        const id = (field: string) =>
                            `officer_${index}_${field}`;
                        const error = (field: string) =>
                            errors?.[`officers.${index}.${field}`];
                        const person = officer.kind === "person";
                        return (
                            <div
                                key={index}
                                className="grid gap-3 rounded-md border p-3 md:grid-cols-4"
                                data-testid="officer"
                            >
                                <div className="grid gap-1">
                                    <Label htmlFor={id("kind")}>
                                        {t("annual_accounts.officer_kind")}
                                    </Label>
                                    <OptionSelect
                                        id={id("kind")}
                                        options={[
                                            {
                                                value: "person",
                                                title: t(
                                                    "annual_accounts.kind_person",
                                                ),
                                            },
                                            {
                                                value: "company",
                                                title: t(
                                                    "annual_accounts.kind_company",
                                                ),
                                            },
                                        ]}
                                        value={officer.kind}
                                        onChange={(v) =>
                                            setOfficer(index, "kind", v)
                                        }
                                    />
                                    <FieldErrorV2 error={error("kind")} />
                                </div>
                                <TextField
                                    id={id("name")}
                                    label={
                                        person
                                            ? t("annual_accounts.last_name")
                                            : t("annual_accounts.company_name")
                                    }
                                    value={officer.name}
                                    onChange={(v) =>
                                        setOfficer(index, "name", v)
                                    }
                                    error={error("name")}
                                />
                                {person ? (
                                    <TextField
                                        id={id("first_name")}
                                        label={t("annual_accounts.first_name")}
                                        value={officer.first_name}
                                        onChange={(v) =>
                                            setOfficer(index, "first_name", v)
                                        }
                                        error={error("first_name")}
                                    />
                                ) : (
                                    <TextField
                                        id={id("enterprise_number")}
                                        label={t(
                                            "annual_accounts.enterprise_number",
                                        )}
                                        value={officer.enterprise_number}
                                        onChange={(v) =>
                                            setOfficer(
                                                index,
                                                "enterprise_number",
                                                v,
                                            )
                                        }
                                        error={error("enterprise_number")}
                                    />
                                )}
                                <div className="grid gap-1">
                                    <Label htmlFor={id("function")}>
                                        {t("annual_accounts.function")}
                                    </Label>
                                    <OptionSelect
                                        id={id("function")}
                                        options={options(settings.functions)}
                                        value={officer.function}
                                        onChange={(v) =>
                                            setOfficer(index, "function", v)
                                        }
                                    />
                                    <FieldErrorV2 error={error("function")} />
                                </div>
                                <TextField
                                    id={id("mandate_start")}
                                    type="date"
                                    label={t("annual_accounts.mandate_start")}
                                    value={officer.mandate_start}
                                    onChange={(v) =>
                                        setOfficer(index, "mandate_start", v)
                                    }
                                    error={error("mandate_start")}
                                />
                                <TextField
                                    id={id("mandate_end")}
                                    type="date"
                                    label={t("annual_accounts.mandate_end")}
                                    value={officer.mandate_end}
                                    onChange={(v) =>
                                        setOfficer(index, "mandate_end", v)
                                    }
                                    error={error("mandate_end")}
                                />
                                {OFFICER_FIELDS.map((field) => (
                                    <TextField
                                        key={field}
                                        id={id(field)}
                                        label={t(`annual_accounts.${field}`)}
                                        value={officer[field]}
                                        onChange={(v) =>
                                            setOfficer(index, field, v)
                                        }
                                        error={error(field)}
                                    />
                                ))}
                                <Button
                                    type="button"
                                    variant="outline"
                                    className="self-end"
                                    aria-label={t(
                                        "annual_accounts.remove_officer",
                                    )}
                                    onClick={() =>
                                        setOfficers((list) =>
                                            list.filter((_, i) => i !== index),
                                        )
                                    }
                                >
                                    <Trash />
                                </Button>
                            </div>
                        );
                    })}
                    <FieldErrorV2 error={errors?.officers} />
                    <Can module="annual_accounts" action="update">
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() =>
                                setOfficers((list) => [...list, emptyOfficer()])
                            }
                        >
                            <Plus /> {t("annual_accounts.add_officer")}
                        </Button>
                    </Can>
                </div>
                <Can module="annual_accounts" action="update">
                    <Button
                        type="button"
                        disabled={saving}
                        onClick={() => void handleSave()}
                    >
                        {t("annual_accounts.save_company")}
                    </Button>
                </Can>
            </CardContent>
        </Card>
    );
}
