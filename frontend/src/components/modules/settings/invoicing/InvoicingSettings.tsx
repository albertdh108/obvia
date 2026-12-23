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
import { Button, Checkbox, FieldErrorV2, Input } from "@/components/ui";
import {
    Field,
    FieldDescription,
    FieldGroup,
    FieldLabel,
    FieldLegend,
    FieldSet,
} from "@/components/ui/field";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import type { SelectOptionList } from "@/lib/interface";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { select_list as selectJournals } from "@/components/modules/journals/lib/slice";
import { PeppolSetupPanel } from "@/components/modules/peppol/PeppolSetupPanel";
import {
    getSettings,
    updateSettings,
} from "@/components/modules/sales/lib/slice";
import {
    type InvoicingSettings as Settings,
    type InvoicingSettingsError,
    LANGUAGES,
    VAT_PERIODS,
} from "@/components/modules/sales/lib/schemas";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { Can } from "@/components/modules/access/Can";

interface FormState {
    payment_days: string;
    quote_validity_days: string;
    language: string;
    sales_journal_id: string;
    receivable_account_id: string;
    revenue_account_id: string;
    vat_account_id: string;
    iban: string;
    bic: string;
    purchase_journal_id: string;
    payable_account_id: string;
    deductible_vat_account_id: string;
    suspense_account_id: string;
    peppol_enabled: boolean;
    default_expense_account_id: string;
    vat_period: string;
    vat_settlement_payable_account_id: string;
    vat_settlement_recoverable_account_id: string;
    closing_journal_id: string;
    opening_journal_id: string;
    carried_forward_account_id: string;
    legal_reserve_account_id: string;
    other_reserves_account_id: string;
    dividend_account_id: string;
    directors_account_id: string;
    employees_account_id: string;
    other_beneficiaries_account_id: string;
    import_vat_deferral: boolean;
}

const EMPTY: FormState = {
    payment_days: "30",
    quote_validity_days: "30",
    language: "nl",
    sales_journal_id: "",
    receivable_account_id: "",
    revenue_account_id: "",
    vat_account_id: "",
    iban: "",
    bic: "",
    purchase_journal_id: "",
    payable_account_id: "",
    deductible_vat_account_id: "",
    suspense_account_id: "",
    peppol_enabled: false,
    default_expense_account_id: "",
    vat_period: "quarter",
    vat_settlement_payable_account_id: "",
    vat_settlement_recoverable_account_id: "",
    closing_journal_id: "",
    opening_journal_id: "",
    carried_forward_account_id: "",
    legal_reserve_account_id: "",
    other_reserves_account_id: "",
    dividend_account_id: "",
    directors_account_id: "",
    employees_account_id: "",
    other_beneficiaries_account_id: "",
    import_vat_deferral: false,
};

function toForm(settings: Settings): FormState {
    return {
        payment_days: String(settings.payment_days),
        quote_validity_days: String(settings.quote_validity_days),
        language: settings.language,
        sales_journal_id: settings.sales_journal_id ?? "",
        receivable_account_id: settings.receivable_account_id ?? "",
        revenue_account_id: settings.revenue_account_id ?? "",
        vat_account_id: settings.vat_account_id ?? "",
        iban: settings.iban ?? "",
        bic: settings.bic ?? "",
        purchase_journal_id: settings.purchase_journal_id ?? "",
        payable_account_id: settings.payable_account_id ?? "",
        deductible_vat_account_id: settings.deductible_vat_account_id ?? "",
        suspense_account_id: settings.suspense_account_id ?? "",
        peppol_enabled: settings.peppol_enabled ?? false,
        import_vat_deferral: settings.import_vat_deferral ?? false,
        default_expense_account_id: settings.default_expense_account_id ?? "",
        vat_period: settings.vat_period || "quarter",
        vat_settlement_payable_account_id:
            settings.vat_settlement_payable_account_id ?? "",
        vat_settlement_recoverable_account_id:
            settings.vat_settlement_recoverable_account_id ?? "",
        closing_journal_id: settings.closing_journal_id ?? "",
        opening_journal_id: settings.opening_journal_id ?? "",
        carried_forward_account_id: settings.carried_forward_account_id ?? "",
        legal_reserve_account_id: settings.legal_reserve_account_id ?? "",
        other_reserves_account_id: settings.other_reserves_account_id ?? "",
        dividend_account_id: settings.dividend_account_id ?? "",
        directors_account_id: settings.directors_account_id ?? "",
        employees_account_id: settings.employees_account_id ?? "",
        other_beneficiaries_account_id:
            settings.other_beneficiaries_account_id ?? "",
    };
}

type AccountField =
    | "receivable_account_id"
    | "revenue_account_id"
    | "vat_account_id"
    | "payable_account_id"
    | "deductible_vat_account_id"
    | "suspense_account_id"
    | "default_expense_account_id"
    | "vat_settlement_payable_account_id"
    | "vat_settlement_recoverable_account_id"
    | "carried_forward_account_id"
    | "legal_reserve_account_id"
    | "other_reserves_account_id"
    | "dividend_account_id"
    | "directors_account_id"
    | "employees_account_id"
    | "other_beneficiaries_account_id";

/** Company-wide defaults for quotes and invoices. */
export default function InvoicingSettings() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [form, setForm] = React.useState<FormState>(EMPTY);
    const [errors, setErrors] = React.useState<InvoicingSettingsError | null>(
        null,
    );
    const [busy, setBusy] = React.useState(false);
    const [lockedUntil, setLockedUntil] = React.useState<string | null>(null);

    const journals = useSelectOptions(
        useCallback(() => dispatch(selectJournals({})).unwrap(), [dispatch]),
    );
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );

    useEffect(() => {
        let active = true;
        dispatch(getSettings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (!active) return;
                        setForm(toForm(data));
                        setLockedUntil(data.vat_locked_until ?? null);
                    },
                }),
            )
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [dispatch]);

    const set = <K extends keyof FormState>(field: K, value: FormState[K]) => {
        setForm((previous) => ({ ...previous, [field]: value }));
        setErrors((previous) =>
            previous ? { ...previous, [field]: null } : previous,
        );
    };

    const vatPeriodOptions: SelectOptionList = VAT_PERIODS.map((code) => ({
        value: code,
        title: t(`invoicing_settings.vat_period_${code}`),
    }));

    const languageOptions: SelectOptionList = LANGUAGES.map((code) => ({
        value: code,
        title: t(`sales.languages.${code}`),
    }));

    const handleSubmit = async (e: React.SubmitEvent) => {
        e.preventDefault();
        setBusy(true);
        const result = await dispatch(
            updateSettings({
                input: {
                    payment_days: Number(form.payment_days),
                    quote_validity_days: Number(form.quote_validity_days),
                    language: form.language,
                    sales_journal_id: form.sales_journal_id || null,
                    receivable_account_id: form.receivable_account_id || null,
                    revenue_account_id: form.revenue_account_id || null,
                    vat_account_id: form.vat_account_id || null,
                    iban: form.iban,
                    bic: form.bic,
                    purchase_journal_id: form.purchase_journal_id || null,
                    payable_account_id: form.payable_account_id || null,
                    deductible_vat_account_id:
                        form.deductible_vat_account_id || null,
                    suspense_account_id: form.suspense_account_id || null,
                    peppol_enabled: form.peppol_enabled,
                    import_vat_deferral: form.import_vat_deferral,
                    default_expense_account_id:
                        form.default_expense_account_id || null,
                    vat_period: form.vat_period,
                    vat_settlement_payable_account_id:
                        form.vat_settlement_payable_account_id || null,
                    vat_settlement_recoverable_account_id:
                        form.vat_settlement_recoverable_account_id || null,
                    closing_journal_id: form.closing_journal_id || null,
                    opening_journal_id: form.opening_journal_id || null,
                    carried_forward_account_id:
                        form.carried_forward_account_id || null,
                    legal_reserve_account_id:
                        form.legal_reserve_account_id || null,
                    other_reserves_account_id:
                        form.other_reserves_account_id || null,
                    dividend_account_id: form.dividend_account_id || null,
                    directors_account_id: form.directors_account_id || null,
                    employees_account_id: form.employees_account_id || null,
                    other_beneficiaries_account_id:
                        form.other_beneficiaries_account_id || null,
                },
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: () => {
                setErrors(null);
                toast.add({ type: "success", title: t("common.saved") });
            },
            onFieldErrors: setErrors,
        });
    };

    const accountField = (field: AccountField, label: string) => (
        <Field data-invalid={!!errors?.[field]}>
            <FieldLabel htmlFor={field}>{label}</FieldLabel>
            <OptionCombobox
                id={field}
                options={accounts}
                value={form[field]}
                onChange={(value) => set(field, value)}
                placeholder={t("invoicing_settings.choose_account")}
                invalid={!!errors?.[field]}
            />
            <FieldErrorV2 error={errors?.[field]} />
        </Field>
    );

    return (
        <form onSubmit={handleSubmit} className="space-y-4" autoComplete="off">
            <FieldGroup className="grid gap-4">
                <Field data-invalid={!!errors?.payment_days}>
                    <FieldLabel htmlFor="payment_days">
                        {t("invoicing_settings.payment_days")}
                    </FieldLabel>
                    <Input
                        id="payment_days"
                        type="number"
                        min={0}
                        value={form.payment_days}
                        onChange={(e) => set("payment_days", e.target.value)}
                        aria-invalid={!!errors?.payment_days}
                    />
                    <FieldErrorV2 error={errors?.payment_days} />
                </Field>
                <Field data-invalid={!!errors?.quote_validity_days}>
                    <FieldLabel htmlFor="quote_validity_days">
                        {t("invoicing_settings.quote_validity_days")}
                    </FieldLabel>
                    <Input
                        id="quote_validity_days"
                        type="number"
                        min={0}
                        value={form.quote_validity_days}
                        onChange={(e) =>
                            set("quote_validity_days", e.target.value)
                        }
                        aria-invalid={!!errors?.quote_validity_days}
                    />
                    <FieldErrorV2 error={errors?.quote_validity_days} />
                </Field>
                <Field data-invalid={!!errors?.iban}>
                    <FieldLabel htmlFor="iban">
                        {t("invoicing_settings.iban")}
                    </FieldLabel>
                    <Input
                        id="iban"
                        type="text"
                        value={form.iban}
                        onChange={(e) => set("iban", e.target.value)}
                        aria-invalid={!!errors?.iban}
                    />
                    <FieldErrorV2 error={errors?.iban} />
                </Field>
                <Field data-invalid={!!errors?.bic}>
                    <FieldLabel htmlFor="bic">
                        {t("invoicing_settings.bic")}
                    </FieldLabel>
                    <Input
                        id="bic"
                        type="text"
                        value={form.bic}
                        onChange={(e) => set("bic", e.target.value)}
                        aria-invalid={!!errors?.bic}
                    />
                    <FieldErrorV2 error={errors?.bic} />
                </Field>
                <Field data-invalid={!!errors?.language}>
                    <FieldLabel htmlFor="invoicing_language">
                        {t("invoicing_settings.language")}
                    </FieldLabel>
                    <OptionSelect
                        id="invoicing_language"
                        options={languageOptions}
                        value={form.language}
                        onChange={(value) => set("language", value)}
                    />
                    <FieldErrorV2 error={errors?.language} />
                </Field>
                <Field data-invalid={!!errors?.sales_journal_id}>
                    <FieldLabel htmlFor="sales_journal_id">
                        {t("invoicing_settings.sales_journal")}
                    </FieldLabel>
                    <OptionCombobox
                        id="sales_journal_id"
                        options={journals}
                        value={form.sales_journal_id}
                        onChange={(value) => set("sales_journal_id", value)}
                        placeholder={t("invoicing_settings.choose_journal")}
                        invalid={!!errors?.sales_journal_id}
                    />
                    <FieldErrorV2 error={errors?.sales_journal_id} />
                </Field>
                {accountField(
                    "receivable_account_id",
                    t("invoicing_settings.receivable_account"),
                )}
                {accountField(
                    "revenue_account_id",
                    t("invoicing_settings.revenue_account"),
                )}
                {accountField(
                    "vat_account_id",
                    t("invoicing_settings.vat_account"),
                )}
                <Field data-invalid={!!errors?.purchase_journal_id}>
                    <FieldLabel htmlFor="purchase_journal_id">
                        {t("invoicing_settings.purchase_journal")}
                    </FieldLabel>
                    <OptionCombobox
                        id="purchase_journal_id"
                        options={journals}
                        value={form.purchase_journal_id}
                        onChange={(value) => set("purchase_journal_id", value)}
                        placeholder={t("invoicing_settings.choose_journal")}
                        invalid={!!errors?.purchase_journal_id}
                    />
                    <FieldErrorV2 error={errors?.purchase_journal_id} />
                </Field>
                {accountField(
                    "payable_account_id",
                    t("invoicing_settings.payable_account"),
                )}
                {accountField(
                    "deductible_vat_account_id",
                    t("invoicing_settings.deductible_vat_account"),
                )}
                {accountField(
                    "suspense_account_id",
                    t("invoicing_settings.suspense_account"),
                )}
            </FieldGroup>
            <FieldSet className="mt-6">
                <FieldLegend>{t("nav.vat_returns")}</FieldLegend>
                <FieldGroup className="grid gap-4">
                    <Field data-invalid={!!errors?.vat_period}>
                        <FieldLabel htmlFor="vat_period">
                            {t("invoicing_settings.vat_period")}
                        </FieldLabel>
                        <OptionSelect
                            id="vat_period"
                            options={vatPeriodOptions}
                            value={form.vat_period}
                            onChange={(value) => set("vat_period", value)}
                        />
                        <FieldErrorV2 error={errors?.vat_period} />
                    </Field>
                    {accountField(
                        "vat_settlement_payable_account_id",
                        t("invoicing_settings.vat_settlement_payable_account"),
                    )}
                    {accountField(
                        "vat_settlement_recoverable_account_id",
                        t(
                            "invoicing_settings.vat_settlement_recoverable_account",
                        ),
                    )}
                    <Field
                        orientation="horizontal"
                        data-invalid={!!errors?.import_vat_deferral}
                    >
                        <Checkbox
                            id="import_vat_deferral"
                            checked={form.import_vat_deferral}
                            onCheckedChange={(checked) =>
                                set("import_vat_deferral", checked === true)
                            }
                        />
                        <FieldLabel htmlFor="import_vat_deferral">
                            {t("invoicing_settings.import_vat_deferral")}
                        </FieldLabel>
                    </Field>
                    <FieldDescription>
                        {t("invoicing_settings.import_vat_deferral_hint")}
                    </FieldDescription>
                    <FieldErrorV2 error={errors?.import_vat_deferral} />
                    <FieldDescription data-testid="vat-locked-until">
                        {t("invoicing_settings.vat_locked_until")}:{" "}
                        {lockedUntil
                            ? formatDate(lockedUntil)
                            : t("invoicing_settings.vat_not_locked")}
                    </FieldDescription>
                </FieldGroup>
            </FieldSet>
            <FieldSet className="mt-6">
                <FieldLegend>{t("invoicing_settings.year_end")}</FieldLegend>
                <FieldGroup className="grid gap-4">
                    <Field data-invalid={!!errors?.closing_journal_id}>
                        <FieldLabel htmlFor="closing_journal_id">
                            {t("invoicing_settings.closing_journal")}
                        </FieldLabel>
                        <OptionCombobox
                            id="closing_journal_id"
                            options={journals}
                            value={form.closing_journal_id}
                            onChange={(value) =>
                                set("closing_journal_id", value)
                            }
                            placeholder={t("invoicing_settings.choose_journal")}
                            invalid={!!errors?.closing_journal_id}
                        />
                        <FieldErrorV2 error={errors?.closing_journal_id} />
                    </Field>
                    <Field data-invalid={!!errors?.opening_journal_id}>
                        <FieldLabel htmlFor="opening_journal_id">
                            {t("invoicing_settings.opening_journal")}
                        </FieldLabel>
                        <OptionCombobox
                            id="opening_journal_id"
                            options={journals}
                            value={form.opening_journal_id}
                            onChange={(value) =>
                                set("opening_journal_id", value)
                            }
                            placeholder={t("invoicing_settings.choose_journal")}
                            invalid={!!errors?.opening_journal_id}
                        />
                        <FieldErrorV2 error={errors?.opening_journal_id} />
                    </Field>
                    {accountField(
                        "carried_forward_account_id",
                        t("invoicing_settings.carried_forward_account"),
                    )}
                    {accountField(
                        "legal_reserve_account_id",
                        t("invoicing_settings.legal_reserve_account"),
                    )}
                    {accountField(
                        "other_reserves_account_id",
                        t("invoicing_settings.other_reserves_account"),
                    )}
                    {accountField(
                        "dividend_account_id",
                        t("invoicing_settings.dividend_account"),
                    )}
                    {accountField(
                        "directors_account_id",
                        t("invoicing_settings.directors_account"),
                    )}
                    {accountField(
                        "employees_account_id",
                        t("invoicing_settings.employees_account"),
                    )}
                    {accountField(
                        "other_beneficiaries_account_id",
                        t("invoicing_settings.other_beneficiaries_account"),
                    )}
                </FieldGroup>
            </FieldSet>
            <FieldSet className="mt-6">
                <FieldLegend>{t("peppol.title")}</FieldLegend>
                <PeppolSetupPanel />
                <FieldGroup className="grid gap-4">
                    <Field
                        orientation="horizontal"
                        data-invalid={!!errors?.peppol_enabled}
                    >
                        <Checkbox
                            id="peppol_enabled"
                            checked={form.peppol_enabled}
                            onCheckedChange={(checked) =>
                                set("peppol_enabled", checked === true)
                            }
                        />
                        <FieldLabel htmlFor="peppol_enabled">
                            {t("peppol.enabled")}
                        </FieldLabel>
                    </Field>
                    <FieldErrorV2 error={errors?.peppol_enabled} />
                    {accountField(
                        "default_expense_account_id",
                        t("peppol.default_expense_account"),
                    )}
                    <FieldDescription>
                        {t("peppol.default_expense_account_hint")}
                    </FieldDescription>
                </FieldGroup>
            </FieldSet>
            <Can module="company" action="administer">
                <Button type="submit" disabled={busy}>
                    {t("common.save")}
                </Button>
            </Can>
        </form>
    );
}
