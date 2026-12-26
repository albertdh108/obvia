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

import React, { useEffect, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { FieldErrorV2, Input } from "@/components/ui";
import { Field, FieldLabel } from "@/components/ui/field";
import { currencyName, formatRate } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { moduleActive } from "@/components/modules/access/lib/modules";
import { useAccess, useCan } from "@/components/modules/access/lib/use_access";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { formatDate } from "@/components/modules/accounting_shared/format";
import * as api from "./lib/api";
import type { CompanyCurrency, RateOn } from "./lib/schemas";
import { documentCurrencies, type DocumentCurrencyValue } from "./lib/helpers";

/**
 * The currency and rate of a quote, order or invoice (Odoo: the Currency
 * field of the document). Shown only when the module is active and the
 * company uses another currency besides its own.
 */
export function DocumentCurrencyFields(props: {
    date: string;
    value: DocumentCurrencyValue;
    onChange: (value: DocumentCurrencyValue) => void;
    errors?: { currency_code?: string | null; currency_rate?: string | null };
}) {
    const access = useAccess();
    const canView = useCan("currencies", "view");
    const visible = moduleActive(access, "currency") && canView;
    return visible ? <Fields {...props} /> : null;
}

function Fields({
    date,
    value,
    onChange,
    errors,
}: React.ComponentProps<typeof DocumentCurrencyFields>) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const [all, setAll] = React.useState<CompanyCurrency[]>([]);
    // The rate of the table for the currency and day it was asked for.
    const [found, setFound] = React.useState<{
        key: string;
        rate: RateOn;
    } | null>(null);

    useEffect(() => {
        let alive = true;
        dispatch(api.list({}))
            .unwrap()
            .then((result) => {
                if (
                    alive &&
                    result.kind === "success" &&
                    Array.isArray(result.data.data)
                )
                    setAll(result.data.data);
            })
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [dispatch]);

    const company = all.find((c) => c.company)?.code ?? "";
    const code = value.currency_code || company;
    const foreign = code !== "" && code !== company;

    const key = `${code}|${date}`;
    useEffect(() => {
        if (!foreign || date === "") return;
        let alive = true;
        dispatch(api.rateOn({ currency_code: code, date }))
            .unwrap()
            .then((result) => {
                if (alive && result.kind === "success")
                    setFound({
                        key: `${code}|${date}`,
                        rate: result.data.data,
                    });
            })
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [dispatch, foreign, code, date]);
    const tableRate = foreign && found?.key === key ? found.rate : null;

    const options = useMemo(
        () =>
            documentCurrencies(all, value.currency_code).map((c) => ({
                value: c.code,
                title: `${c.code} – ${currencyName(c.code)}`,
            })),
        [all, value.currency_code],
    );
    // Nothing to choose: the company works in its own currency only.
    if (options.length < 2 && !foreign) return null;

    return (
        <>
            <Field data-invalid={!!errors?.currency_code}>
                <FieldLabel htmlFor="currency_code">
                    {t("currency.document_currency")}
                </FieldLabel>
                <OptionSelect
                    id="currency_code"
                    options={options}
                    value={code}
                    onChange={(next) =>
                        onChange({ currency_code: next, currency_rate: "" })
                    }
                />
                <FieldErrorV2 error={errors?.currency_code} />
            </Field>
            {foreign ? (
                <Field data-invalid={!!errors?.currency_rate}>
                    <FieldLabel htmlFor="currency_rate">
                        {t("currency.document_rate")} (1 {company} = … {code})
                    </FieldLabel>
                    <Input
                        id="currency_rate"
                        inputMode="decimal"
                        placeholder={t("currency.rate_placeholder")}
                        value={value.currency_rate}
                        onChange={(e) =>
                            onChange({
                                ...value,
                                currency_rate: e.target.value,
                            })
                        }
                        aria-invalid={!!errors?.currency_rate}
                    />
                    <p
                        className="text-xs text-muted-foreground"
                        data-testid="currency-rate-hint"
                    >
                        {tableRate?.rate
                            ? t("currency.rate_from_table", {
                                  rate: formatRate(
                                      tableRate.rate,
                                      company,
                                      code,
                                  ),
                                  date: formatDate(tableRate.rate_date),
                              })
                            : tableRate
                              ? t("currency.no_rate")
                              : null}
                    </p>
                    <FieldErrorV2 error={errors?.currency_rate} />
                </Field>
            ) : null}
        </>
    );
}
