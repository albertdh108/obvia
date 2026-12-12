/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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
import { Button, Checkbox, FieldErrorV2, Input } from "@/components/ui";
import { useAppDispatch } from "@/store/hooks.ts";
import {
    get_full,
    update,
} from "@/components/modules/settings/owner_profile/lib/slice.ts";
import {
    type OwnerProfileErrors,
    type OwnerProfileFull,
} from "@/components/modules/settings/owner_profile/lib/interface";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
import { Field, FieldGroup, FieldLabel, FieldSet } from "@/components/ui/field";
import Address from "@/components/modules/address/Address";
import {
    type Address as AddressInterface,
    type AddressErrors,
} from "@/components/modules/address/lib/interface";
import {
    normalizeAddress,
    defaultAddress,
} from "@/components/modules/address/lib/utils";
import {
    InputGroup,
    InputGroupAddon,
    InputGroupInput,
    InputGroupText,
} from "@/components/ui/input-group";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useTranslation } from "react-i18next";
import {
    companyChanged,
    useCompanyPack,
} from "@/components/modules/countries/lib/use_company_pack";
import { useCountries } from "@/components/modules/countries/lib/use_countries";
import { onboardingChanged } from "@/components/modules/countries/lib/use_onboarding";
import { Can } from "@/components/modules/access/Can";

export default function OwnerProfile() {
    const { t } = useTranslation();
    const [id, setId] = React.useState<string>("");
    const [ownerProfileType, setOwnerProfileType] = React.useState<
        string | undefined
    >("natural");
    const [name, setName] = React.useState("");
    const [contactName, setContactName] = React.useState("");
    const [email, setEmail] = React.useState("");
    const [website, setWebsite] = React.useState("");
    const [documentPrefix, setDocumentPrefix] = React.useState("");
    const [phoneNumber, setPhoneNumber] = React.useState("");
    const [vatNumber, setVatNumber] = React.useState("");
    const [registrationNumber, setRegistrationNumber] = React.useState("");
    const [hadRegistration, setHadRegistration] = React.useState(false);
    // The register number (NL: KvK-nummer) is shown when the pack of the
    // company's country asks it, or when the company has one.
    const companyPack = useCompanyPack();
    const countries = useCountries();
    const asksRegistration =
        countries?.countries
            .find((c) => c.country === companyPack?.country)
            ?.setup?.identifiers.includes("registration_number") ?? false;
    const showRegistration = asksRegistration || hadRegistration;
    const [billingAddress, setBillingAddress] = React.useState<
        AddressInterface | null | undefined
    >(defaultAddress());
    const [mailingAddress, setMailingAddress] = React.useState<
        AddressInterface | null | undefined
    >(undefined);
    const dispatch = useAppDispatch();
    const [errors, setErrors] = React.useState<OwnerProfileErrors | null>(null);

    const WEBSITE_PREFIX = "https://";

    // Strips any protocol the user types or pastes (http://, https://)
    const stripProtocol = (value: string) =>
        value.trim().replace(/^https?:\/\//i, "");

    const setData = useCallback((data: OwnerProfileFull | undefined) => {
        if (typeof data === "undefined") return;
        setId(data.id);
        setOwnerProfileType(data.owner_profile_type);
        setName(data.name);
        setContactName(data.contact_name ?? "");
        setEmail(data.email);
        setWebsite(data.website ?? "");
        setDocumentPrefix(data.document_prefix ?? "");
        setPhoneNumber(data.phone_number ?? "");
        setVatNumber(data.vat_number ?? "");
        setRegistrationNumber(data.registration_number ?? "");
        setHadRegistration(!!data.registration_number);
        setBillingAddress(
            data.billing_address === null
                ? defaultAddress()
                : normalizeAddress(data.billing_address),
        );
        setMailingAddress(normalizeAddress(data.mailing_address));
    }, []);

    useEffect(() => {
        const promise = dispatch(get_full());

        promise.then((action) => {
            if (!get_full.fulfilled.match(action)) return;

            const result = action.payload;
            if (result.kind === "success") {
                setData(result.data.data);
            }
        });

        return () => promise.abort();
    }, [dispatch, setData]);

    const handleUpdate = async (e: React.SubmitEvent) => {
        e.preventDefault();
        setErrors(null);

        const result = await dispatch(
            update({
                input: {
                    id,
                    name,
                    contactName,
                    email,
                    website,
                    documentPrefix,
                    phoneNumber,
                    vatNumber,
                    registrationNumber: showRegistration
                        ? registrationNumber
                        : undefined,
                    ownerProfileType,
                    billingAddress,
                    mailingAddress,
                },
            }),
        ).unwrap();

        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setData(data);
                // The VAT number or address may give the company its country,
                // or correct the country still to confirm.
                companyChanged();
                onboardingChanged();
                toast.add({
                    type: "success",
                    title: t("common.saved"),
                });
            },
            onFieldErrors: setErrors,
        });
    };

    const handleNeedMailingAddressChange = () => {
        if (mailingAddress === null || typeof mailingAddress === "undefined") {
            setMailingAddress(defaultAddress());
        } else {
            setMailingAddress(undefined);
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
        keyof OwnerProfileErrors,
        "billing_address" | "mailing_address"
    >;

    const clearError = useCallback((field: FlatErrorKey) => {
        setErrors((prev) =>
            prev && prev[field] != null ? { ...prev, [field]: null } : prev,
        );
    }, []);

    return (
        <>
            <form
                onSubmit={handleUpdate}
                className="space-y-4"
                autoComplete={"off"}
            >
                <FieldSet>
                    <FieldGroup>
                        <Field
                            data-invalid={
                                typeof errors?.owner_profile_type === "string"
                            }
                        >
                            <FieldLabel htmlFor="owner_profile_type">
                                {t("common.type")}
                            </FieldLabel>
                            <Select
                                value={ownerProfileType}
                                onValueChange={(val) => {
                                    clearError("owner_profile_type");
                                    setOwnerProfileType(val);
                                }}
                            >
                                <SelectTrigger
                                    id="owner_profile_type"
                                    className={"w-full"}
                                    aria-invalid={
                                        typeof errors?.owner_profile_type ===
                                        "string"
                                    }
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="natural">
                                        {t("settings.natural_person")}
                                    </SelectItem>
                                    <SelectItem value="legal">
                                        {t("settings.legal_person")}
                                    </SelectItem>
                                </SelectContent>
                            </Select>
                            <FieldErrorV2 error={errors?.owner_profile_type} />
                        </Field>
                        <Field data-invalid={typeof errors?.name === "string"}>
                            <FieldLabel htmlFor="name">
                                {ownerProfileType === "legal"
                                    ? t("settings.legal_person_name")
                                    : t("common.name")}
                            </FieldLabel>
                            <Input
                                id="name"
                                type="text"
                                placeholder={
                                    ownerProfileType === "legal"
                                        ? t("common.example_company")
                                        : t("common.example_person")
                                }
                                value={name}
                                onChange={(e) => {
                                    clearError("name");
                                    setName(e.target.value);
                                }}
                                aria-invalid={typeof errors?.name === "string"}
                            />
                            <FieldErrorV2 error={errors?.name} />
                        </Field>
                        {ownerProfileType === "legal" ? (
                            <>
                                <Field
                                    data-invalid={
                                        typeof errors?.contact_name === "string"
                                    }
                                >
                                    <FieldLabel htmlFor="contact_name">
                                        {t("customers.contact_name")}
                                    </FieldLabel>
                                    <Input
                                        id="contact_name"
                                        type="text"
                                        placeholder={t("common.example_person")}
                                        value={contactName}
                                        onChange={(e) => {
                                            clearError("contact_name");
                                            setContactName(e.target.value);
                                        }}
                                        aria-invalid={
                                            typeof errors?.contact_name ===
                                            "string"
                                        }
                                    />

                                    <FieldErrorV2
                                        error={errors?.contact_name}
                                    />
                                </Field>
                            </>
                        ) : null}
                        <Field data-invalid={typeof errors?.email === "string"}>
                            <FieldLabel htmlFor="email">
                                {ownerProfileType === "legal"
                                    ? t("customers.contact_email")
                                    : t("common.email_address")}
                            </FieldLabel>
                            <Input
                                id="email"
                                type="text"
                                placeholder={t("settings.example_email")}
                                value={email}
                                onChange={(e) => {
                                    clearError("email");
                                    setEmail(e.target.value);
                                }}
                                aria-invalid={typeof errors?.email === "string"}
                            />
                            <FieldErrorV2 error={errors?.email} />
                        </Field>
                        <Field
                            data-invalid={typeof errors?.website === "string"}
                        >
                            <FieldLabel htmlFor="website">
                                {t("settings.website")}
                            </FieldLabel>
                            <InputGroup>
                                <InputGroupAddon>
                                    <InputGroupText>
                                        {WEBSITE_PREFIX}
                                    </InputGroupText>
                                </InputGroupAddon>
                                <InputGroupInput
                                    id="website"
                                    type="text"
                                    inputMode="url"
                                    autoComplete="url"
                                    placeholder=""
                                    className="!pl-0.5"
                                    value={stripProtocol(website)}
                                    onChange={(e) => {
                                        clearError("website");
                                        const domain = stripProtocol(
                                            e.target.value,
                                        );
                                        setWebsite(
                                            domain
                                                ? `${WEBSITE_PREFIX}${domain}`
                                                : "",
                                        );
                                    }}
                                    aria-invalid={
                                        typeof errors?.website === "string"
                                    }
                                />
                            </InputGroup>{" "}
                            <FieldErrorV2 error={errors?.website} />
                        </Field>
                        <Field
                            data-invalid={
                                typeof errors?.document_prefix === "string"
                            }
                        >
                            <FieldLabel htmlFor="document_prefix">
                                {t("settings.document_prefix")}
                            </FieldLabel>
                            <Input
                                id="document_prefix"
                                type="text"
                                placeholder={t("settings.example_prefix")}
                                value={documentPrefix}
                                onChange={(e) => {
                                    clearError("document_prefix");
                                    setDocumentPrefix(e.target.value);
                                }}
                                aria-invalid={
                                    typeof errors?.document_prefix === "string"
                                }
                            />
                            <FieldErrorV2 error={errors?.document_prefix} />
                        </Field>
                        <Field
                            data-invalid={
                                typeof errors?.phone_number === "string"
                            }
                        >
                            <FieldLabel htmlFor="phone_number">
                                {ownerProfileType === "legal"
                                    ? t("customers.contact_phone")
                                    : t("common.phone")}
                            </FieldLabel>
                            <Input
                                id="phone_number"
                                type="text"
                                placeholder={t("common.example_phone")}
                                value={phoneNumber}
                                onChange={(e) => {
                                    clearError("phone_number");
                                    setPhoneNumber(e.target.value);
                                }}
                                aria-invalid={
                                    typeof errors?.phone_number === "string"
                                }
                            />
                            <FieldErrorV2 error={errors?.phone_number} />
                        </Field>
                        <Field
                            data-invalid={
                                typeof errors?.vat_number === "string"
                            }
                        >
                            <FieldLabel htmlFor="vat_number">
                                {t("common.vat_number")}
                            </FieldLabel>
                            <Input
                                id="vat_number"
                                type="text"
                                placeholder={t("common.example_vat_number")}
                                value={vatNumber}
                                onChange={(e) => {
                                    clearError("vat_number");
                                    setVatNumber(e.target.value);
                                }}
                                aria-invalid={
                                    typeof errors?.vat_number === "string"
                                }
                            />
                            <FieldErrorV2 error={errors?.vat_number} />
                        </Field>
                        {showRegistration ? (
                            <Field
                                data-invalid={
                                    typeof errors?.registration_number ===
                                    "string"
                                }
                            >
                                <FieldLabel htmlFor="registration_number">
                                    {t("common.registration_number")}
                                </FieldLabel>
                                <Input
                                    id="registration_number"
                                    type="text"
                                    maxLength={30}
                                    value={registrationNumber}
                                    onChange={(e) => {
                                        clearError("registration_number");
                                        setRegistrationNumber(e.target.value);
                                    }}
                                    aria-invalid={
                                        typeof errors?.registration_number ===
                                        "string"
                                    }
                                />
                                <FieldErrorV2
                                    error={errors?.registration_number}
                                />
                            </Field>
                        ) : null}
                    </FieldGroup>
                </FieldSet>
                <div className="mt-8">
                    <Address
                        label={t("customers.billing_address")}
                        value={billingAddress}
                        onChange={setBillingAddress}
                        errors={errors?.billing_address}
                        setErrors={setBillingAddressErrors}
                        company
                    />
                </div>

                <FieldGroup className="mt-8">
                    <Field orientation="horizontal">
                        <Checkbox
                            id="need_mailing_address"
                            checked={
                                !(
                                    mailingAddress === null ||
                                    typeof mailingAddress === "undefined"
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
                    value={mailingAddress}
                    onChange={setMailingAddress}
                    errors={errors?.mailing_address}
                    setErrors={setMailingAddressErrors}
                />
                <Field orientation="horizontal">
                    <div className="text-right mt-8 w-full">
                        <Can module="company" action="administer">
                            <Button type="submit">{t("common.save")}</Button>
                        </Can>
                    </div>
                </Field>
            </form>
        </>
    );
}
