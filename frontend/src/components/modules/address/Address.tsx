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

import {
    Field,
    FieldDescription,
    FieldGroup,
    FieldLabel,
    FieldLegend,
    FieldSet,
} from "@/components/ui/field";
import { Input, FieldErrorV2, Button } from "@/components/ui";
import {
    type Address,
    type AddressErrors,
} from "@/components/modules/address/lib/interface";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@/components/ui/select.tsx";
import {
    Combobox,
    ComboboxContent,
    ComboboxEmpty,
    ComboboxInput,
    ComboboxItem,
    ComboboxList,
} from "@/components/ui/combobox";
import { useCallback, useEffect, useId, useMemo } from "react";
import { useAppDispatch } from "@/store/hooks";
import { select_list } from "@/components/modules/address/lib/slice";
import React from "react";
import type { SelectOptionList } from "@/lib/interface";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { toast } from "@/components/ui/toast-lib";
import { RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { countryName } from "@/i18n/names";
import type { Translation } from "@/i18n/locales/hu";
import {
    addressFormatForForm,
    reloadCountries,
    selectableForCompany,
    useCountriesState,
} from "@/components/modules/countries/lib/use_countries";
import type { AddressField } from "@/components/modules/countries/lib/schemas";

interface AddressProps {
    value: Address | null | undefined;
    onChange: (next: Address) => void;
    errors?: AddressErrors | undefined;
    setErrors?: <T extends keyof AddressErrors>(
        value: string | null,
        field: T,
    ) => void;
    disabled?: boolean;
    label?: string;
    /**
     * The company's own address: a country without a pack cannot be chosen
     * (the owner sees how to add one).
     */
    company?: boolean;
}

const defaultAddressErrors = {
    id: null,
    type: null,
    country_code: null,
    postal_code: null,
    settlement: null,
    mailbox: null,
    topographic_number: null,
    name_of_public_space: null,
    type_of_public_space: null,
    house_number: null,
    building: null,
    stairway: null,
    floor: null,
    door: null,
};

/** The address columns a format can hold; the others stay as they are. */
type FieldName = Exclude<keyof AddressErrors, "id" | "type" | "country_code">;
const FIELD_NAMES: FieldName[] = [
    "postal_code",
    "settlement",
    "mailbox",
    "topographic_number",
    "name_of_public_space",
    "type_of_public_space",
    "house_number",
    "building",
    "stairway",
    "floor",
    "door",
];
function isFieldName(name: string): name is FieldName {
    return (FIELD_NAMES as string[]).includes(name);
}

/** Label and example keys come from the server, all under `address.`. */
type AddressKey = `address.${keyof Translation["address"] & string}`;

const TYPE_LABELS: Record<string, AddressKey> = {
    full_address: "address.full_address",
    topographic_number: "address.land_registry_number",
    mailbox: "address.po_box",
};

function applies(field: AddressField, type: string): boolean {
    return (
        !field.types || field.types.length === 0 || field.types.includes(type)
    );
}

/**
 * An address in the format of its country (`GET /api/countries`): the
 * fields, their order and labels, the address types and the postal code
 * lookup come from the country's pack, or the international format.
 */
export default function Address({
    value,
    onChange,
    errors = defaultAddressErrors,
    setErrors,
    disabled = false,
    label,
    company = false,
}: AddressProps) {
    const { t } = useTranslation();
    const legend = label ?? t("address.address");
    const id_prefix = useId();
    const dispatch = useAppDispatch();
    const { data: countries, failed: formatsFailed } = useCountriesState();
    const [countryList, setCountryList] = React.useState<SelectOptionList>([]);
    const [listError, setListError] = React.useState<string | null>(null);
    const [refused, setRefused] = React.useState<string | null>(null);
    const listController = React.useRef<AbortController | null>(null);
    // Until the formats of the packs are loaded (or when that failed): the
    // built-in international format.
    const format = addressFormatForForm(countries, value?.country_code);
    const setField = <K extends keyof Address>(field: K, newValue: string) => {
        if (value !== null && typeof value !== "undefined") {
            onChange({
                ...value,
                [field]: newValue,
            });
        }
    };
    // The new country's format decides the type and the fields: a type it
    // lacks becomes its first type, fields it lacks are cleared. While the
    // formats are unknown that is the built-in international format: the
    // type becomes full_address and the Hungarian-only fields are cleared.
    const changeCountry = (countryCode: string) => {
        if (value === null || typeof value === "undefined") {
            return;
        }
        if (company && !selectableForCompany(countries, countryCode)) {
            setRefused(countryCode);
            return;
        }
        setRefused(null);
        const next = addressFormatForForm(countries, countryCode);
        const type = next.types.includes(value.type)
            ? value.type
            : (next.types[0] ?? "full_address");
        const kept = new Set(
            next.fields.filter((f) => applies(f, type)).map((f) => f.field),
        );
        const cleared = Object.fromEntries(
            FIELD_NAMES.filter((name) => !kept.has(name)).map((name) => [
                name,
                "",
            ]),
        );
        onChange({ ...value, ...cleared, country_code: countryCode, type });
    };
    const setError = useCallback(
        <T extends keyof AddressErrors>(value: string | null, field: T) => {
            if (setErrors) {
                setErrors(value, field);
            }
        },
        [setErrors],
    );

    const loadLists = useCallback(async () => {
        listController.current?.abort();
        const controller = new AbortController();
        listController.current = controller;
        return dispatch(
            select_list({ list: "countries" }, { signal: controller.signal }),
        )
            .unwrap()
            .then((result) => {
                if (controller.signal.aborted) return;
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setCountryList(data);
                        setListError(null);
                    },
                    onError: setListError,
                });
            })
            .catch(() => {
                if (controller.signal.aborted) return;
                const message = t("address.countries_failed");
                setListError(message);
                toast.add({
                    type: "error",
                    title: t("common.error_title"),
                    description: message,
                });
            });
    }, [dispatch, t]);

    useEffect(() => {
        void loadLists();
        return () => listController.current?.abort();
    }, [loadLists]);

    const countryTitleByCode = useMemo(
        () =>
            new Map(
                countryList.map((c) => [
                    c.value,
                    countryName(c.value, c.title),
                ]),
            ),
        // t changes with the language, and with it the country names.
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [countryList, t],
    );

    const countryCodes = useMemo(
        () => countryList.map((c) => c.value),
        [countryList],
    );

    const getCountryTitle = useCallback(
        (code: string) => countryTitleByCode.get(code) ?? "",
        [countryTitleByCode],
    );

    const loadSettlement = () => {
        if (!format.postal_code_lookup) return;
        if (value?.settlement.trim().length !== 0) return;
        if (value?.postal_code.trim().length < 4) return;

        return dispatch(
            select_list({
                list: "settlements",
                param: value?.postal_code.trim(),
            }),
        )
            .unwrap()
            .then((result) => {
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (data.length === 1) {
                            setField("settlement", data[0].value);
                        }
                    },
                });
            });
    };

    const countryError = errors?.country_code ?? listError;
    const fields = value
        ? format.fields.filter(
              (f) => isFieldName(f.field) && applies(f, value.type),
          )
        : [];
    // The type can be chosen when the format has several, and corrected when
    // a saved address has a type its format lacks.
    const typeShown =
        value !== null &&
        typeof value !== "undefined" &&
        (format.types.length > 1 || !format.types.includes(value.type));

    return (
        <>
            {value !== null && typeof value !== "undefined" ? (
                <FieldSet>
                    <FieldLegend>{legend}</FieldLegend>
                    <FieldGroup>
                        {typeShown ? (
                            <Field
                                data-invalid={typeof errors?.type === "string"}
                            >
                                <FieldLabel htmlFor={`${id_prefix}_type`}>
                                    {t("common.type")}
                                </FieldLabel>
                                <Select
                                    value={value.type}
                                    onValueChange={(val) => {
                                        setError(null, "type");
                                        setField("type", val);
                                    }}
                                    disabled={disabled}
                                >
                                    <SelectTrigger
                                        id={`${id_prefix}_type`}
                                        className={"w-full"}
                                        aria-invalid={
                                            typeof errors?.type === "string"
                                        }
                                    >
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {format.types.map((type) => (
                                            <SelectItem key={type} value={type}>
                                                {TYPE_LABELS[type]
                                                    ? t(TYPE_LABELS[type])
                                                    : type}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <FieldErrorV2 error={errors?.type} />
                            </Field>
                        ) : null}

                        <Field
                            data-invalid={
                                typeof countryError === "string" ||
                                refused !== null
                            }
                        >
                            <FieldLabel htmlFor={`${id_prefix}_country_code`}>
                                {t("common.country")}
                            </FieldLabel>
                            {/*
                                NOTE: it is necessary to render this select after the list is loaded
                                because otherwise onValueChange will be triggered with an empty string
                                and so the field will be empty when data loaded for update
                            */}
                            {countryList.length > 0 && (
                                <Combobox
                                    value={value.country_code}
                                    disabled={disabled}
                                    onValueChange={(val) => {
                                        setError(null, "country_code");
                                        changeCountry(val ?? "");
                                    }}
                                    items={countryCodes}
                                    itemToStringLabel={getCountryTitle}
                                >
                                    <ComboboxInput
                                        id={`${id_prefix}_country_code`}
                                        placeholder={t("common.choose_country")}
                                        aria-invalid={
                                            typeof countryError === "string"
                                        }
                                    />
                                    <ComboboxContent>
                                        <ComboboxEmpty>
                                            {t("common.no_results")}
                                        </ComboboxEmpty>
                                        <ComboboxList>
                                            {(code: string) => (
                                                <ComboboxItem
                                                    key={code}
                                                    value={code}
                                                >
                                                    {getCountryTitle(code)}
                                                </ComboboxItem>
                                            )}
                                        </ComboboxList>
                                    </ComboboxContent>
                                </Combobox>
                            )}
                            {refused !== null ? (
                                <FieldDescription data-testid="no-country-pack">
                                    {t("countries.no_pack", {
                                        country:
                                            getCountryTitle(refused) || refused,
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
                            <FieldErrorV2 error={countryError} />
                            {typeShown ? null : (
                                <FieldErrorV2 error={errors?.type} />
                            )}
                            {formatsFailed ? (
                                <FieldDescription data-testid="formats-failed">
                                    {t("address.formats_failed")}{" "}
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        className="w-fit"
                                        onClick={reloadCountries}
                                    >
                                        <RefreshCw />
                                        {t("address.reload_list")}
                                    </Button>
                                </FieldDescription>
                            ) : null}
                            {typeof countryError === "string" ? (
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    className="w-fit"
                                    onClick={loadLists}
                                >
                                    <RefreshCw />
                                    {t("address.reload_list")}
                                </Button>
                            ) : null}
                        </Field>

                        {fields.map((field) => {
                            const name = field.field as FieldName;
                            const id = `${id_prefix}_${name}`;
                            const invalid = typeof errors?.[name] === "string";
                            const placeholder =
                                field.placeholder ??
                                (field.placeholder_key
                                    ? t(field.placeholder_key as AddressKey)
                                    : undefined);
                            return (
                                <Field key={name} data-invalid={invalid}>
                                    <FieldLabel htmlFor={id}>
                                        {t(field.label as AddressKey)}
                                    </FieldLabel>
                                    <Input
                                        id={id}
                                        type="text"
                                        placeholder={placeholder}
                                        value={String(value[name] ?? "")}
                                        onChange={(e) => {
                                            setError(null, name);
                                            setField(name, e.target.value);
                                        }}
                                        onBlur={
                                            name === "postal_code"
                                                ? () => {
                                                      loadSettlement();
                                                  }
                                                : undefined
                                        }
                                        aria-invalid={invalid}
                                        disabled={disabled}
                                    />
                                    <FieldErrorV2
                                        error={
                                            errors?.[name] as
                                                string | null | undefined
                                        }
                                    />
                                </Field>
                            );
                        })}
                    </FieldGroup>
                </FieldSet>
            ) : null}
        </>
    );
}
