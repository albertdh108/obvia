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
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { select_list as selectJournals } from "@/components/modules/journals/lib/slice";
import { enumOptions } from "@/components/modules/stock_valuation/lib/helpers";
import {
    deleteModel,
    modelFromTemplate,
    models as loadModels,
    saveModel,
    saveSettings,
    settings as loadSettings,
} from "./lib/api";
import {
    METHODS,
    PRORATA,
    type AssetModel,
    type AssetSettings,
    type ModelInput,
} from "./lib/schemas";

const NEW_MODEL: ModelInput = {
    id: null,
    name: "",
    method: "linear",
    method_number: 5,
    method_period: 12,
    degressive_factor: "",
    prorata: "daily",
    asset_account_id: "",
    depreciation_account_id: "",
    expense_account_id: "",
    journal_id: null,
    auto_create: false,
    active: true,
};

function toInput(m: AssetModel): ModelInput {
    return {
        id: m.id,
        name: m.name,
        method: m.method,
        method_number: m.method_number,
        method_period: m.method_period,
        degressive_factor: m.degressive_factor,
        prorata: m.prorata,
        asset_account_id: m.asset_account_id,
        depreciation_account_id: m.depreciation_account_id,
        expense_account_id: m.expense_account_id,
        journal_id: m.journal_id ?? null,
        auto_create: m.auto_create,
        active: m.active,
    };
}

/**
 * Odoo's asset models (Accounting > Configuration > Asset Models), with
 * the suggestions of the country pack, and the asset settings.
 */
export default function AssetModels() {
    const { t, i18n } = useTranslation();
    const dispatch = useAppDispatch();
    const administers = useCan("assets", "administer");
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const journals = useSelectOptions(
        useCallback(() => dispatch(selectJournals({})).unwrap(), [dispatch]),
    );
    const [models, setModels] = React.useState<AssetModel[]>([]);
    const [settings, setSettings] = React.useState<AssetSettings | null>(null);
    const [editing, setEditing] = React.useState<ModelInput | null>(null);

    const reload = useCallback(() => {
        dispatch(loadModels({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setModels(data),
                }),
            )
            .catch(() => undefined);
        dispatch(loadSettings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setSettings(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    useEffect(() => {
        reload();
    }, [reload]);

    const saved = () => {
        toast.add({ type: "success", title: t("assets.saved") });
        reload();
    };

    const submitModel = () => {
        if (editing === null) return;
        dispatch(saveModel({ input: editing }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => {
                        setEditing(null);
                        saved();
                    },
                }),
            )
            .catch(() => undefined);
    };

    const removeModel = (id: string) => {
        if (!window.confirm(t("assets.confirm_delete"))) return;
        dispatch(deleteModel({ id }))
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: saved }))
            .catch(() => undefined);
    };

    const addTemplate = (key: string) => {
        dispatch(modelFromTemplate({ key }))
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: saved }))
            .catch(() => undefined);
    };

    const submitSettings = () => {
        if (settings === null) return;
        dispatch(
            saveSettings({
                expense_threshold: settings.expense_threshold,
                auto_post: settings.auto_post,
                journal_id: settings.journal_id ?? null,
                gain_account_id: settings.gain_account_id ?? null,
                loss_account_id: settings.loss_account_id ?? null,
            }),
        )
            .unwrap()
            .then((result) => handleApiResult(result, { onSuccess: saved }))
            .catch(() => undefined);
    };

    const french = (i18n.resolvedLanguage ?? i18n.language) === "fr";
    const modelAccount = (
        key:
            | "asset_account_id"
            | "depreciation_account_id"
            | "expense_account_id",
    ) =>
        editing === null ? null : (
            <div className="space-y-1">
                <Label htmlFor={`model-${key}`}>{t(`assets.${key}`)}</Label>
                <OptionCombobox
                    id={`model-${key}`}
                    options={accounts}
                    value={editing[key]}
                    onChange={(value) =>
                        setEditing({ ...editing, [key]: value })
                    }
                />
            </div>
        );

    return (
        <div className="space-y-4">
            <Card>
                <CardHeader className="flex flex-row items-center justify-between gap-2">
                    <CardTitle>{t("nav.asset_models")}</CardTitle>
                    {administers ? (
                        <Button
                            variant="outline"
                            onClick={() => setEditing({ ...NEW_MODEL })}
                        >
                            {t("assets.new_model")}
                        </Button>
                    ) : null}
                </CardHeader>
                <CardContent className="space-y-4">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("assets.name")}</TableHead>
                                <TableHead>{t("assets.method")}</TableHead>
                                <TableHead>{t("assets.duration")}</TableHead>
                                <TableHead>{t("assets.prorata")}</TableHead>
                                <TableHead className="text-right">
                                    {t("assets.asset_count")}
                                </TableHead>
                                <TableHead />
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {models.map((m) => (
                                <TableRow
                                    key={m.id}
                                    className={
                                        m.active ? "" : "text-muted-foreground"
                                    }
                                >
                                    <TableCell>{m.name}</TableCell>
                                    <TableCell>
                                        {t(`assets.methods.${m.method}`, {
                                            defaultValue: m.method,
                                        })}
                                    </TableCell>
                                    <TableCell>
                                        {t(
                                            m.method_period === 1
                                                ? "assets.months"
                                                : "assets.years",
                                            { count: m.method_number },
                                        )}
                                    </TableCell>
                                    <TableCell>
                                        {t(`assets.prorata_kind.${m.prorata}`, {
                                            defaultValue: m.prorata,
                                        })}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {m.asset_count}
                                    </TableCell>
                                    <TableCell className="space-x-2 text-right">
                                        {administers ? (
                                            <>
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() =>
                                                        setEditing(toInput(m))
                                                    }
                                                >
                                                    {t("assets.edit")}
                                                </Button>
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() =>
                                                        removeModel(m.id)
                                                    }
                                                >
                                                    {t("assets.delete")}
                                                </Button>
                                            </>
                                        ) : null}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    {editing !== null ? (
                        <div className="grid gap-4 rounded-md border p-4 md:grid-cols-3">
                            <div className="space-y-1">
                                <Label htmlFor="model-name">
                                    {t("assets.name")}
                                </Label>
                                <Input
                                    id="model-name"
                                    value={editing.name}
                                    onChange={(e) =>
                                        setEditing({
                                            ...editing,
                                            name: e.target.value,
                                        })
                                    }
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="model-method">
                                    {t("assets.method")}
                                </Label>
                                <OptionSelect
                                    id="model-method"
                                    options={enumOptions(METHODS, (k) =>
                                        t(`assets.methods.${k}`),
                                    )}
                                    value={editing.method}
                                    onChange={(value) =>
                                        setEditing({
                                            ...editing,
                                            method: value,
                                        })
                                    }
                                />
                            </div>
                            {editing.method !== "linear" ? (
                                <div className="space-y-1">
                                    <Label htmlFor="model-factor">
                                        {t("assets.degressive_factor")}
                                    </Label>
                                    <Input
                                        id="model-factor"
                                        value={editing.degressive_factor}
                                        onChange={(e) =>
                                            setEditing({
                                                ...editing,
                                                degressive_factor:
                                                    e.target.value,
                                            })
                                        }
                                    />
                                </div>
                            ) : null}
                            <div className="space-y-1">
                                <Label htmlFor="model-number">
                                    {t("assets.method_number")}
                                </Label>
                                <Input
                                    id="model-number"
                                    type="number"
                                    min={1}
                                    value={editing.method_number}
                                    onChange={(e) =>
                                        setEditing({
                                            ...editing,
                                            method_number: Number(
                                                e.target.value,
                                            ),
                                        })
                                    }
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="model-period">
                                    {t("assets.method_period")}
                                </Label>
                                <OptionSelect
                                    id="model-period"
                                    options={[
                                        {
                                            value: "12",
                                            title: t("assets.period.12"),
                                        },
                                        {
                                            value: "1",
                                            title: t("assets.period.1"),
                                        },
                                    ]}
                                    value={String(editing.method_period)}
                                    onChange={(value) =>
                                        setEditing({
                                            ...editing,
                                            method_period: Number(value),
                                        })
                                    }
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="model-prorata">
                                    {t("assets.prorata")}
                                </Label>
                                <OptionSelect
                                    id="model-prorata"
                                    options={enumOptions(PRORATA, (k) =>
                                        t(`assets.prorata_kind.${k}`),
                                    )}
                                    value={editing.prorata}
                                    onChange={(value) =>
                                        setEditing({
                                            ...editing,
                                            prorata: value,
                                        })
                                    }
                                />
                            </div>
                            {modelAccount("asset_account_id")}
                            {modelAccount("depreciation_account_id")}
                            {modelAccount("expense_account_id")}
                            <div className="space-y-1">
                                <Label htmlFor="model-journal">
                                    {t("assets.journal")}
                                </Label>
                                <OptionSelect
                                    id="model-journal"
                                    options={journals}
                                    value={editing.journal_id ?? ""}
                                    onChange={(value) =>
                                        setEditing({
                                            ...editing,
                                            journal_id:
                                                value === "" ? null : value,
                                        })
                                    }
                                />
                            </div>
                            <div className="flex items-center gap-2">
                                <Checkbox
                                    id="model-auto"
                                    checked={editing.auto_create}
                                    onCheckedChange={(checked) =>
                                        setEditing({
                                            ...editing,
                                            auto_create: checked === true,
                                        })
                                    }
                                />
                                <Label htmlFor="model-auto">
                                    {t("assets.auto_create")}
                                </Label>
                            </div>
                            <div className="flex items-center gap-2">
                                <Checkbox
                                    id="model-active"
                                    checked={editing.active}
                                    onCheckedChange={(checked) =>
                                        setEditing({
                                            ...editing,
                                            active: checked === true,
                                        })
                                    }
                                />
                                <Label htmlFor="model-active">
                                    {t("assets.active")}
                                </Label>
                            </div>
                            <div className="flex gap-2 md:col-span-3">
                                <Button onClick={submitModel}>
                                    {t("assets.save")}
                                </Button>
                                <Button
                                    variant="outline"
                                    onClick={() => setEditing(null)}
                                >
                                    {t("assets.cancel")}
                                </Button>
                            </div>
                        </div>
                    ) : null}
                </CardContent>
            </Card>

            {administers &&
            settings !== null &&
            settings.templates.length > 0 ? (
                <Card>
                    <CardHeader>
                        <CardTitle>{t("assets.templates_title")}</CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-2">
                        <p className="text-sm text-muted-foreground">
                            {t("assets.templates_help")}
                        </p>
                        <div className="flex flex-wrap gap-2">
                            {settings.templates.map((template) => (
                                <Button
                                    key={template.key}
                                    variant="outline"
                                    size="sm"
                                    onClick={() => addTemplate(template.key)}
                                >
                                    {french
                                        ? template.name_fr
                                        : template.name_nl}{" "}
                                    ({template.asset},{" "}
                                    {t("assets.years", {
                                        count: template.years,
                                    })}
                                    )
                                </Button>
                            ))}
                        </div>
                    </CardContent>
                </Card>
            ) : null}

            {settings !== null ? (
                <Card>
                    <CardHeader>
                        <CardTitle>{t("assets.settings_title")}</CardTitle>
                    </CardHeader>
                    <CardContent className="grid gap-4 md:grid-cols-3">
                        <div className="space-y-1">
                            <Label htmlFor="threshold">
                                {t("assets.expense_threshold")}
                            </Label>
                            <Input
                                id="threshold"
                                value={settings.expense_threshold}
                                disabled={!administers}
                                onChange={(e) =>
                                    setSettings({
                                        ...settings,
                                        expense_threshold: e.target.value,
                                    })
                                }
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="settings-journal">
                                {t("assets.journal")}
                            </Label>
                            <OptionSelect
                                id="settings-journal"
                                options={journals}
                                value={settings.journal_id ?? ""}
                                onChange={(value) =>
                                    setSettings({
                                        ...settings,
                                        journal_id: value === "" ? null : value,
                                    })
                                }
                            />
                        </div>
                        <div className="flex items-center gap-2">
                            <Checkbox
                                id="auto-post"
                                checked={settings.auto_post}
                                disabled={!administers}
                                onCheckedChange={(checked) =>
                                    setSettings({
                                        ...settings,
                                        auto_post: checked === true,
                                    })
                                }
                            />
                            <Label htmlFor="auto-post">
                                {t("assets.auto_post")}
                            </Label>
                        </div>
                        {(["gain_account_id", "loss_account_id"] as const).map(
                            (key) => (
                                <div className="space-y-1" key={key}>
                                    <Label htmlFor={key}>
                                        {t(`assets.${key}`)}
                                    </Label>
                                    <OptionCombobox
                                        id={key}
                                        options={accounts}
                                        value={settings[key] ?? ""}
                                        disabled={!administers}
                                        onChange={(value) =>
                                            setSettings({
                                                ...settings,
                                                [key]:
                                                    value === "" ? null : value,
                                            })
                                        }
                                    />
                                </div>
                            ),
                        )}
                        {administers ? (
                            <div className="md:col-span-3">
                                <Button onClick={submitSettings}>
                                    {t("assets.save")}
                                </Button>
                            </div>
                        ) : null}
                    </CardContent>
                </Card>
            ) : null}
        </div>
    );
}
