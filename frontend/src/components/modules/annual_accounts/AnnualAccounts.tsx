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
import { AlertTriangle, Download, Info, Upload } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, FieldErrorV2, Input, Label } from "@/components/ui";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Checkbox } from "@/components/ui/checkbox";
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
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { OptionSelect } from "@/components/modules/accounting_shared/OptionSelect";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectFiscalYears } from "@/components/modules/fiscal_years/lib/slice";
import { saveBlob } from "@/components/modules/vat_returns/lib/helpers";
import Company from "./Company";
import { cellKey, splitValues } from "./lib/helpers";
import type {
    AccountCell,
    AccountTable,
    AnnualAccount,
    FieldErrors,
} from "./lib/schemas";
import { filePath } from "./lib/service";
import {
    downloadFile,
    getAccount,
    removePreviousFiling,
    saveAccount,
    uploadPreviousFiling,
} from "./lib/slice";
import { Can } from "@/components/modules/access/Can";

const MODELS = ["m87-f", "m81-f", "m07-f", "m01-f"] as const;
const PARTS = [
    "balance_sheet",
    "income_statement",
    "allocation",
    "notes",
    "social",
] as const;

/** The rubrics typed in, keyed `current.CODE` / `previous.CODE`. */
function typedValues(account: AnnualAccount): Record<string, string> {
    const values: Record<string, string> = {};
    for (const table of account.tables) {
        for (const row of table.rows) {
            for (const cell of row.cells) {
                // Values from last year's filing or annual account stay
                // theirs until typed over.
                if (cell.editable && cell.source === "manual") {
                    values[cellKey(cell.period, cell.code)] = cell.value ?? "";
                }
            }
        }
    }
    return values;
}

/** The keys of the cells that can be typed in. */
function editableKeys(account: AnnualAccount): Set<string> {
    const keys = new Set<string>();
    for (const table of account.tables) {
        for (const row of table.rows) {
            for (const cell of row.cells) {
                if (cell.editable) keys.add(cellKey(cell.period, cell.code));
            }
        }
    }
    return keys;
}

/** Fields of the form other than the cells. */
const FORM_FIELDS = new Set([
    "fiscal_year_id",
    "model",
    "meeting_date",
    "previous_start",
    "previous_end",
]);

function shown(cell: AccountCell): string {
    if (cell.value === null || cell.value === undefined) return "";
    return cell.kind === "amount" ? formatAmount(cell.value) : cell.value;
}

function AccountTableView({
    table,
    values,
    errors,
    onChange,
}: {
    table: AccountTable;
    values: Record<string, string>;
    errors: FieldErrors | null;
    onChange: (key: string, value: string) => void;
}) {
    const { t } = useTranslation();
    return (
        <Table data-testid={`table-${table.section}-${table.id}`}>
            <TableHeader>
                <TableRow>
                    <TableHead>{table.title ?? ""}</TableHead>
                    <TableHead>{t("annual_accounts.code")}</TableHead>
                    {table.columns.map((column) => (
                        <TableHead key={column.id} className="text-right">
                            {column.label}
                        </TableHead>
                    ))}
                </TableRow>
            </TableHeader>
            <TableBody>
                {table.rows.map((row) => (
                    <TableRow key={row.id}>
                        <TableCell
                            style={{ paddingLeft: `${0.5 + row.depth}rem` }}
                            className={row.is_abstract ? "font-semibold" : ""}
                        >
                            {row.label}
                        </TableCell>
                        <TableCell className="font-mono text-xs">
                            {row.code ?? ""}
                        </TableCell>
                        {table.columns.map((column) => {
                            const cell = row.cells.find(
                                (c) => c.column === column.id,
                            );
                            if (!cell) return <TableCell key={column.id} />;
                            const key = cellKey(cell.period, cell.code);
                            const error = errors?.[key];
                            return (
                                <TableCell
                                    key={column.id}
                                    className="text-right"
                                    data-source={cell.source}
                                >
                                    {cell.editable ? (
                                        <>
                                            <Input
                                                aria-label={`${cell.code} ${column.label}`}
                                                className="ml-auto w-32 text-right"
                                                value={values[key] ?? ""}
                                                placeholder={
                                                    cell.source === "manual"
                                                        ? undefined
                                                        : shown(cell)
                                                }
                                                onChange={(e) =>
                                                    onChange(
                                                        key,
                                                        e.target.value,
                                                    )
                                                }
                                                aria-invalid={!!error}
                                            />
                                            <FieldErrorV2 error={error} />
                                        </>
                                    ) : (
                                        shown(cell)
                                    )}
                                </TableCell>
                            );
                        })}
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    );
}

/** The annual account of a fiscal year for the National Bank. */
export default function AnnualAccounts() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const fiscalYears = useSelectOptions(
        useCallback(() => dispatch(selectFiscalYears({})).unwrap(), [dispatch]),
    );
    const [chosenFiscalYear, setChosenFiscalYear] = React.useState("");
    const fiscalYearId =
        chosenFiscalYear !== ""
            ? chosenFiscalYear
            : (fiscalYears[0]?.value ?? "");
    const [account, setAccount] = React.useState<AnnualAccount | null>(null);
    // The model saved; the one chosen below may differ until saved.
    const [savedModel, setSavedModel] = React.useState("");
    const [model, setModel] = React.useState("");
    // The model the tables are shown in ("" = the saved one).
    const [viewModel, setViewModel] = React.useState("");
    const [meetingDate, setMeetingDate] = React.useState("");
    const [noEmployees, setNoEmployees] = React.useState(true);
    const [previousStart, setPreviousStart] = React.useState("");
    const [previousEnd, setPreviousEnd] = React.useState("");
    // `null`: not chosen, the default of the server applies.
    const [identical, setIdentical] = React.useState<boolean | null>(null);
    const [values, setValues] = React.useState<Record<string, string>>({});
    const [errors, setErrors] = React.useState<FieldErrors | null>(null);
    const [busy, setBusy] = React.useState(false);
    const [reload, setReload] = React.useState(0);
    // The next load keeps what was typed and not saved yet.
    const keepTyped = React.useRef(false);
    const fileInput = React.useRef<HTMLInputElement>(null);

    /** Shows an annual account; `keep`: keep what is typed and not saved. */
    const apply = (data: AnnualAccount, keep: boolean) => {
        setAccount(data);
        setErrors(null);
        if (keep) {
            const editable = editableKeys(data);
            setValues((typed) => {
                const merged = typedValues(data);
                for (const [key, value] of Object.entries(typed)) {
                    if (editable.has(key)) merged[key] = value;
                }
                return merged;
            });
            return;
        }
        setSavedModel(data.model);
        setModel(data.model);
        setMeetingDate(data.meeting_date ?? "");
        setNoEmployees(data.no_employees);
        setPreviousStart(
            data.previous_dates_editable ? (data.previous_start ?? "") : "",
        );
        setPreviousEnd(
            data.previous_dates_editable ? (data.previous_end ?? "") : "",
        );
        setIdentical(data.previous_identical_chosen ?? null);
        setValues(typedValues(data));
    };

    useEffect(() => {
        if (fiscalYearId === "") return;
        const request = dispatch(
            getAccount({
                fiscal_year_id: fiscalYearId,
                ...(viewModel === "" ? {} : { model: viewModel }),
            }),
        );
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        apply(data, keepTyped.current);
                        keepTyped.current = false;
                    },
                    onError: (message) =>
                        toast.add({ type: "error", title: message }),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, fiscalYearId, viewModel, reload]);

    /** Reads the annual account again, keeping what is typed. */
    const refresh = () => {
        keepTyped.current = true;
        setReload((n) => n + 1);
    };

    const chooseYear = (id: string) => {
        setViewModel("");
        setChosenFiscalYear(id);
    };

    const chooseModel = (code: string) => {
        setModel(code);
        keepTyped.current = true;
        setViewModel(code === savedModel ? "" : code);
    };

    const showError = (message: string) =>
        toast.add({ type: "error", title: message });

    const handleSave = async () => {
        setErrors(null);
        setBusy(true);
        // Only the cells of the model shown (the one chosen).
        const editable = data ? editableKeys(data) : new Set<string>();
        const typed = Object.fromEntries(
            Object.entries(values).filter(([key]) => editable.has(key)),
        );
        const result = await dispatch(
            saveAccount({
                input: {
                    fiscal_year_id: fiscalYearId,
                    model,
                    meeting_date: meetingDate,
                    no_employees: noEmployees,
                    ...splitValues(typed),
                    previous_start: previousStart,
                    previous_end: previousEnd,
                    previous_identical: identical,
                },
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setViewModel("");
                apply(data, false);
                toast.add({
                    type: "success",
                    title: t("annual_accounts.saved"),
                });
            },
            onFieldErrors: (fields) => {
                setErrors(fields);
                // Errors on cells that are not on the screen.
                const other = Object.keys(fields).filter(
                    (key) => !FORM_FIELDS.has(key) && !editable.has(key),
                );
                if (other.length > 0) {
                    showError(
                        t("annual_accounts.other_errors", {
                            fields: other.join(", "),
                        }),
                    );
                }
            },
            onError: showError,
        });
    };

    const handleUpload = async (file: File) => {
        setErrors(null);
        setBusy(true);
        const content = await file.text();
        // The filing is read in the saved model; before the first save,
        // in the model chosen (which is then saved with it).
        const filingModel = data?.saved ? savedModel : model;
        const result = await dispatch(
            uploadPreviousFiling({
                input: {
                    fiscal_year_id: fiscalYearId,
                    model: filingModel,
                    file_name: file.name,
                    content,
                },
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: () => {
                setSavedModel(filingModel);
                refresh();
            },
            onFieldErrors: setErrors,
            onError: showError,
        });
    };

    const handleRemove = async () => {
        const result = await dispatch(
            removePreviousFiling({ fiscal_year_id: fiscalYearId }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: refresh,
            onError: showError,
        });
    };

    const handleDownload = async (kind: "pdf" | "xbrl") => {
        const result = await dispatch(
            downloadFile({ path: filePath(kind, fiscalYearId) }),
        ).unwrap();
        const end = account?.fiscal_year.end_date ?? "";
        const name =
            kind === "pdf"
                ? `annual-account-${end}.pdf`
                : `${account?.company.enterprise_number ?? ""}-${end}-${savedModel}.xbrl`;
        handleApiResult(result, {
            onSuccess: (blob) => saveBlob(blob, name),
            onError: showError,
        });
    };

    // Never show the figures of another year under the one chosen.
    const data =
        account !== null && account.fiscal_year.id === fiscalYearId
            ? account
            : null;
    const errorCount =
        data?.checks.filter((c) => c.level === "error").length ?? 0;
    // Downloads and the upload follow the saved model.
    const modelChanged = data !== null && model !== savedModel;

    return (
        <div className="space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle>{t("annual_accounts.title")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-6">
                    <p className="text-sm text-muted-foreground">
                        {t("annual_accounts.hint")}
                    </p>
                    <div className="grid items-end gap-4 md:grid-cols-4">
                        <div className="grid gap-1">
                            <Label htmlFor="fiscal_year_id">
                                {t("fiscal_years.entity")}
                            </Label>
                            <OptionSelect
                                id="fiscal_year_id"
                                options={fiscalYears}
                                value={fiscalYearId}
                                onChange={chooseYear}
                                placeholder={t("reports.choose_fiscal_year")}
                            />
                        </div>
                        {data === null ? null : (
                            <>
                                <div className="grid gap-1">
                                    <Label htmlFor="model">
                                        {t("annual_accounts.model")}
                                    </Label>
                                    <OptionSelect
                                        id="model"
                                        options={MODELS.map((code) => ({
                                            value: code,
                                            title: t(
                                                `annual_accounts.models.${code}`,
                                            ),
                                        }))}
                                        value={model}
                                        onChange={chooseModel}
                                    />
                                    <FieldErrorV2 error={errors?.model} />
                                </div>
                                <div className="grid gap-1">
                                    <Label htmlFor="meeting_date">
                                        {t("annual_accounts.meeting_date")}
                                    </Label>
                                    <Input
                                        id="meeting_date"
                                        type="date"
                                        value={meetingDate}
                                        onChange={(e) =>
                                            setMeetingDate(e.target.value)
                                        }
                                        aria-invalid={!!errors?.meeting_date}
                                    />
                                    <FieldErrorV2
                                        error={errors?.meeting_date}
                                    />
                                </div>
                                <div className="flex items-center gap-2 pb-2">
                                    <Checkbox
                                        id="no_employees"
                                        checked={noEmployees}
                                        onCheckedChange={(checked) =>
                                            setNoEmployees(checked === true)
                                        }
                                    />
                                    <Label htmlFor="no_employees">
                                        {t("annual_accounts.no_employees")}
                                    </Label>
                                </div>
                            </>
                        )}
                    </div>
                    {data === null ? null : (
                        <>
                            {modelChanged ? (
                                <p className="text-sm text-amber-600">
                                    {t("annual_accounts.model_changed")}
                                </p>
                            ) : null}
                            <div className="flex flex-wrap gap-3">
                                <Can module="annual_accounts" action="update">
                                    <Button
                                        type="button"
                                        disabled={busy}
                                        onClick={() => void handleSave()}
                                    >
                                        {t("annual_accounts.save")}
                                    </Button>
                                </Can>
                                <Can module="annual_accounts" action="export">
                                    <Button
                                        type="button"
                                        variant="outline"
                                        onClick={() =>
                                            void handleDownload("pdf")
                                        }
                                    >
                                        {t("annual_accounts.download_pdf")}{" "}
                                        <Download />
                                    </Button>
                                </Can>
                                <Can module="annual_accounts" action="file">
                                    <Button
                                        type="button"
                                        variant="outline"
                                        disabled={
                                            errorCount > 0 ||
                                            !data.saved ||
                                            modelChanged
                                        }
                                        onClick={() =>
                                            void handleDownload("xbrl")
                                        }
                                    >
                                        {t("annual_accounts.download_xbrl")}{" "}
                                        <Download />
                                    </Button>
                                </Can>
                            </div>
                            {errorCount > 0 || !data.saved || modelChanged ? (
                                <p className="text-xs text-muted-foreground">
                                    {t("annual_accounts.xbrl_hint")}
                                </p>
                            ) : null}
                            {data.checks.length > 0 ? (
                                <div className="space-y-2" data-testid="checks">
                                    {data.checks.map((check) => (
                                        <Alert
                                            key={check.code + check.message}
                                            variant={
                                                check.level === "error"
                                                    ? "destructive"
                                                    : "default"
                                            }
                                            data-level={check.level}
                                        >
                                            {check.level === "error" ? (
                                                <AlertTriangle />
                                            ) : (
                                                <Info />
                                            )}
                                            <AlertDescription>
                                                {check.message}
                                            </AlertDescription>
                                        </Alert>
                                    ))}
                                </div>
                            ) : null}
                            {data.unmapped.length > 0 ? (
                                <div data-testid="unmapped">
                                    <p className="text-sm font-semibold">
                                        {t("annual_accounts.unmapped")}
                                    </p>
                                    <ul className="text-sm">
                                        {data.unmapped.map((a) => (
                                            <li key={a.code}>
                                                {a.code} {a.name}:{" "}
                                                {formatAmount(a.amount)}
                                            </li>
                                        ))}
                                    </ul>
                                </div>
                            ) : null}
                            <div
                                className="space-y-2 text-sm"
                                data-testid="previous"
                            >
                                <p className="font-semibold">
                                    {t("annual_accounts.previous_year")}
                                </p>
                                <p>
                                    {data.previous_source === "books" &&
                                    data.previous_year
                                        ? t("annual_accounts.previous_books", {
                                              name: data.previous_year.name,
                                          })
                                        : data.previous_source === "filing"
                                          ? t(
                                                "annual_accounts.previous_filing",
                                                {
                                                    name:
                                                        data.previous_filing_name ??
                                                        "",
                                                },
                                            )
                                          : t("annual_accounts.previous_none")}
                                </p>
                                {data.previous_source === "books" ? null : (
                                    <div className="flex flex-wrap gap-3">
                                        <input
                                            ref={fileInput}
                                            type="file"
                                            accept=".xbrl,.xml"
                                            className="hidden"
                                            data-testid="previous-file"
                                            onChange={(e) => {
                                                const file =
                                                    e.target.files?.[0];
                                                e.target.value = "";
                                                if (file)
                                                    void handleUpload(file);
                                            }}
                                        />
                                        <Can
                                            module="annual_accounts"
                                            action="update"
                                        >
                                            <Button
                                                type="button"
                                                variant="outline"
                                                disabled={
                                                    busy ||
                                                    (data.saved && modelChanged)
                                                }
                                                onClick={() =>
                                                    fileInput.current?.click()
                                                }
                                            >
                                                {t(
                                                    "annual_accounts.upload_filing",
                                                )}{" "}
                                                <Upload />
                                            </Button>
                                        </Can>
                                        {data.previous_filing_name ? (
                                            <Can
                                                module="annual_accounts"
                                                action="delete"
                                            >
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    onClick={() =>
                                                        void handleRemove()
                                                    }
                                                >
                                                    {t(
                                                        "annual_accounts.remove_filing",
                                                    )}
                                                </Button>
                                            </Can>
                                        ) : null}
                                    </div>
                                )}
                                {data.saved && modelChanged ? (
                                    <p className="text-xs text-muted-foreground">
                                        {t("annual_accounts.upload_save_first")}
                                    </p>
                                ) : null}
                                <FieldErrorV2 error={errors?.content} />
                                {data.previous_dates_editable ? (
                                    <div className="flex flex-wrap gap-3">
                                        <div className="grid gap-1">
                                            <Label htmlFor="previous_start">
                                                {t(
                                                    "annual_accounts.previous_start",
                                                )}
                                            </Label>
                                            <Input
                                                id="previous_start"
                                                type="date"
                                                value={previousStart}
                                                onChange={(e) =>
                                                    setPreviousStart(
                                                        e.target.value,
                                                    )
                                                }
                                                aria-invalid={
                                                    !!errors?.previous_start
                                                }
                                            />
                                            <FieldErrorV2
                                                error={errors?.previous_start}
                                            />
                                        </div>
                                        <div className="grid gap-1">
                                            <Label htmlFor="previous_end">
                                                {t(
                                                    "annual_accounts.previous_end",
                                                )}
                                            </Label>
                                            <Input
                                                id="previous_end"
                                                type="date"
                                                value={previousEnd}
                                                onChange={(e) =>
                                                    setPreviousEnd(
                                                        e.target.value,
                                                    )
                                                }
                                                aria-invalid={
                                                    !!errors?.previous_end
                                                }
                                            />
                                            <FieldErrorV2
                                                error={errors?.previous_end}
                                            />
                                        </div>
                                    </div>
                                ) : data.previous_start && data.previous_end ? (
                                    <p data-testid="previous-dates">
                                        {t("annual_accounts.previous_dates", {
                                            start: data.previous_start,
                                            end: data.previous_end,
                                        })}
                                    </p>
                                ) : null}
                                <div className="flex items-center gap-2">
                                    <Checkbox
                                        id="previous_identical"
                                        checked={
                                            identical ??
                                            data.previous_identical ??
                                            false
                                        }
                                        onCheckedChange={(checked) =>
                                            setIdentical(checked === true)
                                        }
                                    />
                                    <Label htmlFor="previous_identical">
                                        {t(
                                            "annual_accounts.previous_identical",
                                        )}
                                    </Label>
                                </div>
                            </div>
                        </>
                    )}
                </CardContent>
            </Card>
            {data === null
                ? null
                : PARTS.map((part) => {
                      // Ticked "no employees": no social balance, also
                      // before saving.
                      if (part === "social" && noEmployees) return null;
                      const tables = data.tables.filter(
                          (table) => table.part === part,
                      );
                      if (tables.length === 0) return null;
                      return (
                          <Card key={part}>
                              <CardHeader>
                                  <CardTitle>
                                      {t(`annual_accounts.parts.${part}`)}
                                  </CardTitle>
                              </CardHeader>
                              <CardContent className="space-y-6">
                                  {tables.map((table) => (
                                      <AccountTableView
                                          key={`${table.section}-${table.id}`}
                                          table={table}
                                          values={values}
                                          errors={errors}
                                          onChange={(key, value) =>
                                              setValues((v) => ({
                                                  ...v,
                                                  [key]: value,
                                              }))
                                          }
                                      />
                                  ))}
                              </CardContent>
                          </Card>
                      );
                  })}
            <Company onSaved={refresh} />
        </div>
    );
}
