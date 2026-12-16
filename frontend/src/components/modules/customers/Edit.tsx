/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2025 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

import React, { useCallback, useEffect, useMemo } from "react";
import type { z } from "zod";
import { Button, Checkbox, FieldErrorV2, Input } from "@/components/ui";
import { useAppDispatch } from "@/store/hooks.ts";
import {
    create,
    get_full,
    update,
} from "@/components/modules/customers/lib/slice.ts";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
import { useNavigate, useParams, useSearchParams } from "react-router";
import { ConditionalCard } from "@/components/ui/card.tsx";
import type {
    Customer,
    CustomerErrors,
} from "@/components/modules/customers/lib/interface.ts";
import {
    Field,
    FieldDescription,
    FieldGroup,
    FieldLabel,
    FieldLegend,
    FieldSet,
} from "@/components/ui/field";
import Address from "@/components/modules/address/Address";
import type { AddressErrors } from "@/components/modules/address/lib/interface";
import type { customerFormSchema } from "./lib/schemas";
import {
    normalizeAddress,
    defaultAddress,
} from "@/components/modules/address/lib/utils";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { notifyUnlessRefused } from "@/lib/api/notifyApiErrors";
import { toast } from "@/components/ui/toast-lib";
import { useTranslation } from "react-i18next";
import { LANGUAGES } from "@/components/modules/sales/lib/schemas";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import {
    canLookUp,
    lookUpQuietly,
} from "@/components/modules/peppol/lib/lookup";
import { useCan } from "@/components/modules/access/lib/use_access";
import BeneficiaryFields from "@/components/modules/fiches_28150/BeneficiaryFields";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import { useCountries } from "@/components/modules/countries/lib/use_countries";
import {
    beneficiaryFromApi,
    checkBeneficiary,
    emptyBeneficiary,
    type BeneficiaryForm,
} from "@/components/modules/fiches_28150/lib/beneficiary";
import {
    checkBeneficiary as checkFiche,
    getBeneficiary,
    saveBeneficiary,
} from "@/components/modules/fiches_28150/lib/slice";
import type { BeneficiaryErrors } from "@/components/modules/fiches_28150/lib/schemas";

/** Select value for "no language of its own: use the company language". */
const NO_LANGUAGE = "default";

interface EditProps {
    showCard?: boolean;
    createOnly?: boolean;
    onSuccess?: (customer: Customer) => void;
    onCancel?: () => void;
}

type CustomerFormState = z.infer<typeof customerFormSchema>;

export default function Edit({
    showCard = true,
    createOnly = false,
    onSuccess = undefined,
    onCancel = undefined,
}: EditProps) {
    const { t } = useTranslation();
    const params = useParams();
    const id = createOnly ? null : (params["id"] ?? null);
    const [searchParams] = useSearchParams();
    // A new contact made from the supplier list starts as a supplier.
    const newSupplier = searchParams.get("role") === "supplier";
    const listPath = newSupplier ? "/beszallito/lista" : "/vevo/lista";
    const [form, setForm] = React.useState<CustomerFormState>({
        customer_type: "natural",
        name: "",
        contact_name: "",
        email: "",
        phone_number: "",
        vat_number: "",
        status: "active",
        language: null,
        payment_days: null,
        is_customer: !newSupplier,
        is_supplier: newSupplier,
        iban: "",
        bic: "",
        registration_number: "",
        expense_account_id: null,
        billing_address: defaultAddress(),
        mailing_address: undefined,
    });
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const [errors, setErrors] = React.useState<CustomerErrors | null>(null);
    const [beneficiary, setBeneficiary] =
        React.useState<BeneficiaryForm>(emptyBeneficiary());
    const [wasBeneficiary, setWasBeneficiary] = React.useState(false);
    const [beneficiaryErrors, setBeneficiaryErrors] =
        React.useState<BeneficiaryErrors | null>(null);

    // Fiche 281.50 only for a company whose country pack has it, and only for
    // a user who may change it: without fiches_28150:update the fields stay
    // hidden and the save never sends them, so it cannot end half done.
    const companyPack = useCompanyPack();
    const canEditFiche = useCan("fiches_28150", "update");
    const ficheEnabled =
        (companyPack?.reports.includes("fiches_28150") ?? false) &&
        canEditFiche;
    // The register number (NL: KvK-nummer, or the OIN of a public body) is
    // shown when the pack of the company's or the customer's country asks
    // it, or when the customer has one.
    const countries = useCountries();
    const asksRegistration = (country: string | null | undefined) =>
        countries?.countries
            .find((c) => c.country === (country ?? "").toUpperCase())
            ?.setup?.identifiers.includes("registration_number") ?? false;
    const showRegistration =
        asksRegistration(companyPack?.country) ||
        asksRegistration(form.billing_address?.country_code) ||
        (form.registration_number ?? "") !== "";
    const ficheFlagged =
        ficheEnabled && beneficiary.is_beneficiary && form.is_supplier === true;
    const ficheInput = (customerId: string) => ({
        ...beneficiary,
        is_beneficiary: ficheFlagged,
        customer_id: customerId,
    });

    /**
     * Checks the 281.50 data before the contact is saved (here, then on the
     * server), so the contact and its 281.50 data are saved all or nothing.
     */
    const ficheReady = async (): Promise<boolean> => {
        if (!ficheFlagged) return true;
        const local = checkBeneficiary(beneficiary);
        if (local !== null) {
            setBeneficiaryErrors(
                Object.fromEntries(
                    Object.entries(local).map(([field, key]) => [
                        field,
                        t(key),
                    ]),
                ),
            );
            return false;
        }
        const result = await dispatch(
            checkFiche({ input: ficheInput(id ?? "") }),
        ).unwrap();
        let ready = false;
        handleApiResult(result, {
            onSuccess: () => {
                ready = true;
            },
            onFieldErrors: setBeneficiaryErrors,
            onError: (message) => toast.add({ type: "error", title: message }),
        });
        return ready;
    };

    /** Saves the 281.50 data once the contact is saved. */
    const saveFiche = async (customerId: string) => {
        if (!ficheEnabled || (!ficheFlagged && !wasBeneficiary)) return;
        const result = await dispatch(
            saveBeneficiary({ input: ficheInput(customerId) }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setWasBeneficiary(data.is_beneficiary);
                setBeneficiaryErrors(null);
            },
            onError: (message) => toast.add({ type: "error", title: message }),
        });
    };

    function setFormField<Key extends keyof CustomerFormState>(
        field: Key,
        value: CustomerFormState[Key],
    ) {
        setForm((prev) => ({ ...prev, [field]: value }));
    }

    const handleNeedMailingAddressChange = () => {
        if (
            form.mailing_address === null ||
            typeof form.mailing_address === "undefined"
        ) {
            setFormField("mailing_address", defaultAddress());
        } else {
            setFormField("mailing_address", undefined);
        }
    };

    const handleCreate = async () => {
        if (!(await ficheReady())) return;
        const result = await dispatch(
            create({
                input: {
                    ...form,
                    id,
                },
            }),
        ).unwrap();

        if (
            result.kind === "success" &&
            typeof result.data.data !== "undefined"
        ) {
            await saveFiche(result.data.data.id);
        }
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                toast.add({
                    type: "success",
                    title: t("common.saved"),
                });
                if (typeof data !== "undefined" && canLookUp(form)) {
                    void lookUpQuietly(dispatch, data.id);
                }
                if (
                    typeof onSuccess === "function" &&
                    typeof data !== "undefined"
                ) {
                    onSuccess(data);
                } else {
                    navigate(listPath);
                }
            },
            onFieldErrors: setErrors,
        });
    };

    const handleCancel = useCallback(
        (e: React.MouseEvent) => {
            e.preventDefault();
            if (typeof onCancel === "function") {
                onCancel();
            } else {
                navigate(-1);
            }
        },
        [navigate, onCancel],
    );

    const handleUpdate = async () => {
        if (!(await ficheReady())) return;
        const result = await dispatch(
            update({
                input: {
                    ...form,
                    id,
                },
            }),
        ).unwrap();

        if (result.kind === "success" && id !== null) {
            await saveFiche(id);
        }
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                toast.add({
                    type: "success",
                    title: t("common.saved"),
                });
                if (id !== null && canLookUp(form)) {
                    void lookUpQuietly(dispatch, id);
                }
                if (
                    typeof onSuccess === "function" &&
                    typeof data !== "undefined"
                ) {
                    onSuccess(data);
                } else {
                    navigate(listPath);
                }
            },
            onFieldErrors: setErrors,
        });
    };

    useEffect(() => {
        if (typeof id !== "string" || !ficheEnabled) return;
        // The 281.50 data is optional here: without the permission it stays
        // hidden, without an error message.
        dispatch(getBeneficiary({ customer_id: id, full: true, silent: true }))
            .unwrap()
            .then((result) => {
                notifyUnlessRefused(result);
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setBeneficiary(beneficiaryFromApi(data));
                        setWasBeneficiary(data.is_beneficiary);
                    },
                });
            })
            .catch(() => undefined);
    }, [dispatch, id, ficheEnabled]);

    useEffect(() => {
        if (typeof id === "string") {
            dispatch(get_full({ uuid: id }))
                .unwrap()
                .then(async (result) => {
                    handleApiResult(result, {
                        onSuccess: ({ data }) => {
                            if (typeof data !== "undefined") {
                                const {
                                    customer_type,
                                    name,
                                    contact_name,
                                    email,
                                    phone_number,
                                    vat_number,
                                    status,
                                    language,
                                    payment_days,
                                    is_customer,
                                    is_supplier,
                                    iban,
                                    bic,
                                    registration_number,
                                    expense_account_id,
                                    billing_address,
                                    mailing_address,
                                } = data;

                                setForm({
                                    customer_type,
                                    name,
                                    contact_name: contact_name ?? "",
                                    email: email ?? "",
                                    phone_number: phone_number ?? "",
                                    vat_number: vat_number ?? "",
                                    status,
                                    language: language ?? null,
                                    payment_days: payment_days ?? null,
                                    is_customer: is_customer ?? true,
                                    is_supplier: is_supplier ?? false,
                                    iban: iban ?? "",
                                    bic: bic ?? "",
                                    registration_number:
                                        registration_number ?? "",
                                    expense_account_id:
                                        expense_account_id ?? null,
                                    billing_address:
                                        normalizeAddress(billing_address) ??
                                        defaultAddress(),
                                    mailing_address:
                                        normalizeAddress(mailing_address),
                                });
                            }
                        },
                    });
                });
        }
    }, [dispatch, id, setErrors]);

    const handleSubmit = async (e: React.SubmitEvent) => {
        e.preventDefault();
        if (typeof id === "string") {
            handleUpdate();
        } else {
            handleCreate();
        }
    };

    type AddressKey = "billing_address" | "mailing_address";

    const addressErrorSetter = useCallback(
        (key: AddressKey) =>
            <T extends keyof AddressErrors>(value: string | null, field: T) =>
                setErrors((prev) => {
                    if (!prev) return prev;
                    // already in the desired state → keep the same reference
                    if ((prev[key]?.[field] ?? null) === value) return prev;
                    return { ...prev, [key]: { ...prev[key], [field]: value } };
                }),
        [],
    );

    const setBillingAddressErrors = useMemo(
        () => addressErrorSetter("billing_address"),
        [addressErrorSetter],
    );
    const setMailingAddressErrors = useMemo(
        () => addressErrorSetter("mailing_address"),
        [addressErrorSetter],
    );

    type FlatErrorKey = Exclude<
        keyof CustomerErrors,
        "billing_address" | "mailing_address"
    >;

    const clearError = (field: FlatErrorKey) => {
        setErrors((prev) =>
            prev && prev[field] != null ? { ...prev, [field]: null } : prev,
        );
    };

    const isInvalidField = (field: keyof CustomerErrors) =>
        typeof errors?.[field] === "string";

    return (
        <>
            <ConditionalCard showCard={showCard} className={"max-w-lg mx-auto"}>
                <form
                    onSubmit={handleSubmit}
                    className="space-y-4"
                    autoComplete={"off"}
                >
                    <FieldSet>
                        <FieldLegend>
                            {id
                                ? t("customers.title_edit")
                                : newSupplier
                                  ? t("customers.title_create_supplier")
                                  : t("customers.title_create")}
                        </FieldLegend>
                        <FieldGroup>
                            <Field
                                data-invalid={isInvalidField("customer_type")}
                            >
                                <FieldLabel htmlFor="customer_type">
                                    {t("common.type")}
                                </FieldLabel>
                                <Select
                                    value={form.customer_type}
                                    onValueChange={(val) => {
                                        clearError("customer_type");
                                        setFormField("customer_type", val);
                                    }}
                                >
                                    <SelectTrigger
                                        className={"w-full"}
                                        aria-invalid={isInvalidField(
                                            "customer_type",
                                        )}
                                    >
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="natural">
                                            {t("customers.natural_person")}
                                        </SelectItem>
                                        <SelectItem value="legal">
                                            {t("customers.legal_person")}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                                <FieldErrorV2 error={errors?.customer_type} />
                            </Field>
                            <Field data-invalid={isInvalidField("name")}>
                                <FieldLabel htmlFor="name">
                                    {form.customer_type === "legal"
                                        ? t("customers.legal_person_name")
                                        : t("common.name")}
                                </FieldLabel>
                                <Input
                                    id="name"
                                    type="text"
                                    placeholder={
                                        form.customer_type === "legal"
                                            ? t("common.example_company")
                                            : t("common.example_person")
                                    }
                                    value={form.name}
                                    onChange={(e) => {
                                        clearError("name");
                                        setFormField("name", e.target.value);
                                    }}
                                    aria-invalid={isInvalidField("name")}
                                />
                                <FieldErrorV2 error={errors?.name} />
                            </Field>
                            {form.customer_type === "legal" ? (
                                <>
                                    <Field
                                        data-invalid={isInvalidField(
                                            "contact_name",
                                        )}
                                    >
                                        <FieldLabel htmlFor="contact_name">
                                            {t("customers.contact_name")}
                                        </FieldLabel>
                                        <Input
                                            id="contact_name"
                                            type="text"
                                            placeholder={t(
                                                "common.example_person",
                                            )}
                                            value={form.contact_name}
                                            onChange={(e) => {
                                                clearError("contact_name");
                                                setFormField(
                                                    "contact_name",
                                                    e.target.value,
                                                );
                                            }}
                                            aria-invalid={isInvalidField(
                                                "contact_name",
                                            )}
                                        />

                                        <FieldErrorV2
                                            error={errors?.contact_name}
                                        />
                                    </Field>
                                </>
                            ) : null}
                            <Field data-invalid={isInvalidField("email")}>
                                <FieldLabel htmlFor="email">
                                    {form.customer_type === "legal"
                                        ? t("customers.contact_email")
                                        : t("common.email_address")}
                                </FieldLabel>
                                <Input
                                    id="email"
                                    type="text"
                                    placeholder={t("customers.example_email")}
                                    value={form.email}
                                    onChange={(e) => {
                                        clearError("email");
                                        setFormField("email", e.target.value);
                                    }}
                                    aria-invalid={isInvalidField("email")}
                                />
                                <FieldErrorV2 error={errors?.email} />
                            </Field>
                            <Field
                                data-invalid={isInvalidField("phone_number")}
                            >
                                <FieldLabel htmlFor="phone_number">
                                    {form.customer_type === "legal"
                                        ? t("customers.contact_phone")
                                        : t("common.phone")}
                                </FieldLabel>
                                <Input
                                    id="phone_number"
                                    type="text"
                                    placeholder={t("common.example_phone")}
                                    value={form.phone_number}
                                    onChange={(e) => {
                                        clearError("phone_number");
                                        setFormField(
                                            "phone_number",
                                            e.target.value,
                                        );
                                    }}
                                    aria-invalid={isInvalidField(
                                        "phone_number",
                                    )}
                                />
                                <FieldErrorV2 error={errors?.phone_number} />
                            </Field>
                            <Field data-invalid={isInvalidField("vat_number")}>
                                <FieldLabel htmlFor="vat_number">
                                    {t("common.vat_number")}
                                </FieldLabel>
                                <Input
                                    id="vat_number"
                                    type="text"
                                    placeholder={t("common.example_vat_number")}
                                    value={form.vat_number ?? ""}
                                    onChange={(e) => {
                                        clearError("vat_number");
                                        setFormField(
                                            "vat_number",
                                            e.target.value,
                                        );
                                    }}
                                    aria-invalid={isInvalidField("vat_number")}
                                />
                                <FieldErrorV2 error={errors?.vat_number} />
                            </Field>
                            {showRegistration ? (
                                <Field
                                    data-invalid={isInvalidField(
                                        "registration_number",
                                    )}
                                >
                                    <FieldLabel htmlFor="registration_number">
                                        {t("common.registration_number")}
                                    </FieldLabel>
                                    <Input
                                        id="registration_number"
                                        type="text"
                                        value={form.registration_number ?? ""}
                                        onChange={(e) => {
                                            clearError("registration_number");
                                            setFormField(
                                                "registration_number",
                                                e.target.value,
                                            );
                                        }}
                                        aria-invalid={isInvalidField(
                                            "registration_number",
                                        )}
                                    />
                                    <FieldErrorV2
                                        error={errors?.registration_number}
                                    />
                                </Field>
                            ) : null}
                            <Field data-invalid={isInvalidField("status")}>
                                <FieldLabel htmlFor="status">
                                    {t("common.status")}
                                </FieldLabel>
                                <Select
                                    value={form.status}
                                    onValueChange={(val) => {
                                        clearError("status");
                                        setFormField("status", val);
                                    }}
                                >
                                    <SelectTrigger
                                        className={"w-full"}
                                        aria-invalid={isInvalidField("status")}
                                    >
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="active">
                                            {t("common.active")}
                                        </SelectItem>
                                        <SelectItem value="inactive">
                                            {t("common.inactive")}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                                <FieldErrorV2 error={errors?.status} />
                            </Field>
                            <Field data-invalid={isInvalidField("language")}>
                                <FieldLabel htmlFor="language">
                                    {t("customers.language")}
                                </FieldLabel>
                                <Select
                                    value={form.language ?? NO_LANGUAGE}
                                    onValueChange={(val) => {
                                        clearError("language");
                                        setFormField(
                                            "language",
                                            val === NO_LANGUAGE ? null : val,
                                        );
                                    }}
                                >
                                    <SelectTrigger
                                        id="language"
                                        className={"w-full"}
                                        aria-invalid={isInvalidField(
                                            "language",
                                        )}
                                    >
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value={NO_LANGUAGE}>
                                            {t("customers.no_language")}
                                        </SelectItem>
                                        {LANGUAGES.map((code) => (
                                            <SelectItem key={code} value={code}>
                                                {t(`sales.languages.${code}`)}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <FieldErrorV2 error={errors?.language} />
                            </Field>
                            <Field
                                data-invalid={isInvalidField("payment_days")}
                            >
                                <FieldLabel htmlFor="payment_days">
                                    {t("customers.payment_days")}
                                </FieldLabel>
                                <Input
                                    id="payment_days"
                                    type="number"
                                    min={0}
                                    max={365}
                                    value={form.payment_days ?? ""}
                                    onChange={(e) => {
                                        clearError("payment_days");
                                        setFormField(
                                            "payment_days",
                                            e.target.value === ""
                                                ? null
                                                : Number(e.target.value),
                                        );
                                    }}
                                    aria-invalid={isInvalidField(
                                        "payment_days",
                                    )}
                                />
                                <FieldDescription>
                                    {t("customers.payment_days_hint")}
                                </FieldDescription>
                                <FieldErrorV2 error={errors?.payment_days} />
                            </Field>
                        </FieldGroup>
                    </FieldSet>
                    <FieldSet className="mt-8">
                        <FieldLegend>{t("customers.roles")}</FieldLegend>
                        <FieldGroup>
                            <Field orientation="horizontal">
                                <Checkbox
                                    id="is_customer"
                                    checked={form.is_customer ?? true}
                                    onCheckedChange={(checked) =>
                                        setFormField(
                                            "is_customer",
                                            checked === true,
                                        )
                                    }
                                />
                                <FieldLabel htmlFor="is_customer">
                                    {t("customers.is_customer")}
                                </FieldLabel>
                            </Field>
                            <Field orientation="horizontal">
                                <Checkbox
                                    id="is_supplier"
                                    checked={form.is_supplier ?? false}
                                    onCheckedChange={(checked) =>
                                        setFormField(
                                            "is_supplier",
                                            checked === true,
                                        )
                                    }
                                />
                                <FieldLabel htmlFor="is_supplier">
                                    {t("customers.is_supplier")}
                                </FieldLabel>
                            </Field>
                            <FieldErrorV2
                                error={
                                    errors?.is_customer ?? errors?.is_supplier
                                }
                            />
                            <Field data-invalid={isInvalidField("iban")}>
                                <FieldLabel htmlFor="iban">
                                    {t("customers.iban")}
                                </FieldLabel>
                                <Input
                                    id="iban"
                                    type="text"
                                    value={form.iban ?? ""}
                                    onChange={(e) => {
                                        clearError("iban");
                                        setFormField("iban", e.target.value);
                                    }}
                                    aria-invalid={isInvalidField("iban")}
                                />
                                <FieldErrorV2 error={errors?.iban} />
                            </Field>
                            <Field data-invalid={isInvalidField("bic")}>
                                <FieldLabel htmlFor="bic">
                                    {t("customers.bic")}
                                </FieldLabel>
                                <Input
                                    id="bic"
                                    type="text"
                                    value={form.bic ?? ""}
                                    onChange={(e) => {
                                        clearError("bic");
                                        setFormField("bic", e.target.value);
                                    }}
                                    aria-invalid={isInvalidField("bic")}
                                />
                                <FieldErrorV2 error={errors?.bic} />
                            </Field>
                            <Field
                                data-invalid={isInvalidField(
                                    "expense_account_id",
                                )}
                            >
                                <FieldLabel htmlFor="expense_account_id">
                                    {t("customers.expense_account")}
                                </FieldLabel>
                                <OptionCombobox
                                    id="expense_account_id"
                                    options={accounts}
                                    value={form.expense_account_id ?? ""}
                                    onChange={(value) => {
                                        clearError("expense_account_id");
                                        setFormField(
                                            "expense_account_id",
                                            value === "" ? null : value,
                                        );
                                    }}
                                    placeholder={t(
                                        "invoicing_settings.choose_account",
                                    )}
                                    invalid={isInvalidField(
                                        "expense_account_id",
                                    )}
                                />
                                <FieldDescription>
                                    {t("customers.expense_account_hint")}
                                </FieldDescription>
                                <FieldErrorV2
                                    error={errors?.expense_account_id}
                                />
                            </Field>
                        </FieldGroup>
                    </FieldSet>
                    {form.is_supplier && ficheEnabled ? (
                        <BeneficiaryFields
                            customerType={form.customer_type ?? "natural"}
                            value={beneficiary}
                            onChange={(value) => {
                                setBeneficiaryErrors(null);
                                setBeneficiary(value);
                            }}
                            errors={beneficiaryErrors}
                        />
                    ) : null}
                    <div className="mt-8">
                        <Address
                            label={t("customers.billing_address")}
                            value={form.billing_address}
                            onChange={(value) =>
                                setFormField("billing_address", value)
                            }
                            errors={errors?.billing_address}
                            setErrors={setBillingAddressErrors}
                        />
                    </div>

                    <FieldGroup className="mt-8">
                        <Field orientation="horizontal">
                            <Checkbox
                                id="need_mailing_address"
                                checked={
                                    !(
                                        form.mailing_address === null ||
                                        typeof form.mailing_address ===
                                            "undefined"
                                    )
                                }
                                onCheckedChange={() =>
                                    handleNeedMailingAddressChange()
                                }
                            />
                            <FieldLabel htmlFor="need_mailing_address">
                                {t("customers.mailing_address_differs")}
                            </FieldLabel>
                        </Field>
                    </FieldGroup>

                    <Address
                        label={t("customers.mailing_address")}
                        value={form.mailing_address}
                        onChange={(value) =>
                            setFormField("mailing_address", value)
                        }
                        errors={errors?.mailing_address}
                        setErrors={setMailingAddressErrors}
                    />
                    <Field orientation="horizontal">
                        <div className="text-right mt-8 w-full">
                            <Button
                                className="mr-3"
                                variant="outline"
                                onClick={handleCancel}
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
        </>
    );
}
