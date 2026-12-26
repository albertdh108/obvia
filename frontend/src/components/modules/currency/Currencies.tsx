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
import { Button, Checkbox, Input, Label } from "@/components/ui";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { currencyName, formatRate } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import * as api from "./lib/api";
import {
    RATE_SOURCES,
    type CompanyCurrency,
    type CurrencySettings,
    type Rate,
} from "./lib/schemas";

const ALL = "";

/**
 * Odoo's Accounting > Configuration > Currencies: the currencies in use,
 * their rates (typed or from the ECB) and the settings of the module
 * (docs/currency.md).
 */
export default function Currencies() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const administers = useCan("currencies", "administer");
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const [currencies, setCurrencies] = React.useState<CompanyCurrency[]>([]);
    const [rates, setRates] = React.useState<Rate[]>([]);
    const [settings, setSettings] = React.useState<CurrencySettings | null>(
        null,
    );
    const [filter, setFilter] = React.useState(ALL);
    const [adding, setAdding] = React.useState("");
    const [rate, setRate] = React.useState({
        currency_code: "",
        rate_date: today(),
        rate: "",
    });
    const [rateErrors, setRateErrors] = React.useState<Record<string, string>>(
        {},
    );
    const [busy, setBusy] = React.useState(false);

    const loadCurrencies = useCallback(() => {
        dispatch(api.list({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setCurrencies(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    const loadRates = useCallback(() => {
        dispatch(api.rates({ currency_code: filter || null }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setRates(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch, filter]);

    const loadSettings = useCallback(() => {
        dispatch(api.settings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setSettings(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    useEffect(() => {
        loadCurrencies();
        loadSettings();
    }, [loadCurrencies, loadSettings]);
    useEffect(() => {
        loadRates();
    }, [loadRates]);

    const company = currencies.find((c) => c.company)?.code ?? "";
    const active = currencies.filter((c) => c.active || c.company);
    const foreign = active.filter((c) => !c.company);
    // Odoo offers only currencies whose amounts the documents can hold.
    const addable = currencies.filter(
        (c) => !c.active && !c.company && c.decimals === 2,
    );
    const option = (c: CompanyCurrency) => ({
        value: c.code,
        title: `${c.code} – ${currencyName(c.code)}`,
    });

    const changeCurrency = (code: string, on: boolean) => {
        const action = on
            ? api.activate({ currency_code: code })
            : api.deactivate({ currency_code: code });
        dispatch(action)
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setCurrencies(data);
                        setAdding("");
                        toast.add({
                            type: "success",
                            title: t(
                                on
                                    ? "currency.activated"
                                    : "currency.deactivated",
                            ),
                        });
                    },
                }),
            )
            .catch(() => undefined);
    };

    const submitRate = (e: React.FormEvent) => {
        e.preventDefault();
        setRateErrors({});
        dispatch(api.saveRate(rate))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => {
                        toast.add({
                            type: "success",
                            title: t("currency.rate_saved"),
                        });
                        setRate((previous) => ({ ...previous, rate: "" }));
                        loadRates();
                        loadCurrencies();
                    },
                    onFieldErrors: setRateErrors,
                }),
            )
            .catch(() => undefined);
    };

    const removeRate = (id: string) => {
        if (!window.confirm(t("currency.confirm_delete"))) return;
        dispatch(api.deleteRate({ id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => {
                        loadRates();
                        loadCurrencies();
                    },
                }),
            )
            .catch(() => undefined);
    };

    const fetchEcb = () => {
        setBusy(true);
        dispatch(api.fetchEcb({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        toast.add({
                            type: "success",
                            title: t("currency.fetched", {
                                count: data.written,
                                date: formatDate(data.rate_date),
                            }),
                        });
                        loadRates();
                        loadCurrencies();
                    },
                }),
            )
            .catch(() => undefined)
            .finally(() => {
                setBusy(false);
                loadSettings();
            });
    };

    const submitSettings = (e: React.FormEvent) => {
        e.preventDefault();
        if (settings === null) return;
        dispatch(
            api.saveSettings({
                rate_source: settings.rate_source,
                auto_fetch: settings.auto_fetch,
                gain_account_id: settings.gain_account_id || null,
                loss_account_id: settings.loss_account_id || null,
            }),
        )
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setSettings(data);
                        toast.add({
                            type: "success",
                            title: t("currency.saved"),
                        });
                    },
                }),
            )
            .catch(() => undefined);
    };

    return (
        <div className="space-y-4">
            <Card>
                <CardHeader>
                    <CardTitle>{t("currency.active_title")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-4">
                    <p className="text-sm text-muted-foreground">
                        {t("currency.hint_company")}{" "}
                        {t("currency.hint_deactivate")}
                    </p>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("currency.code")}</TableHead>
                                <TableHead>{t("currency.name")}</TableHead>
                                <TableHead className="text-right">
                                    {t("currency.decimals")}
                                </TableHead>
                                <TableHead>{t("currency.last_rate")}</TableHead>
                                <TableHead />
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {active.map((c) => (
                                <TableRow key={c.code}>
                                    <TableCell>{c.code}</TableCell>
                                    <TableCell>
                                        {currencyName(c.code)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {c.decimals}
                                    </TableCell>
                                    <TableCell>
                                        {c.company
                                            ? t("currency.company")
                                            : c.last_rate
                                              ? `${formatRate(c.last_rate, company, c.code)} (${formatDate(c.last_rate_date)})`
                                              : "–"}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {administers && !c.company ? (
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                onClick={() =>
                                                    changeCurrency(
                                                        c.code,
                                                        false,
                                                    )
                                                }
                                            >
                                                {t("currency.deactivate")}
                                            </Button>
                                        ) : null}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    {administers ? (
                        <div className="flex items-end gap-2">
                            <div className="w-72 space-y-1">
                                <Label htmlFor="currency-add">
                                    {t("currency.add_currency")}
                                </Label>
                                <OptionCombobox
                                    id="currency-add"
                                    options={addable.map(option)}
                                    value={adding}
                                    onChange={setAdding}
                                />
                            </div>
                            <Button
                                variant="outline"
                                disabled={adding === ""}
                                onClick={() => changeCurrency(adding, true)}
                            >
                                {t("currency.add")}
                            </Button>
                        </div>
                    ) : null}
                </CardContent>
            </Card>

            <Card>
                <CardHeader className="flex flex-row items-center justify-between gap-2">
                    <CardTitle>{t("currency.rates_title")}</CardTitle>
                    {administers ? (
                        <Button
                            variant="outline"
                            disabled={busy}
                            onClick={fetchEcb}
                        >
                            {t("currency.fetch")}
                        </Button>
                    ) : null}
                </CardHeader>
                <CardContent className="space-y-4">
                    <p className="text-sm text-muted-foreground">
                        {t("currency.hint_rate")}
                    </p>
                    <div className="w-72 space-y-1">
                        <Label htmlFor="currency-filter">
                            {t("currency.code")}
                        </Label>
                        <OptionSelect
                            id="currency-filter"
                            options={[
                                {
                                    value: ALL,
                                    title: t("currency.all_currencies"),
                                },
                                ...foreign.map(option),
                            ]}
                            value={filter}
                            onChange={setFilter}
                        />
                    </div>
                    {administers ? (
                        <form
                            className="grid items-end gap-2 md:grid-cols-4"
                            onSubmit={submitRate}
                        >
                            <div className="space-y-1">
                                <Label htmlFor="rate-currency">
                                    {t("currency.new_rate")}
                                </Label>
                                <OptionSelect
                                    id="rate-currency"
                                    options={foreign.map(option)}
                                    value={rate.currency_code}
                                    onChange={(value) =>
                                        setRate({
                                            ...rate,
                                            currency_code: value,
                                        })
                                    }
                                />
                                <FieldMessage
                                    text={rateErrors["currency_code"]}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="rate-date">
                                    {t("currency.rate_date")}
                                </Label>
                                <Input
                                    id="rate-date"
                                    type="date"
                                    value={rate.rate_date}
                                    onChange={(e) =>
                                        setRate({
                                            ...rate,
                                            rate_date: e.target.value,
                                        })
                                    }
                                />
                                <FieldMessage text={rateErrors["rate_date"]} />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="rate-value">
                                    {company && rate.currency_code
                                        ? `1 ${company} = … ${rate.currency_code}`
                                        : t("currency.rate")}
                                </Label>
                                <Input
                                    id="rate-value"
                                    inputMode="decimal"
                                    value={rate.rate}
                                    onChange={(e) =>
                                        setRate({
                                            ...rate,
                                            rate: e.target.value,
                                        })
                                    }
                                />
                                <FieldMessage text={rateErrors["rate"]} />
                            </div>
                            <Button
                                type="submit"
                                disabled={
                                    rate.currency_code === "" ||
                                    rate.rate.trim() === ""
                                }
                            >
                                {t("currency.save_rate")}
                            </Button>
                        </form>
                    ) : null}
                    {rates.length === 0 ? (
                        <p className="text-sm text-muted-foreground">
                            {t("currency.nothing_rates")}
                        </p>
                    ) : (
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("currency.rate_date")}
                                    </TableHead>
                                    <TableHead>{t("currency.code")}</TableHead>
                                    <TableHead>{t("currency.rate")}</TableHead>
                                    <TableHead>
                                        {t("currency.source")}
                                    </TableHead>
                                    <TableHead />
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {rates.map((r) => (
                                    <TableRow key={r.id}>
                                        <TableCell>
                                            {formatDate(r.rate_date)}
                                        </TableCell>
                                        <TableCell>{r.currency_code}</TableCell>
                                        <TableCell>
                                            {formatRate(
                                                r.rate,
                                                company,
                                                r.currency_code,
                                            )}
                                        </TableCell>
                                        <TableCell>
                                            {t(`currency.sources.${r.source}`, {
                                                defaultValue: r.source,
                                            })}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {administers ? (
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() =>
                                                        removeRate(r.id)
                                                    }
                                                >
                                                    {t("currency.delete")}
                                                </Button>
                                            ) : null}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    )}
                </CardContent>
            </Card>

            {settings !== null ? (
                <Card>
                    <CardHeader>
                        <CardTitle>{t("currency.settings_title")}</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <form
                            className="grid gap-4 md:grid-cols-2"
                            onSubmit={submitSettings}
                        >
                            <div className="space-y-1">
                                <Label htmlFor="settings-source">
                                    {t("currency.rate_source")}
                                </Label>
                                <OptionSelect
                                    id="settings-source"
                                    options={RATE_SOURCES.map((source) => ({
                                        value: source,
                                        title: t(`currency.sources.${source}`),
                                    }))}
                                    value={settings.rate_source}
                                    onChange={(value) =>
                                        setSettings({
                                            ...settings,
                                            rate_source: value,
                                        })
                                    }
                                />
                            </div>
                            <div className="flex items-center gap-2 self-end">
                                <Checkbox
                                    id="settings-auto"
                                    checked={settings.auto_fetch}
                                    disabled={!administers}
                                    onCheckedChange={(checked) =>
                                        setSettings({
                                            ...settings,
                                            auto_fetch: checked === true,
                                        })
                                    }
                                />
                                <Label htmlFor="settings-auto">
                                    {t("currency.auto_fetch")}
                                </Label>
                            </div>
                            <AccountField
                                id="settings-gain"
                                label={t("currency.gain_account")}
                                suggestion={settings.suggested_gain_account}
                                options={accounts}
                                value={settings.gain_account_id ?? ""}
                                disabled={!administers}
                                onChange={(value) =>
                                    setSettings({
                                        ...settings,
                                        gain_account_id: value,
                                    })
                                }
                            />
                            <AccountField
                                id="settings-loss"
                                label={t("currency.loss_account")}
                                suggestion={settings.suggested_loss_account}
                                options={accounts}
                                value={settings.loss_account_id ?? ""}
                                disabled={!administers}
                                onChange={(value) =>
                                    setSettings({
                                        ...settings,
                                        loss_account_id: value,
                                    })
                                }
                            />
                            <p className="text-sm text-muted-foreground md:col-span-2">
                                {settings.last_fetch_at
                                    ? settings.last_fetch_ok === false
                                        ? t("currency.last_fetch_failed", {
                                              message:
                                                  settings.last_fetch_message,
                                          })
                                        : t("currency.last_fetch", {
                                              date: formatDate(
                                                  settings.last_rate_date,
                                              ),
                                          })
                                    : null}
                            </p>
                            {administers ? (
                                <div>
                                    <Button type="submit">
                                        {t("currency.save")}
                                    </Button>
                                </div>
                            ) : null}
                        </form>
                    </CardContent>
                </Card>
            ) : null}
        </div>
    );
}

function FieldMessage({ text }: { text: string | undefined }) {
    return text ? <p className="text-sm text-destructive">{text}</p> : null;
}

function AccountField(props: {
    id: string;
    label: string;
    suggestion: string | null | undefined;
    options: React.ComponentProps<typeof OptionCombobox>["options"];
    value: string;
    disabled: boolean;
    onChange: (value: string) => void;
}) {
    const { t } = useTranslation();
    return (
        <div className="space-y-1">
            <Label htmlFor={props.id}>{props.label}</Label>
            <OptionCombobox
                id={props.id}
                options={props.options}
                value={props.value}
                disabled={props.disabled}
                onChange={props.onChange}
            />
            {props.suggestion ? (
                <p className="text-xs text-muted-foreground">
                    {t("currency.suggested", { code: props.suggestion })}
                </p>
            ) : null}
        </div>
    );
}
