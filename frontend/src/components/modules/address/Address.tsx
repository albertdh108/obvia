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
import { HUNGARY } from "@/components/modules/address/lib/utils";
import { rememberCountry } from "@/lib/defaults";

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

export default function Address({
    value,
    onChange,
    errors = defaultAddressErrors,
    setErrors,
    disabled = false,
    label,
}: AddressProps) {
    const { t } = useTranslation();
    const legend = label ?? t("address.address");
    const id_prefix = useId();
    const dispatch = useAppDispatch();
    const [countryList, setCountryList] = React.useState<SelectOptionList>([]);
    const [listError, setListError] = React.useState<string | null>(null);
    const listController = React.useRef<AbortController | null>(null);
    const setField = <K extends keyof Address>(field: K, newValue: string) => {
        if (value !== null && typeof value !== "undefined") {
            onChange({
                ...value,
                [field]: newValue,
            });
        }
    };
    // Fields that only Hungarian addresses use; cleared for other countries.
    const changeCountry = (countryCode: string) => {
        if (value === null || typeof value === "undefined") {
            return;
        }
        rememberCountry(countryCode);
        onChange({
            ...value,
            country_code: countryCode,
            ...(countryCode === HUNGARY
                ? {}
                : {
                      type: "full_address",
                      mailbox: "",
                      topographic_number: "",
                      type_of_public_space: "",
                      building: "",
                      stairway: "",
                      floor: "",
                  }),
        });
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

    const international = value?.country_code !== HUNGARY;

    const loadSettlement = () => {
        // The settlement list holds Hungarian postal codes only.
        if (international) return;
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

    return (
        <>
            {value !== null && typeof value !== "undefined" ? (
                <FieldSet>
                    <FieldLegend>{legend}</FieldLegend>
                    <FieldGroup>
                        {!international ? (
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
                                        <SelectItem value="full_address">
                                            {t("address.full_address")}
                                        </SelectItem>
                                        <SelectItem value="topographic_number">
                                            {t("address.land_registry_number")}
                                        </SelectItem>
                                        <SelectItem value="mailbox">
                                            {t("address.po_box")}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                                <FieldErrorV2 error={errors?.type} />
                            </Field>
                        ) : null}

                        <Field
                            data-invalid={
                                typeof (errors?.country_code ?? listError) ===
                                "string"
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
                                            typeof (
                                                errors?.country_code ??
                                                listError
                                            ) === "string"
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
                            <FieldErrorV2
                                error={errors?.country_code ?? listError}
                            />
                            {typeof (errors?.country_code ?? listError) ===
                            "string" ? (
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

                        <Field
                            data-invalid={
                                typeof errors?.postal_code === "string"
                            }
                        >
                            <FieldLabel htmlFor={`${id_prefix}_postal_code`}>
                                {t("address.postal_code")}
                            </FieldLabel>
                            <Input
                                id={`${id_prefix}_postal_code`}
                                type="text"
                                placeholder="1132"
                                value={value.postal_code}
                                onChange={(e) => {
                                    setError(null, "postal_code");
                                    setField("postal_code", e.target.value);
                                }}
                                onBlur={() => {
                                    loadSettlement();
                                }}
                                aria-invalid={
                                    typeof errors?.postal_code === "string"
                                }
                                disabled={disabled}
                            />
                            <FieldErrorV2 error={errors?.postal_code} />
                        </Field>

                        <Field
                            data-invalid={
                                typeof errors?.settlement === "string"
                            }
                        >
                            <FieldLabel htmlFor={`${id_prefix}_settlement`}>
                                {t("address.city")}
                            </FieldLabel>
                            <Input
                                id={`${id_prefix}_settlement`}
                                type="text"
                                placeholder={t("address.example_city")}
                                value={value.settlement}
                                onChange={(e) => {
                                    setError(null, "settlement");
                                    setField("settlement", e.target.value);
                                }}
                                aria-invalid={
                                    typeof errors?.settlement === "string"
                                }
                                disabled={disabled}
                            />
                            <FieldErrorV2 error={errors?.settlement} />
                        </Field>

                        {value.type === "mailbox" ? (
                            <Field
                                data-invalid={
                                    typeof errors?.mailbox === "string"
                                }
                            >
                                <FieldLabel htmlFor={`${id_prefix}_mailbox`}>
                                    {t("address.po_box")}
                                </FieldLabel>
                                <Input
                                    id={`${id_prefix}_mailbox`}
                                    type="text"
                                    placeholder="123"
                                    value={value.mailbox ?? ""}
                                    onChange={(e) => {
                                        setError(null, "mailbox");
                                        setField("mailbox", e.target.value);
                                    }}
                                    aria-invalid={
                                        typeof errors?.mailbox === "string"
                                    }
                                    disabled={disabled}
                                />
                                <FieldErrorV2 error={errors?.mailbox} />
                            </Field>
                        ) : null}

                        {value.type === "topographic_number" ? (
                            <Field
                                data-invalid={
                                    typeof errors?.topographic_number ===
                                    "string"
                                }
                            >
                                <FieldLabel
                                    htmlFor={`${id_prefix}_topographic_number`}
                                >
                                    {t("address.land_registry_number")}
                                </FieldLabel>
                                <Input
                                    id={`${id_prefix}_topographic_number`}
                                    type="text"
                                    placeholder="123/A"
                                    value={value.topographic_number ?? ""}
                                    onChange={(e) => {
                                        setError(null, "topographic_number");
                                        setField(
                                            "topographic_number",
                                            e.target.value,
                                        );
                                    }}
                                    aria-invalid={
                                        typeof errors?.topographic_number ===
                                        "string"
                                    }
                                    disabled={disabled}
                                />
                                <FieldErrorV2
                                    error={errors?.topographic_number}
                                />
                            </Field>
                        ) : null}

                        {value.type === "full_address" ? (
                            <>
                                <Field
                                    data-invalid={
                                        typeof errors?.name_of_public_space ===
                                        "string"
                                    }
                                >
                                    <FieldLabel
                                        htmlFor={`${id_prefix}_name_of_public_space`}
                                    >
                                        {international
                                            ? t("address.street")
                                            : t("address.street_name")}
                                    </FieldLabel>
                                    <Input
                                        id={`${id_prefix}_name_of_public_space`}
                                        type="text"
                                        placeholder={
                                            international
                                                ? t(
                                                      "address.example_full_street",
                                                  )
                                                : t("address.example_street")
                                        }
                                        value={value.name_of_public_space ?? ""}
                                        onChange={(e) => {
                                            setError(
                                                null,
                                                "name_of_public_space",
                                            );
                                            setField(
                                                "name_of_public_space",
                                                e.target.value,
                                            );
                                        }}
                                        aria-invalid={
                                            typeof errors?.name_of_public_space ===
                                            "string"
                                        }
                                        disabled={disabled}
                                    />
                                    <FieldErrorV2
                                        error={errors?.name_of_public_space}
                                    />
                                </Field>

                                {!international ? (
                                    <Field
                                        data-invalid={
                                            typeof errors?.type_of_public_space ===
                                            "string"
                                        }
                                    >
                                        <FieldLabel
                                            htmlFor={`${id_prefix}_type_of_public_space`}
                                        >
                                            {t("address.street_name")}
                                        </FieldLabel>
                                        <Input
                                            id={`${id_prefix}_type_of_public_space`}
                                            type="text"
                                            placeholder={t(
                                                "address.example_street_type",
                                            )}
                                            value={
                                                value.type_of_public_space ?? ""
                                            }
                                            onChange={(e) => {
                                                setError(
                                                    null,
                                                    "type_of_public_space",
                                                );
                                                setField(
                                                    "type_of_public_space",
                                                    e.target.value,
                                                );
                                            }}
                                            aria-invalid={
                                                typeof errors?.type_of_public_space ===
                                                "string"
                                            }
                                            disabled={disabled}
                                        />
                                        <FieldErrorV2
                                            error={errors?.type_of_public_space}
                                        />
                                    </Field>
                                ) : null}

                                <Field
                                    data-invalid={
                                        typeof errors?.house_number === "string"
                                    }
                                >
                                    <FieldLabel
                                        htmlFor={`${id_prefix}_house_number`}
                                    >
                                        {t("address.house_number")}
                                    </FieldLabel>
                                    <Input
                                        id={`${id_prefix}_house_number`}
                                        type="text"
                                        placeholder="1234"
                                        value={value.house_number ?? ""}
                                        onChange={(e) => {
                                            setError(null, "house_number");
                                            setField(
                                                "house_number",
                                                e.target.value,
                                            );
                                        }}
                                        aria-invalid={
                                            typeof errors?.house_number ===
                                            "string"
                                        }
                                        disabled={disabled}
                                    />
                                    <FieldErrorV2
                                        error={errors?.house_number}
                                    />
                                </Field>

                                {!international ? (
                                    <Field
                                        data-invalid={
                                            typeof errors?.building === "string"
                                        }
                                    >
                                        <FieldLabel
                                            htmlFor={`${id_prefix}_building`}
                                        >
                                            {t("address.building")}
                                        </FieldLabel>
                                        <Input
                                            id={`${id_prefix}_building`}
                                            type="text"
                                            placeholder="A"
                                            value={value.building ?? ""}
                                            onChange={(e) => {
                                                setError(null, "building");
                                                setField(
                                                    "building",
                                                    e.target.value,
                                                );
                                            }}
                                            aria-invalid={
                                                typeof errors?.building ===
                                                "string"
                                            }
                                            disabled={disabled}
                                        />
                                        <FieldErrorV2
                                            error={errors?.building}
                                        />
                                    </Field>
                                ) : null}

                                {!international ? (
                                    <Field
                                        data-invalid={
                                            typeof errors?.stairway === "string"
                                        }
                                    >
                                        <FieldLabel
                                            htmlFor={`${id_prefix}_stairway`}
                                        >
                                            {t("address.stairway")}
                                        </FieldLabel>
                                        <Input
                                            id={`${id_prefix}_stairway`}
                                            type="text"
                                            placeholder="1"
                                            value={value.stairway ?? ""}
                                            onChange={(e) => {
                                                setError(null, "stairway");
                                                setField(
                                                    "stairway",
                                                    e.target.value,
                                                );
                                            }}
                                            aria-invalid={
                                                typeof errors?.stairway ===
                                                "string"
                                            }
                                            disabled={disabled}
                                        />
                                        <FieldErrorV2
                                            error={errors?.stairway}
                                        />
                                    </Field>
                                ) : null}

                                {!international ? (
                                    <Field
                                        data-invalid={
                                            typeof errors?.floor === "string"
                                        }
                                    >
                                        <FieldLabel
                                            htmlFor={`${id_prefix}_floor`}
                                        >
                                            {t("address.floor")}
                                        </FieldLabel>
                                        <Input
                                            id={`${id_prefix}_floor`}
                                            type="text"
                                            placeholder="2"
                                            value={value.floor ?? ""}
                                            onChange={(e) => {
                                                setError(null, "floor");
                                                setField(
                                                    "floor",
                                                    e.target.value,
                                                );
                                            }}
                                            aria-invalid={
                                                typeof errors?.floor ===
                                                "string"
                                            }
                                            disabled={disabled}
                                        />
                                        <FieldErrorV2 error={errors?.floor} />
                                    </Field>
                                ) : null}

                                <Field
                                    data-invalid={
                                        typeof errors?.door === "string"
                                    }
                                >
                                    <FieldLabel htmlFor={`${id_prefix}_door`}>
                                        {international
                                            ? t("address.box")
                                            : t("address.door")}
                                    </FieldLabel>
                                    <Input
                                        id={`${id_prefix}_door`}
                                        type="text"
                                        placeholder="3"
                                        value={value.door ?? ""}
                                        onChange={(e) => {
                                            setError(null, "door");
                                            setField("door", e.target.value);
                                        }}
                                        aria-invalid={
                                            typeof errors?.door === "string"
                                        }
                                        disabled={disabled}
                                    />
                                    <FieldErrorV2 error={errors?.door} />
                                </Field>
                            </>
                        ) : null}
                    </FieldGroup>
                </FieldSet>
            ) : null}
        </>
    );
}
