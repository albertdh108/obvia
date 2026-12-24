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
import { Link, useNavigate, useParams } from "react-router";
import { useTranslation } from "react-i18next";
import { Button, Input, Label } from "@/components/ui";
import { Badge } from "@/components/ui/badge";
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
import { Textarea } from "@/components/ui/textarea";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatMoney } from "@/components/modules/stock_valuation/lib/helpers";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { select_list as selectJournals } from "@/components/modules/journals/lib/slice";
import { enumOptions } from "@/components/modules/stock_valuation/lib/helpers";
import {
    asset as loadAsset,
    confirm,
    dispose,
    models as loadModels,
    modify,
    pause,
    postUntil,
    remove,
    resume,
    save,
} from "./lib/api";
import {
    METHODS,
    PRORATA,
    type Asset,
    type AssetInput,
    type AssetModel,
} from "./lib/schemas";
import { ASSETS_ROUTE } from "./List";
import { assetStatusVariant } from "./lib/helpers";

const EMPTY: AssetInput = {
    id: null,
    name: "",
    model_id: null,
    acquisition_date: today(),
    prorata_date: null,
    original_value: "",
    salvage_value: "",
    already_depreciated: "",
    depreciated_until: null,
    method: "linear",
    method_number: 5,
    method_period: 12,
    degressive_factor: "",
    prorata: "daily",
    asset_account_id: "",
    depreciation_account_id: "",
    expense_account_id: "",
    journal_id: null,
    note: "",
};

function toInput(a: Asset): AssetInput {
    return {
        id: a.id,
        name: a.name,
        model_id: a.model_id ?? null,
        acquisition_date: a.acquisition_date,
        prorata_date: a.prorata_date,
        original_value: a.original_value,
        salvage_value: a.salvage_value,
        already_depreciated: a.already_depreciated,
        depreciated_until: a.depreciated_until ?? null,
        method: a.method,
        method_number: a.method_number,
        method_period: a.method_period,
        degressive_factor: a.degressive_factor,
        prorata: a.prorata,
        asset_account_id: a.asset_account_id,
        depreciation_account_id: a.depreciation_account_id,
        expense_account_id: a.expense_account_id,
        journal_id: a.journal_id ?? null,
        note: a.note,
    };
}

type Action = "pause" | "resume" | "modify" | "dispose" | "post" | null;

/**
 * An asset (Odoo: Accounting > Assets, the form): the values, the method,
 * the accounts and the depreciation board; Confirm, Pause, Resume, Modify
 * depreciation, Sell or Dispose.
 */
export default function AssetEdit() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"] ?? null;
    const canCreate = useCan("assets", "create");
    const canDelete = useCan("assets", "delete");
    const canPost = useCan("assets", "post");
    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const journals = useSelectOptions(
        useCallback(() => dispatch(selectJournals({})).unwrap(), [dispatch]),
    );
    const [models, setModels] = React.useState<AssetModel[]>([]);
    const [record, setRecord] = React.useState<Asset | null>(null);
    const [input, setInput] = React.useState<AssetInput>({ ...EMPTY });
    const [action, setAction] = React.useState<Action>(null);
    const [actionDate, setActionDate] = React.useState(today());
    const [newValue, setNewValue] = React.useState("");
    const [newNumber, setNewNumber] = React.useState(0);
    const [counterAccount, setCounterAccount] = React.useState("");
    const [disposalKind, setDisposalKind] = React.useState<"sold" | "disposed">(
        "sold",
    );
    const [saleAmount, setSaleAmount] = React.useState("");
    const [saleAccount, setSaleAccount] = React.useState("");
    const [note, setNote] = React.useState("");

    const fill = useCallback((data: Asset) => {
        setRecord(data);
        setInput(toInput(data));
        setNewValue(data.book_value);
        setNewNumber(data.method_number);
        setAction(null);
    }, []);

    useEffect(() => {
        const request = dispatch(loadModels({}));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) =>
                        setModels(data.filter((m) => m.active)),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch]);

    useEffect(() => {
        if (id === null) return;
        const request = dispatch(loadAsset({ id }));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => fill(data),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, fill, id]);

    const draft = record === null || record.status === "draft";
    const editable = draft && canCreate;
    const set = (change: Partial<AssetInput>) =>
        setInput((current) => ({ ...current, ...change }));

    const chooseModel = (modelId: string) => {
        const model = models.find((m) => m.id === modelId);
        if (model === undefined) return;
        set({
            model_id: model.id,
            method: model.method,
            method_number: model.method_number,
            method_period: model.method_period,
            degressive_factor: model.degressive_factor,
            prorata: model.prorata,
            asset_account_id: model.asset_account_id,
            depreciation_account_id: model.depreciation_account_id,
            expense_account_id: model.expense_account_id,
            journal_id: model.journal_id ?? null,
        });
    };

    const done = (
        result: Parameters<
            typeof handleApiResult<{ data: Asset }, Record<string, string>>
        >[0],
    ) =>
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                fill(data);
                toast.add({ type: "success", title: t("assets.saved") });
                if (id === null) {
                    navigate(`${ASSETS_ROUTE}/reszletek/${data.id}`, {
                        replace: true,
                    });
                }
            },
        });

    const submit = () => {
        dispatch(save({ input }))
            .unwrap()
            .then(done)
            .catch(() => undefined);
    };

    const runConfirm = () => {
        if (record === null) return;
        dispatch(save({ input }))
            .unwrap()
            .then((result) => {
                if (result.kind !== "success") return done(result);
                dispatch(confirm({ id: record.id }))
                    .unwrap()
                    .then(done)
                    .catch(() => undefined);
            })
            .catch(() => undefined);
    };

    const runDelete = () => {
        if (record === null) return;
        if (!window.confirm(t("assets.confirm_delete"))) return;
        dispatch(remove({ id: record.id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: () => navigate(`${ASSETS_ROUTE}/lista`),
                }),
            )
            .catch(() => undefined);
    };

    const reload = () => {
        if (record === null) return;
        dispatch(loadAsset({ id: record.id }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => fill(data),
                }),
            )
            .catch(() => undefined);
    };

    const runAction = () => {
        if (record === null || action === null) return;
        const assetId = record.id;
        if (action === "post") {
            dispatch(postUntil({ id: assetId, date: actionDate }))
                .unwrap()
                .then((result) =>
                    handleApiResult(result, {
                        onSuccess: ({ data }) => {
                            toast.add({
                                type:
                                    data.blocked.length > 0
                                        ? "warning"
                                        : "success",
                                title: t("assets.posted", {
                                    count: data.posted,
                                }),
                            });
                            reload();
                        },
                    }),
                )
                .catch(() => undefined);
            return;
        }
        const request =
            action === "pause"
                ? dispatch(pause({ id: assetId, date: actionDate }))
                : action === "resume"
                  ? dispatch(resume({ id: assetId, date: actionDate }))
                  : action === "modify"
                    ? dispatch(
                          modify({
                              id: assetId,
                              date: actionDate,
                              new_value: newValue,
                              method_number: newNumber,
                              counter_account_id:
                                  counterAccount === "" ? null : counterAccount,
                              note,
                          }),
                      )
                    : dispatch(
                          dispose({
                              id: assetId,
                              date: actionDate,
                              kind: disposalKind,
                              sale_amount: saleAmount,
                              sale_account_id:
                                  saleAccount === "" ? null : saleAccount,
                              sale_invoice_id: null,
                          }),
                      );
        request
            .unwrap()
            .then(done)
            .catch(() => undefined);
    };

    const accountField = (
        key:
            | "asset_account_id"
            | "depreciation_account_id"
            | "expense_account_id",
    ) => (
        <div className="space-y-1">
            <Label htmlFor={key}>{t(`assets.${key}`)}</Label>
            <OptionCombobox
                id={key}
                options={accounts}
                value={input[key]}
                disabled={!editable}
                onChange={(value) => set({ [key]: value })}
            />
        </div>
    );

    const text = (
        key:
            | "name"
            | "original_value"
            | "salvage_value"
            | "already_depreciated"
            | "degressive_factor",
        type = "text",
    ) => (
        <div className="space-y-1">
            <Label htmlFor={key}>{t(`assets.${key}`)}</Label>
            <Input
                id={key}
                type={type}
                value={input[key]}
                disabled={!editable}
                onChange={(e) => set({ [key]: e.target.value })}
            />
        </div>
    );

    const status = record?.status ?? "draft";

    return (
        <div className="space-y-4">
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
                    <CardTitle className="flex items-center gap-2">
                        {record?.name ?? t("assets.new")}
                        <Badge variant={assetStatusVariant(status)}>
                            {t(`assets.status.${status}`, {
                                defaultValue: status,
                            })}
                        </Badge>
                        {record?.disposal ? (
                            <Badge variant="outline">
                                {t(`assets.disposal.${record.disposal}`, {
                                    defaultValue: record.disposal,
                                })}
                            </Badge>
                        ) : null}
                    </CardTitle>
                    <div className="flex flex-wrap gap-2">
                        {editable ? (
                            <Button onClick={submit}>{t("assets.save")}</Button>
                        ) : null}
                        {record !== null && draft && canPost && canCreate ? (
                            <Button onClick={runConfirm}>
                                {t("assets.confirm")}
                            </Button>
                        ) : null}
                        {record !== null && draft && canDelete ? (
                            <Button variant="outline" onClick={runDelete}>
                                {t("assets.delete")}
                            </Button>
                        ) : null}
                        {canPost && status === "open"
                            ? (
                                  [
                                      "post",
                                      "pause",
                                      "modify",
                                      "dispose",
                                  ] as const
                              ).map((key) => (
                                  <Button
                                      key={key}
                                      variant={
                                          action === key ? "default" : "outline"
                                      }
                                      onClick={() => setAction(key)}
                                  >
                                      {t(`assets.action.${key}`)}
                                  </Button>
                              ))
                            : null}
                        {canPost && status === "close" && !record?.disposal ? (
                            <Button
                                variant={
                                    action === "dispose" ? "default" : "outline"
                                }
                                onClick={() => setAction("dispose")}
                            >
                                {t("assets.action.dispose")}
                            </Button>
                        ) : null}
                        {canPost && status === "paused"
                            ? (["resume", "dispose"] as const).map((key) => (
                                  <Button
                                      key={key}
                                      variant={
                                          action === key ? "default" : "outline"
                                      }
                                      onClick={() => setAction(key)}
                                  >
                                      {t(`assets.action.${key}`)}
                                  </Button>
                              ))
                            : null}
                    </div>
                </CardHeader>
                <CardContent className="space-y-4">
                    {record?.rule_problems.map((problem) => (
                        <p
                            key={problem}
                            className="text-sm text-destructive"
                            role="alert"
                        >
                            {problem}
                        </p>
                    ))}
                    {action !== null ? (
                        <div className="grid gap-4 rounded-md border p-4 md:grid-cols-3">
                            <div className="space-y-1">
                                <Label htmlFor="action-date">
                                    {t("assets.date")}
                                </Label>
                                <Input
                                    id="action-date"
                                    type="date"
                                    value={actionDate}
                                    onChange={(e) =>
                                        setActionDate(e.target.value)
                                    }
                                />
                            </div>
                            {action === "modify" ? (
                                <>
                                    <div className="space-y-1">
                                        <Label htmlFor="new-value">
                                            {t("assets.new_value")}
                                        </Label>
                                        <Input
                                            id="new-value"
                                            value={newValue}
                                            onChange={(e) =>
                                                setNewValue(e.target.value)
                                            }
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="new-number">
                                            {t("assets.method_number")}
                                        </Label>
                                        <Input
                                            id="new-number"
                                            type="number"
                                            value={newNumber}
                                            onChange={(e) =>
                                                setNewNumber(
                                                    Number(e.target.value),
                                                )
                                            }
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="counter-account">
                                            {t("assets.counter_account")}
                                        </Label>
                                        <OptionCombobox
                                            id="counter-account"
                                            options={accounts}
                                            value={counterAccount}
                                            onChange={setCounterAccount}
                                        />
                                    </div>
                                    <div className="space-y-1 md:col-span-2">
                                        <Label htmlFor="modify-note">
                                            {t("assets.note")}
                                        </Label>
                                        <Input
                                            id="modify-note"
                                            value={note}
                                            onChange={(e) =>
                                                setNote(e.target.value)
                                            }
                                        />
                                    </div>
                                </>
                            ) : null}
                            {action === "dispose" ? (
                                <>
                                    <div className="space-y-1">
                                        <Label htmlFor="disposal-kind">
                                            {t("assets.disposal_kind")}
                                        </Label>
                                        <OptionSelect
                                            id="disposal-kind"
                                            options={enumOptions(
                                                ["sold", "disposed"],
                                                (k) =>
                                                    t(`assets.disposal.${k}`, {
                                                        defaultValue: k,
                                                    }),
                                            )}
                                            value={disposalKind}
                                            onChange={(value) =>
                                                setDisposalKind(
                                                    value === "disposed"
                                                        ? "disposed"
                                                        : "sold",
                                                )
                                            }
                                        />
                                    </div>
                                    {disposalKind === "sold" ? (
                                        <>
                                            <div className="space-y-1">
                                                <Label htmlFor="sale-amount">
                                                    {t("assets.sale_amount")}
                                                </Label>
                                                <Input
                                                    id="sale-amount"
                                                    value={saleAmount}
                                                    onChange={(e) =>
                                                        setSaleAmount(
                                                            e.target.value,
                                                        )
                                                    }
                                                />
                                            </div>
                                            <div className="space-y-1">
                                                <Label htmlFor="sale-account">
                                                    {t("assets.sale_account")}
                                                </Label>
                                                <OptionCombobox
                                                    id="sale-account"
                                                    options={accounts}
                                                    value={saleAccount}
                                                    onChange={setSaleAccount}
                                                />
                                            </div>
                                        </>
                                    ) : null}
                                </>
                            ) : null}
                            <div className="flex gap-2 md:col-span-3">
                                <Button onClick={runAction}>
                                    {t(`assets.action.${action}`)}
                                </Button>
                                <Button
                                    variant="outline"
                                    onClick={() => setAction(null)}
                                >
                                    {t("assets.cancel")}
                                </Button>
                            </div>
                        </div>
                    ) : null}
                    <div className="grid gap-4 md:grid-cols-3">
                        {text("name")}
                        <div className="space-y-1">
                            <Label htmlFor="model">{t("assets.model")}</Label>
                            <OptionSelect
                                id="model"
                                options={models.map((m) => ({
                                    value: m.id,
                                    title: m.name,
                                }))}
                                value={input.model_id ?? ""}
                                onChange={chooseModel}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="acquisition-date">
                                {t("assets.acquisition_date")}
                            </Label>
                            <Input
                                id="acquisition-date"
                                type="date"
                                value={input.acquisition_date}
                                disabled={!editable}
                                onChange={(e) =>
                                    set({ acquisition_date: e.target.value })
                                }
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="prorata-date">
                                {t("assets.prorata_date")}
                            </Label>
                            <Input
                                id="prorata-date"
                                type="date"
                                value={input.prorata_date ?? ""}
                                disabled={!editable}
                                onChange={(e) =>
                                    set({
                                        prorata_date:
                                            e.target.value === ""
                                                ? null
                                                : e.target.value,
                                    })
                                }
                            />
                        </div>
                        {text("original_value")}
                        {text("salvage_value")}
                        {text("already_depreciated")}
                        {Number(input.already_depreciated.replace(",", ".")) >
                        0 ? (
                            <div className="space-y-1">
                                <Label htmlFor="depreciated-until">
                                    {t("assets.depreciated_until")}
                                </Label>
                                <Input
                                    id="depreciated-until"
                                    type="date"
                                    value={input.depreciated_until ?? ""}
                                    disabled={!editable}
                                    onChange={(e) =>
                                        set({
                                            depreciated_until:
                                                e.target.value === ""
                                                    ? null
                                                    : e.target.value,
                                        })
                                    }
                                />
                            </div>
                        ) : null}
                        <div className="space-y-1">
                            <Label htmlFor="method">{t("assets.method")}</Label>
                            <OptionSelect
                                id="method"
                                options={enumOptions(METHODS, (k) =>
                                    t(`assets.methods.${k}`),
                                )}
                                value={input.method}
                                onChange={(value) => set({ method: value })}
                            />
                        </div>
                        {input.method !== "linear"
                            ? text("degressive_factor")
                            : null}
                        <div className="space-y-1">
                            <Label htmlFor="method-number">
                                {t("assets.method_number")}
                            </Label>
                            <Input
                                id="method-number"
                                type="number"
                                min={1}
                                value={input.method_number}
                                disabled={!editable}
                                onChange={(e) =>
                                    set({
                                        method_number: Number(e.target.value),
                                    })
                                }
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="method-period">
                                {t("assets.method_period")}
                            </Label>
                            <OptionSelect
                                id="method-period"
                                options={[
                                    {
                                        value: "12",
                                        title: t("assets.period.12"),
                                    },
                                    { value: "1", title: t("assets.period.1") },
                                ]}
                                value={String(input.method_period)}
                                onChange={(value) =>
                                    set({ method_period: Number(value) })
                                }
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="prorata">
                                {t("assets.prorata")}
                            </Label>
                            <OptionSelect
                                id="prorata"
                                options={enumOptions(PRORATA, (k) =>
                                    t(`assets.prorata_kind.${k}`),
                                )}
                                value={input.prorata}
                                onChange={(value) => set({ prorata: value })}
                            />
                        </div>
                        {accountField("asset_account_id")}
                        {accountField("depreciation_account_id")}
                        {accountField("expense_account_id")}
                        <div className="space-y-1">
                            <Label htmlFor="journal">
                                {t("assets.journal")}
                            </Label>
                            <OptionSelect
                                id="journal"
                                options={journals}
                                value={input.journal_id ?? ""}
                                onChange={(value) =>
                                    set({
                                        journal_id: value === "" ? null : value,
                                    })
                                }
                            />
                        </div>
                        <div className="space-y-1 md:col-span-2">
                            <Label htmlFor="note">{t("assets.note")}</Label>
                            <Textarea
                                id="note"
                                value={input.note}
                                disabled={!editable}
                                onChange={(e) => set({ note: e.target.value })}
                            />
                        </div>
                    </div>
                    {record !== null ? (
                        <p className="text-sm">
                            {t("assets.summary", {
                                depreciated: formatMoney(record.depreciated),
                                book: formatMoney(record.book_value),
                                end: formatDate(record.end_date),
                            })}
                        </p>
                    ) : null}
                    {record?.purchase_invoice_id ? (
                        <Link
                            className="text-sm underline"
                            to={`/bejovo-szamla/reszletek/${record.purchase_invoice_id}`}
                        >
                            {t("assets.purchase_invoice")}
                        </Link>
                    ) : null}
                </CardContent>
            </Card>

            {record !== null && record.lines.length > 0 ? (
                <Card>
                    <CardHeader>
                        <CardTitle>{t("assets.board_title")}</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>
                                        {t("assets.period_label")}
                                    </TableHead>
                                    <TableHead>{t("assets.date")}</TableHead>
                                    <TableHead className="text-right">
                                        {t("assets.depreciation")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("assets.cumulative")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("assets.book_value")}
                                    </TableHead>
                                    <TableHead>{t("assets.entry")}</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {record.lines.map((line) => (
                                    <TableRow key={line.line_no}>
                                        <TableCell>
                                            {formatDate(line.period_start)}
                                        </TableCell>
                                        <TableCell>
                                            {formatDate(line.line_date)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(line.amount)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(line.cumulative)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {formatMoney(line.book_value)}
                                        </TableCell>
                                        <TableCell>
                                            {line.entry_id ? (
                                                <Link
                                                    className="underline"
                                                    to={`/konyveles/reszletek/${line.entry_id}`}
                                                >
                                                    {line.entry_number ??
                                                        t("assets.posted_line")}
                                                </Link>
                                            ) : null}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    </CardContent>
                </Card>
            ) : null}

            {record !== null && record.modifications.length > 0 ? (
                <Card>
                    <CardHeader>
                        <CardTitle>{t("assets.history_title")}</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>{t("assets.date")}</TableHead>
                                    <TableHead>{t("assets.change")}</TableHead>
                                    <TableHead className="text-right">
                                        {t("assets.old_value")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("assets.new_value")}
                                    </TableHead>
                                    <TableHead>
                                        {t("assets.end_date")}
                                    </TableHead>
                                    <TableHead>{t("assets.note")}</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {record.modifications.map((m, index) => (
                                    <TableRow key={index}>
                                        <TableCell>
                                            {formatDate(m.modify_date)}
                                        </TableCell>
                                        <TableCell>
                                            {t(`assets.action.${m.kind}`, {
                                                defaultValue: m.kind,
                                            })}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {m.old_value
                                                ? formatMoney(m.old_value)
                                                : ""}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {m.new_value
                                                ? formatMoney(m.new_value)
                                                : ""}
                                        </TableCell>
                                        <TableCell>
                                            {formatDate(m.new_end_date)}
                                        </TableCell>
                                        <TableCell>{m.note}</TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    </CardContent>
                </Card>
            ) : null}
        </div>
    );
}
