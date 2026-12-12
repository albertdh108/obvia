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

import React from "react";
import { Link, useNavigate } from "react-router";
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input } from "@/components/ui";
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
    FieldSet,
} from "@/components/ui/field";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
import Address from "@/components/modules/address/Address";
import type {
    Address as AddressValue,
    AddressErrors,
} from "@/components/modules/address/lib/interface";
import { defaultAddress } from "@/components/modules/address/lib/utils";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks";
import { countryName } from "@/i18n/names";
import type { Translation } from "@/i18n/locales/hu";
import { onboardingConfirm, onboardingInstall } from "./lib/slice";
import { useCountries } from "./lib/use_countries";
import { useOnboarding, onboardingChanged } from "./lib/use_onboarding";
import { companyChanged } from "./lib/use_company_pack";
import type { OnboardingErrors } from "./lib/schemas";

const OTHER = "other";
type LanguageKey = `sales.languages.${keyof Translation["sales"]["languages"] &
    string}`;

/** The first start of a company: country, what the pack installs, data. */
export default function Onboarding() {
    const status = useOnboarding();
    if (status?.state === "confirm") return <ConfirmCountry />;
    return <ChooseCountry />;
}

function Frame({ children }: { children: React.ReactNode }) {
    const { t } = useTranslation();
    return (
        <Card className="max-w-lg mx-auto">
            <CardHeader>
                <CardTitle>{t("onboarding.title")}</CardTitle>
            </CardHeader>
            <CardContent className="space-y-4">{children}</CardContent>
        </Card>
    );
}

/** An existing company whose country the migration derived. */
function ConfirmCountry() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const status = useOnboarding();
    const countries = useCountries();
    const code = status?.country ?? "";
    const known = countries?.countries.find((c) => c.country === code);
    const confirm = async () => {
        const result = await dispatch(onboardingConfirm({})).unwrap();
        handleApiResult(result, {
            onSuccess: () => {
                onboardingChanged();
                companyChanged();
                navigate("/vezerlopult");
            },
        });
    };
    return (
        <Frame>
            <h2 className="font-medium">{t("onboarding.confirm_title")}</h2>
            <p data-testid="confirm-text">
                {t("onboarding.confirm_text", {
                    country: countryName(code, known?.name ?? code),
                })}
            </p>
            <Button type="button" onClick={() => void confirm()}>
                {t("onboarding.confirm_button")}
            </Button>
            <p className="text-sm text-muted-foreground">
                {t("onboarding.confirm_wrong")}{" "}
                <Link className="underline" to="/felhasznalo/beallitasok">
                    {t("onboarding.own_data")}
                </Link>
            </p>
        </Frame>
    );
}

/** A new company: the three steps, sent in one request at the end. */
function ChooseCountry() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const countries = useCountries();
    const [step, setStep] = React.useState<1 | 2 | 3>(1);
    const [country, setCountry] = React.useState("");
    const [language, setLanguage] = React.useState("");
    const [ownerProfileType, setOwnerProfileType] = React.useState("legal");
    const [name, setName] = React.useState("");
    const [contactName, setContactName] = React.useState("");
    const [email, setEmail] = React.useState("");
    const [vatNumber, setVatNumber] = React.useState("");
    const [registrationNumber, setRegistrationNumber] = React.useState("");
    const [iban, setIban] = React.useState("");
    const [address, setAddress] =
        React.useState<AddressValue>(defaultAddress());
    const [errors, setErrors] = React.useState<OnboardingErrors | null>(null);
    const [busy, setBusy] = React.useState(false);

    const chosen = countries?.countries.find((c) => c.country === country);
    const setup = chosen?.selectable ? chosen.setup : null;
    const label = (code: string, serverName: string) =>
        countryName(code, serverName);

    const reset = () => {
        setStep(1);
        setCountry("");
        setLanguage("");
        setName("");
        setContactName("");
        setEmail("");
        setVatNumber("");
        setIban("");
        setAddress(defaultAddress());
        setErrors(null);
    };

    const chooseCountry = (code: string) => {
        setCountry(code);
        setErrors(null);
        const next = countries?.countries.find((c) => c.country === code);
        setLanguage(next?.setup?.languages[0] ?? "");
        setAddress({ ...defaultAddress(), country_code: code });
    };

    const profileErrors = errors?.owner_profile ?? null;
    const setAddressError = <T extends keyof AddressErrors>(
        value: string | null,
        field: T,
    ) =>
        setErrors((prev) =>
            prev?.owner_profile
                ? {
                      ...prev,
                      owner_profile: {
                          ...prev.owner_profile,
                          billing_address: {
                              ...prev.owner_profile.billing_address,
                              [field]: value,
                          },
                      },
                  }
                : prev,
        );

    const install = async (e: React.SubmitEvent) => {
        e.preventDefault();
        setErrors(null);
        setBusy(true);
        try {
            const result = await dispatch(
                onboardingInstall({
                    input: {
                        country,
                        language,
                        iban,
                        name,
                        contactName,
                        email,
                        vatNumber,
                        registrationNumber,
                        ownerProfileType,
                        billingAddress: address,
                    },
                }),
            ).unwrap();
            handleApiResult(result, {
                onSuccess: () => {
                    toast.add({ type: "success", title: t("onboarding.done") });
                    onboardingChanged();
                    companyChanged();
                    navigate("/vezerlopult");
                },
                onFieldErrors: (fields) => {
                    setErrors(fields);
                    if (fields.country) setStep(1);
                },
            });
        } finally {
            setBusy(false);
        }
    };

    return (
        <Frame>
            <p>{t("onboarding.intro")}</p>
            <FieldDescription>{t("onboarding.nothing_saved")}</FieldDescription>
            {step === 1 ? (
                <FieldSet>
                    <h2 className="font-medium">
                        {t("onboarding.step_country")}
                    </h2>
                    <Field data-invalid={typeof errors?.country === "string"}>
                        <FieldLabel htmlFor="onboarding_country">
                            {t("onboarding.country")}
                        </FieldLabel>
                        <Select value={country} onValueChange={chooseCountry}>
                            <SelectTrigger
                                id="onboarding_country"
                                className="w-full"
                            >
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {(countries?.countries ?? []).map((c) => (
                                    <SelectItem
                                        key={c.country}
                                        value={c.country}
                                    >
                                        {label(c.country, c.name)}
                                        {c.selectable
                                            ? ""
                                            : ` (${t("onboarding.not_complete")})`}
                                    </SelectItem>
                                ))}
                                <SelectItem value={OTHER}>
                                    {t("onboarding.other_country")}
                                </SelectItem>
                            </SelectContent>
                        </Select>
                        <FieldErrorV2 error={errors?.country} />
                    </Field>
                    {country !== "" && setup === null ? (
                        <FieldDescription data-testid="no-country-pack">
                            {t("countries.no_pack", {
                                country:
                                    country === OTHER
                                        ? t("onboarding.other_country")
                                        : label(
                                              country,
                                              chosen?.name ?? country,
                                          ),
                            })}{" "}
                            <a
                                href={countries?.how_to_add_a_country}
                                target="_blank"
                                rel="noreferrer"
                                className="underline"
                            >
                                {t("countries.how_to_add")}
                            </a>
                        </FieldDescription>
                    ) : null}
                    <Button
                        type="button"
                        disabled={!setup}
                        onClick={() => setStep(2)}
                    >
                        {t("onboarding.next")}
                    </Button>
                </FieldSet>
            ) : null}
            {step === 2 && setup ? (
                <FieldSet>
                    <h2 className="font-medium">
                        {t("onboarding.step_install")}
                    </h2>
                    <ul className="list-disc pl-5" data-testid="installs">
                        <li>
                            {setup.chart_template === "be_mar"
                                ? t("onboarding.installs_chart", {
                                      name: t("onboarding.chart_be_mar"),
                                  })
                                : t("onboarding.installs_no_chart")}
                        </li>
                        <li>{t("onboarding.installs_rates")}</li>
                        <li>{t("onboarding.installs_journals")}</li>
                        <li>
                            {t("onboarding.installs_currency", {
                                currency: setup.currency,
                            })}
                        </li>
                    </ul>
                    {setup.languages.length > 1 ? (
                        <Field
                            data-invalid={typeof errors?.language === "string"}
                        >
                            <FieldLabel htmlFor="onboarding_language">
                                {t("onboarding.language")}
                            </FieldLabel>
                            <Select
                                value={language}
                                onValueChange={setLanguage}
                            >
                                <SelectTrigger
                                    id="onboarding_language"
                                    className="w-full"
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {setup.languages.map((l) => (
                                        <SelectItem key={l} value={l}>
                                            {t(
                                                `sales.languages.${l}` as LanguageKey,
                                            )}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                            <FieldErrorV2 error={errors?.language} />
                        </Field>
                    ) : null}
                    <div className="flex gap-2">
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => setStep(1)}
                        >
                            {t("common.back")}
                        </Button>
                        <Button type="button" onClick={() => setStep(3)}>
                            {t("onboarding.next")}
                        </Button>
                    </div>
                </FieldSet>
            ) : null}
            {step === 3 && setup ? (
                <form onSubmit={install} autoComplete="off">
                    <FieldSet>
                        <h2 className="font-medium">
                            {t("onboarding.step_company")}
                        </h2>
                        <FieldGroup>
                            <Field>
                                <FieldLabel htmlFor="onboarding_type">
                                    {t("common.type")}
                                </FieldLabel>
                                <Select
                                    value={ownerProfileType}
                                    onValueChange={setOwnerProfileType}
                                >
                                    <SelectTrigger
                                        id="onboarding_type"
                                        className="w-full"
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
                            </Field>
                            <Field
                                data-invalid={
                                    typeof profileErrors?.name === "string"
                                }
                            >
                                <FieldLabel htmlFor="onboarding_name">
                                    {ownerProfileType === "legal"
                                        ? t("settings.legal_person_name")
                                        : t("common.name")}
                                </FieldLabel>
                                <Input
                                    id="onboarding_name"
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                />
                                <FieldErrorV2 error={profileErrors?.name} />
                            </Field>
                            {ownerProfileType === "legal" ? (
                                <Field
                                    data-invalid={
                                        typeof profileErrors?.contact_name ===
                                        "string"
                                    }
                                >
                                    <FieldLabel htmlFor="onboarding_contact">
                                        {t("onboarding.contact_name")}
                                    </FieldLabel>
                                    <Input
                                        id="onboarding_contact"
                                        value={contactName}
                                        onChange={(e) =>
                                            setContactName(e.target.value)
                                        }
                                    />
                                    <FieldErrorV2
                                        error={profileErrors?.contact_name}
                                    />
                                </Field>
                            ) : null}
                            <Field
                                data-invalid={
                                    typeof profileErrors?.email === "string"
                                }
                            >
                                <FieldLabel htmlFor="onboarding_email">
                                    {t("common.email")}
                                </FieldLabel>
                                <Input
                                    id="onboarding_email"
                                    type="email"
                                    value={email}
                                    onChange={(e) => setEmail(e.target.value)}
                                />
                                <FieldErrorV2 error={profileErrors?.email} />
                            </Field>
                            {setup.identifiers.includes("vat_number") ? (
                                <Field
                                    data-invalid={
                                        typeof profileErrors?.vat_number ===
                                        "string"
                                    }
                                >
                                    <FieldLabel htmlFor="onboarding_vat">
                                        {t("onboarding.vat_number")}
                                    </FieldLabel>
                                    <Input
                                        id="onboarding_vat"
                                        value={vatNumber}
                                        onChange={(e) =>
                                            setVatNumber(e.target.value)
                                        }
                                    />
                                    <FieldErrorV2
                                        error={profileErrors?.vat_number}
                                    />
                                </Field>
                            ) : null}
                            {setup.identifiers.includes(
                                "registration_number",
                            ) ? (
                                <Field
                                    data-invalid={
                                        typeof profileErrors?.registration_number ===
                                        "string"
                                    }
                                >
                                    <FieldLabel htmlFor="onboarding_registration">
                                        {t("common.registration_number")}
                                    </FieldLabel>
                                    <Input
                                        id="onboarding_registration"
                                        maxLength={30}
                                        value={registrationNumber}
                                        onChange={(e) =>
                                            setRegistrationNumber(
                                                e.target.value,
                                            )
                                        }
                                    />
                                    <FieldErrorV2
                                        error={
                                            profileErrors?.registration_number
                                        }
                                    />
                                </Field>
                            ) : null}
                            <Address
                                value={address}
                                onChange={(next) =>
                                    setAddress(
                                        (next ?? address) as AddressValue,
                                    )
                                }
                                errors={profileErrors?.billing_address}
                                setErrors={setAddressError}
                                company
                            />
                            {setup.identifiers.includes("iban") ? (
                                <Field
                                    data-invalid={
                                        typeof errors?.iban === "string"
                                    }
                                >
                                    <FieldLabel htmlFor="onboarding_iban">
                                        {t("onboarding.iban")}
                                    </FieldLabel>
                                    <Input
                                        id="onboarding_iban"
                                        value={iban}
                                        onChange={(e) =>
                                            setIban(e.target.value)
                                        }
                                    />
                                    <FieldErrorV2 error={errors?.iban} />
                                </Field>
                            ) : null}
                        </FieldGroup>
                        <div className="flex gap-2">
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => setStep(2)}
                            >
                                {t("common.back")}
                            </Button>
                            <Button type="submit" disabled={busy}>
                                {busy
                                    ? t("onboarding.installing")
                                    : t("onboarding.install")}
                            </Button>
                        </div>
                    </FieldSet>
                </form>
            ) : null}
            {step > 1 ? (
                <Button type="button" variant="ghost" onClick={reset}>
                    {t("common.cancel")}
                </Button>
            ) : null}
        </Frame>
    );
}
