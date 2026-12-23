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
import type { taxFormSchema } from "./lib/schemas";
import { Button, FieldErrorV2, Input } from "@/components/ui";
import { useAppDispatch } from "@/store/hooks.ts";
import {
    create,
    get,
    select_list,
    update,
} from "@/components/modules/taxes/lib/slice.ts";
import {
    Select,
    SelectContent,
    SelectGroup,
    SelectItem,
    SelectLabel,
    SelectSeparator,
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
import { useNavigate } from "react-router";
import { useParams } from "react-router";
import { ConditionalCard } from "@/components/ui/card.tsx";
import type { SelectOptionList } from "@/lib/interface.ts";
import type { Tax, TaxError } from "./lib/interface";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { toast } from "@/components/ui/toast-lib";
import {
    Field,
    FieldGroup,
    FieldLabel,
    FieldDescription,
    FieldLegend,
    FieldSet,
} from "@/components/ui/field";
import { useTranslation } from "react-i18next";
import { countryName } from "@/i18n/names";
import { preferredCountry, rememberCountry } from "@/lib/defaults";
import {
    taxCategoriesFor,
    useCountries,
} from "@/components/modules/countries/lib/use_countries";
import type { NationalTaxCategory } from "@/components/modules/countries/lib/schemas";
import type { Translation } from "@/i18n/locales/hu";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { legalMentions } from "@/components/modules/countries/lib/slice";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";
import { today } from "@/components/modules/accounting_shared/format";

/** Option value for "use the VAT account from the invoicing settings". */
const DEFAULT_OPTION = "default";

interface EditProps {
    showCard?: boolean;
    createOnly?: boolean;
    onSuccess?: (tax: Tax) => void;
    onCancel?: () => void;
}

type TaxFormState = z.infer<typeof taxFormSchema>;

type CategoryKey =
    `taxes.categories.${keyof Translation["taxes"]["categories"] & string}`;
type GroupKey =
    `taxes.${Extract<keyof Translation["taxes"], `group_${string}`>}`;
// The order of the groups of national categories in the list.
const NATIONAL_GROUPS = [
    "taxable",
    "exempt",
    "out_of_scope",
    "free_of_charge",
] as const;
/**
 * The form moved to another country: a category that does not belong to the
 * country's system (its national categories, else the European ones) is
 * cleared.
 */
function inCountry(
    previous: TaxFormState,
    countryCode: string,
    national: NationalTaxCategory[] | null,
): TaxFormState {
    const fits =
        national === null
            ? EUROPEAN_CATEGORIES.includes(previous.tax_category)
            : previous.tax_category === "" ||
              national.some((c) => c.code === previous.tax_category);
    return {
        ...previous,
        country_code: countryCode,
        tax_category: fits ? previous.tax_category : "",
    };
}

// European VAT categories (EN 16931), for a country whose pack has no
// national categories of its own.
const EUROPEAN_CATEGORIES = ["S", "Z", "E", "AE", "K", "G", "O"];
const RATED_CATEGORIES = ["S", "Z"];
// The categories whose VAT return grid depends on the kind of supply:
// goods or services (K, AE), or the exemption (E: art. 44 or another).
const SUPPLY_KIND_CATEGORIES = ["K", "AE", "E"];
// E without a supply kind is the art. 44 exemption; shown as a choice.
const EXEMPT_44 = "exempt_44";
type SupplyKind =
    | "goods"
    | "services"
    | "triangular"
    | "immovable_works"
    | typeof EXEMPT_44
    | "exempt_other"
    | "margin";
// immovable_works: the co-contractor (art. 20 KB nr. 1, grid 45);
// margin: the margin scheme for second-hand goods (art. 58 par. 4 WBTW).
const SUPPLY_KINDS: Record<string, readonly SupplyKind[]> = {
    K: ["goods", "services", "triangular"],
    AE: ["goods", "services", "immovable_works"],
    E: [EXEMPT_44, "exempt_other", "margin"],
};

/** The key of a legal mention: its category, or category:supply. */
function mentionKey(category: string, supply?: string | null): string {
    return supply ? `${category}:${supply}` : category;
}

/** The supply kind as the API reads it: "" when the category has none. */
function supplyKindFor(category: string, supplyKind: string): string {
    if (!SUPPLY_KIND_CATEGORIES.includes(category) || supplyKind === EXEMPT_44)
        return "";
    return supplyKind;
}

/** The supply kind as the form shows it. */
function shownSupplyKind(category: string, supplyKind: string): string {
    return category === "E" && supplyKind === "" ? EXEMPT_44 : supplyKind;
}

export default function Edit({
    showCard = true,
    createOnly = false,
    onSuccess = undefined,
    onCancel = undefined,
}: EditProps) {
    const { t, i18n } = useTranslation();
    // The national categories of the pack (Hungary); otherwise the European.
    const countries = useCountries();
    // The legal mention per category of the form's country, valid today
    // (GET /api/countries/legal_mentions), by language.
    const [loadedMentions, setMentions] = React.useState<{
        country: string;
        byCategory: Record<string, Record<string, string>>;
    } | null>(null);
    const [form, setForm] = React.useState<TaxFormState>({
        rate: "",
        description: "",
        country_code: preferredCountry(),
        tax_category: "",
        is_rate_applicable: "",
        legal_text: "",
        reporting_code: "",
        is_default: false,
        status: "active",
        account_id: "",
        supply_kind: "",
    });

    // Outside Hungary the European categories decide whether a rate applies;
    // the country's legal mention is filled in when the field is empty.
    const language = (i18n.resolvedLanguage ?? i18n.language ?? "").slice(0, 2);
    // A category chosen before the mentions of its country arrived: its
    // mention is filled in when they arrive.
    const mentionAwaited = React.useRef<string | null>(null);
    const chooseCategory = (category: string) => {
        setForm((previous) => {
            if (taxCategoriesFor(countries, previous.country_code) !== null) {
                return { ...previous, tax_category: category };
            }
            const loaded = loadedMentions?.country === previous.country_code;
            mentionAwaited.current = loaded ? null : previous.country_code;
            const mentions = loaded ? loadedMentions.byCategory : {};
            const legalText = mentions[category]?.[language] ?? "";
            return {
                ...previous,
                tax_category: category,
                is_rate_applicable: RATED_CATEGORIES.includes(category)
                    ? "true"
                    : "false",
                legal_text: previous.legal_text || legalText,
            };
        });
    };

    // A supply kind with a mention of its own (co-contractor, margin
    // scheme): its mention replaces the category's while that one is
    // unchanged.
    const chooseSupplyKind = (supplyKind: string) => {
        setForm((previous) => {
            const mentions =
                loadedMentions?.country === previous.country_code
                    ? loadedMentions.byCategory
                    : {};
            const text = (key: string) => mentions[key]?.[language] ?? "";
            const category = previous.tax_category;
            const standard = [
                "",
                text(category),
                text(mentionKey(category, previous.supply_kind)),
            ];
            const wanted =
                text(mentionKey(category, supplyKind)) || text(category);
            return {
                ...previous,
                supply_kind: supplyKind,
                legal_text: standard.includes(previous.legal_text)
                    ? wanted
                    : previous.legal_text,
            };
        });
    };

    // Set once the user picks a country: the company's country then no
    // longer replaces it.
    const countryChosen = React.useRef(false);
    const changeCountry = (countryCode: string) => {
        countryChosen.current = true;
        setForm((previous) =>
            inCountry(
                previous,
                countryCode,
                taxCategoriesFor(countries, countryCode),
            ),
        );
    };
    const [countryList, setCountryList] = React.useState<SelectOptionList>([]);
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const [errors, setErrors] = React.useState<TaxError | null>(null);
    const accountOptions = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const params = useParams();
    const id = createOnly ? null : (params["id"] ?? null);

    function setFormField<Key extends keyof TaxFormState>(
        field: Key,
        value: TaxFormState[Key],
    ) {
        setForm((previous) => ({ ...previous, [field]: value }));
    }

    const evalIsRateApplicable = (value: string): boolean | null => {
        switch (value) {
            case "true":
                return true;
            case "false":
                return false;
            default:
                return null;
        }
    };

    const handleCreate = async () => {
        const result = await dispatch(
            create({
                input: {
                    ...form,
                    id,
                    is_rate_applicable: evalIsRateApplicable(
                        form.is_rate_applicable,
                    ),
                    account_id: form.account_id || null,
                    supply_kind: supplyKindFor(
                        form.tax_category,
                        form.supply_kind,
                    ),
                },
            }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                toast.add({
                    type: "success",
                    title: t("common.saved"),
                });
                if (
                    typeof onSuccess === "function" &&
                    typeof data !== "undefined"
                )
                    onSuccess(data);
                else navigate("/ado/lista");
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
        const result = await dispatch(
            update({
                input: {
                    ...form,
                    id,
                    is_rate_applicable: evalIsRateApplicable(
                        form.is_rate_applicable,
                    ),
                    account_id: form.account_id || null,
                    supply_kind: supplyKindFor(
                        form.tax_category,
                        form.supply_kind,
                    ),
                },
            }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({
                    type: "success",
                    title: t("common.saved"),
                });
                navigate("/ado/lista");
            },
            onFieldErrors: setErrors,
        });
    };

    const loadLists = useCallback(async () => {
        const result = await dispatch(
            select_list({ list: "countries" }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) => setCountryList(data ?? []),
        });
    }, [dispatch]);

    // A new tax rate starts in the company's own country.
    const companyCountry = useCompanyPack()?.country ?? null;
    useEffect(() => {
        if (typeof id === "string" || companyCountry === null) return;
        if (!countryChosen.current) {
            setForm((previous) =>
                inCountry(
                    previous,
                    companyCountry,
                    taxCategoriesFor(countries, companyCountry),
                ),
            );
        }
    }, [id, companyCountry, countries]);

    useEffect(() => {
        const country = form.country_code;
        if (!country) return;
        let active = true;
        dispatch(legalMentions({ country, date: today(), silent: true }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        if (!active) return;
                        const byCategory: Record<
                            string,
                            Record<string, string>
                        > = Object.fromEntries(
                            data.legal_mentions.map((m) => [
                                mentionKey(m.category, m.supply),
                                m.text,
                            ]),
                        );
                        setMentions({ country, byCategory });
                        if (mentionAwaited.current !== country) return;
                        mentionAwaited.current = null;
                        setForm((previous) =>
                            previous.country_code !== country ||
                            previous.legal_text !== ""
                                ? previous
                                : {
                                      ...previous,
                                      legal_text:
                                          byCategory[previous.tax_category]?.[
                                              language
                                          ] ?? "",
                                  },
                        );
                    },
                }),
            )
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [dispatch, form.country_code, language]);

    useEffect(() => {
        loadLists()
            .then(async () => {
                if (typeof id === "string") {
                    const result = await dispatch(get({ uuid: id })).unwrap();
                    handleApiResult(result, {
                        onSuccess: ({ data }) => {
                            if (typeof data !== "undefined") {
                                setForm({
                                    rate: data.rate ?? "",
                                    description: data.description,
                                    country_code: data.country_code,
                                    tax_category: data.tax_category,
                                    is_rate_applicable: data.is_rate_applicable
                                        ? "true"
                                        : "false",
                                    legal_text: data.legal_text ?? "",
                                    reporting_code: data.reporting_code ?? "",
                                    is_default: data.is_default,
                                    status: data.status,
                                    account_id: data.account_id ?? "",
                                    supply_kind: data.supply_kind ?? "",
                                });
                            }
                        },
                    });
                }
            })
            .catch(() => undefined);
    }, [dispatch, id, loadLists]);

    const resetError = (field: keyof TaxError) => {
        setErrors((previous) =>
            previous && previous[field] != null
                ? { ...previous, [field]: null }
                : previous,
        );
    };
    const isInvalidField = (field: keyof TaxError) =>
        typeof errors?.[field] === "string";

    const handleSubmit = async (e: React.SubmitEvent) => {
        e.preventDefault();
        if (typeof id === "string") {
            handleUpdate();
        } else {
            handleCreate();
        }
    };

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

    const nationalCategories = taxCategoriesFor(countries, form.country_code);
    // A saved category the list of its country lacks is still shown.
    const listedCategories =
        nationalCategories?.map((c) => c.code) ?? EUROPEAN_CATEGORIES;
    const unlistedCategory =
        form.tax_category !== "" &&
        !listedCategories.includes(form.tax_category)
            ? form.tax_category
            : null;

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
                                ? t("taxes.title_edit")
                                : t("taxes.title_create")}
                        </FieldLegend>
                        <FieldGroup>
                            <Field
                                data-invalid={isInvalidField(
                                    "is_rate_applicable",
                                )}
                            >
                                <FieldLabel htmlFor="is_rate_applicable">
                                    {t("taxes.rate_applicable")}
                                </FieldLabel>
                                <Select
                                    value={form.is_rate_applicable}
                                    onValueChange={(val) => {
                                        resetError("is_rate_applicable");
                                        setFormField("is_rate_applicable", val);
                                    }}
                                >
                                    <SelectTrigger
                                        className={"w-full"}
                                        aria-invalid={isInvalidField(
                                            "is_rate_applicable",
                                        )}
                                    >
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value={"true"}>
                                            {t("common.yes")}
                                        </SelectItem>
                                        <SelectItem value={"false"}>
                                            {t("common.no")}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                                <FieldErrorV2
                                    error={errors?.is_rate_applicable}
                                />
                            </Field>
                            {form.is_rate_applicable === "true" ? (
                                <>
                                    <Field
                                        data-invalid={isInvalidField("rate")}
                                    >
                                        <FieldLabel htmlFor="rate">
                                            {t("taxes.rate_percent")}
                                        </FieldLabel>
                                        <Input
                                            id="rate"
                                            type="text"
                                            value={form.rate}
                                            onChange={(e) => {
                                                resetError("rate");
                                                setFormField(
                                                    "rate",
                                                    e.target.value,
                                                );
                                            }}
                                            aria-invalid={isInvalidField(
                                                "rate",
                                            )}
                                        />
                                        <FieldErrorV2 error={errors?.rate} />
                                    </Field>
                                </>
                            ) : null}
                            <Field data-invalid={isInvalidField("description")}>
                                <FieldLabel htmlFor="description">
                                    {t("common.designation")}
                                </FieldLabel>
                                <Input
                                    id="description"
                                    type="text"
                                    placeholder={t("taxes.example_name")}
                                    value={form.description}
                                    onChange={(e) => {
                                        resetError("description");
                                        setFormField(
                                            "description",
                                            e.target.value,
                                        );
                                    }}
                                    aria-invalid={isInvalidField("description")}
                                />
                                <FieldErrorV2 error={errors?.description} />
                            </Field>
                            <Field
                                data-invalid={isInvalidField("country_code")}
                            >
                                <FieldLabel htmlFor="country_code">
                                    {t("common.country")}
                                </FieldLabel>
                                <Combobox
                                    value={form.country_code}
                                    onValueChange={(val) => {
                                        resetError("country_code");
                                        changeCountry(val ?? "");
                                        rememberCountry(val ?? "");
                                    }}
                                    items={countryCodes}
                                    itemToStringLabel={getCountryTitle}
                                >
                                    <ComboboxInput
                                        id={"country_code"}
                                        placeholder={t("common.choose_country")}
                                        aria-invalid={isInvalidField(
                                            "country_code",
                                        )}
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
                                <FieldErrorV2 error={errors?.country_code} />
                            </Field>
                            <Field
                                data-invalid={isInvalidField("tax_category")}
                            >
                                <FieldLabel htmlFor="tax_category">
                                    {t("taxes.category")}
                                </FieldLabel>
                                {/* The categories depend on the country's
                                    pack: chosen once the packs are loaded. */}
                                <Select
                                    value={form.tax_category}
                                    disabled={countries === null}
                                    onValueChange={(val) => {
                                        resetError("tax_category");
                                        chooseCategory(val);
                                    }}
                                >
                                    <SelectTrigger
                                        id="tax_category"
                                        className={"w-full"}
                                        aria-invalid={isInvalidField(
                                            "tax_category",
                                        )}
                                    >
                                        <SelectValue
                                            placeholder={t(
                                                "taxes.choose_category",
                                            )}
                                        />
                                    </SelectTrigger>
                                    {nationalCategories !== null ? (
                                        <SelectContent>
                                            {unlistedCategory !== null ? (
                                                <SelectItem
                                                    value={unlistedCategory}
                                                >
                                                    {unlistedCategory}
                                                </SelectItem>
                                            ) : null}
                                            {NATIONAL_GROUPS.map(
                                                (group, index) => {
                                                    const items =
                                                        nationalCategories.filter(
                                                            (c) =>
                                                                c.group ===
                                                                group,
                                                        );
                                                    if (items.length === 0)
                                                        return null;
                                                    return (
                                                        <React.Fragment
                                                            key={group}
                                                        >
                                                            {index > 0 ? (
                                                                <SelectSeparator />
                                                            ) : null}
                                                            <SelectGroup>
                                                                <SelectLabel>
                                                                    {t(
                                                                        `taxes.group_${group}` as GroupKey,
                                                                    )}
                                                                </SelectLabel>
                                                                {items.map(
                                                                    (c) => (
                                                                        <SelectItem
                                                                            key={
                                                                                c.code
                                                                            }
                                                                            value={
                                                                                c.code
                                                                            }
                                                                        >
                                                                            {t(
                                                                                `taxes.categories.${c.code}` as CategoryKey,
                                                                            )}
                                                                            {group ===
                                                                            "taxable"
                                                                                ? null
                                                                                : ` (${c.code})`}
                                                                        </SelectItem>
                                                                    ),
                                                                )}
                                                            </SelectGroup>
                                                        </React.Fragment>
                                                    );
                                                },
                                            )}
                                        </SelectContent>
                                    ) : (
                                        <SelectContent>
                                            {unlistedCategory !== null ? (
                                                <SelectItem
                                                    value={unlistedCategory}
                                                >
                                                    {unlistedCategory}
                                                </SelectItem>
                                            ) : null}
                                            <SelectGroup>
                                                <SelectLabel>
                                                    {t("taxes.group_taxable")}
                                                </SelectLabel>
                                                {(["S", "Z"] as const).map(
                                                    (code) => (
                                                        <SelectItem
                                                            key={code}
                                                            value={code}
                                                        >
                                                            {t(
                                                                `taxes.categories.${code}`,
                                                            )}{" "}
                                                            ({code})
                                                        </SelectItem>
                                                    ),
                                                )}
                                            </SelectGroup>
                                            <SelectSeparator />
                                            <SelectGroup>
                                                <SelectLabel>
                                                    {t(
                                                        "taxes.group_exempt_or_reverse",
                                                    )}
                                                </SelectLabel>
                                                {(
                                                    [
                                                        "E",
                                                        "AE",
                                                        "K",
                                                        "G",
                                                    ] as const
                                                ).map((code) => (
                                                    <SelectItem
                                                        key={code}
                                                        value={code}
                                                    >
                                                        {t(
                                                            `taxes.categories.${code}`,
                                                        )}{" "}
                                                        ({code})
                                                    </SelectItem>
                                                ))}
                                            </SelectGroup>
                                            <SelectSeparator />
                                            <SelectGroup>
                                                <SelectLabel>
                                                    {t(
                                                        "taxes.group_out_of_scope",
                                                    )}
                                                </SelectLabel>
                                                <SelectItem value="O">
                                                    {t("taxes.categories.O")}{" "}
                                                    (O)
                                                </SelectItem>
                                            </SelectGroup>
                                        </SelectContent>
                                    )}
                                </Select>
                                <FieldErrorV2 error={errors?.tax_category} />
                            </Field>
                            {nationalCategories === null &&
                            SUPPLY_KIND_CATEGORIES.includes(
                                form.tax_category,
                            ) ? (
                                <Field
                                    data-invalid={isInvalidField("supply_kind")}
                                >
                                    <FieldLabel htmlFor="supply_kind">
                                        {t("taxes.supply_kind")}
                                    </FieldLabel>
                                    <Select
                                        value={shownSupplyKind(
                                            form.tax_category,
                                            form.supply_kind,
                                        )}
                                        onValueChange={(value) => {
                                            resetError("supply_kind");
                                            chooseSupplyKind(value);
                                        }}
                                    >
                                        <SelectTrigger
                                            id="supply_kind"
                                            className="w-full"
                                            aria-invalid={isInvalidField(
                                                "supply_kind",
                                            )}
                                        >
                                            <SelectValue
                                                placeholder={t(
                                                    "taxes.choose_supply_kind",
                                                )}
                                            />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {(
                                                SUPPLY_KINDS[
                                                    form.tax_category
                                                ] ?? []
                                            ).map((kind) => (
                                                <SelectItem
                                                    key={kind}
                                                    value={kind}
                                                >
                                                    {t(
                                                        `taxes.supply_kinds.${kind}`,
                                                    )}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                    <FieldDescription>
                                        {form.tax_category === "E"
                                            ? t("taxes.supply_kind_hint_exempt")
                                            : t("taxes.supply_kind_hint")}
                                    </FieldDescription>
                                    <FieldErrorV2 error={errors?.supply_kind} />
                                </Field>
                            ) : null}
                            <Field data-invalid={isInvalidField("legal_text")}>
                                <FieldLabel htmlFor="legal_text">
                                    {t("taxes.legal_text")}
                                </FieldLabel>
                                <Input
                                    id="legal_text"
                                    type="text"
                                    placeholder={t("taxes.example_legal_text")}
                                    value={form.legal_text}
                                    onChange={(e) => {
                                        resetError("legal_text");
                                        setFormField(
                                            "legal_text",
                                            e.target.value,
                                        );
                                    }}
                                    aria-invalid={isInvalidField("legal_text")}
                                />
                                <FieldErrorV2 error={errors?.legal_text} />
                            </Field>
                            <Field data-invalid={isInvalidField("account_id")}>
                                <FieldLabel htmlFor="account_id">
                                    {t("taxes.vat_account")}
                                </FieldLabel>
                                <OptionCombobox
                                    id="account_id"
                                    options={[
                                        {
                                            value: DEFAULT_OPTION,
                                            title: t(
                                                "products.default_account",
                                            ),
                                        },
                                        ...accountOptions,
                                    ]}
                                    value={form.account_id || DEFAULT_OPTION}
                                    onChange={(value) => {
                                        resetError("account_id");
                                        setFormField(
                                            "account_id",
                                            value === DEFAULT_OPTION
                                                ? ""
                                                : value,
                                        );
                                    }}
                                    invalid={isInvalidField("account_id")}
                                />
                                <FieldErrorV2 error={errors?.account_id} />
                            </Field>
                            <Field data-invalid={isInvalidField("status")}>
                                <FieldLabel htmlFor="status">
                                    {t("common.status")}
                                </FieldLabel>
                                <Select
                                    value={form.status}
                                    onValueChange={(val) => {
                                        resetError("status");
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
                                        <SelectItem value="draft">
                                            {t("common.draft")}
                                        </SelectItem>
                                        <SelectItem value="inactive">
                                            {t("common.inactive")}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                                <FieldErrorV2 error={errors?.status} />
                            </Field>
                        </FieldGroup>
                    </FieldSet>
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
