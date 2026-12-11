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
        <Table data-testid={`table-${table.id}`}>
            <TableHeader>
                <TableRow>
                    <TableHead>{table.section}</TableHead>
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
    const [model, setModel] = React.useState("");
    const [meetingDate, setMeetingDate] = React.useState("");
    const [noEmployees, setNoEmployees] = React.useState(true);
    const [values, setValues] = React.useState<Record<string, string>>({});
    const [errors, setErrors] = React.useState<FieldErrors | null>(null);
    const [busy, setBusy] = React.useState(false);
    const [reload, setReload] = React.useState(0);
    const fileInput = React.useRef<HTMLInputElement>(null);

    const apply = (data: AnnualAccount) => {
        setAccount(data);
        setErrors(null);
        setModel(data.model);
        setMeetingDate(data.meeting_date ?? "");
        setNoEmployees(data.no_employees);
        setValues(typedValues(data));
    };

    useEffect(() => {
        if (fiscalYearId === "") return;
        const request = dispatch(getAccount({ fiscal_year_id: fiscalYearId }));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => apply(data),
                    onError: (message) =>
                        toast.add({ type: "error", title: message }),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, fiscalYearId, reload]);

    const showError = (message: string) =>
        toast.add({ type: "error", title: message });

    const handleSave = async () => {
        setErrors(null);
        setBusy(true);
        const result = await dispatch(
            saveAccount({
                input: {
                    fiscal_year_id: fiscalYearId,
                    model,
                    meeting_date: meetingDate,
                    no_employees: noEmployees,
                    ...splitValues(values),
                },
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                apply(data);
                toast.add({
                    type: "success",
                    title: t("annual_accounts.saved"),
                });
            },
            onFieldErrors: setErrors,
            onError: showError,
        });
    };

    const handleUpload = async (file: File) => {
        setErrors(null);
        setBusy(true);
        const content = await file.text();
        const result = await dispatch(
            uploadPreviousFiling({
                input: {
                    fiscal_year_id: fiscalYearId,
                    model,
                    file_name: file.name,
                    content,
                },
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data }) => apply(data),
            onFieldErrors: setErrors,
            onError: showError,
        });
    };

    const handleRemove = async () => {
        const result = await dispatch(
            removePreviousFiling({ fiscal_year_id: fiscalYearId }),
        ).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) => apply(data),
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
                : `${account?.company.enterprise_number ?? ""}-${end}-${account?.model ?? ""}.xbrl`;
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
                                onChange={setChosenFiscalYear}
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
                                        onChange={setModel}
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
                            {model !== data.model ? (
                                <p className="text-sm text-amber-600">
                                    {t("annual_accounts.model_changed")}
                                </p>
                            ) : null}
                            <div className="flex flex-wrap gap-3">
                                <Button
                                    type="button"
                                    disabled={busy}
                                    onClick={() => void handleSave()}
                                >
                                    {t("annual_accounts.save")}
                                </Button>
                                <Button
                                    type="button"
                                    variant="outline"
                                    onClick={() => void handleDownload("pdf")}
                                >
                                    {t("annual_accounts.download_pdf")}{" "}
                                    <Download />
                                </Button>
                                <Button
                                    type="button"
                                    variant="outline"
                                    disabled={errorCount > 0 || !data.saved}
                                    onClick={() => void handleDownload("xbrl")}
                                >
                                    {t("annual_accounts.download_xbrl")}{" "}
                                    <Download />
                                </Button>
                            </div>
                            {errorCount > 0 || !data.saved ? (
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
                                        <Button
                                            type="button"
                                            variant="outline"
                                            disabled={busy}
                                            onClick={() =>
                                                fileInput.current?.click()
                                            }
                                        >
                                            {t("annual_accounts.upload_filing")}{" "}
                                            <Upload />
                                        </Button>
                                        {data.previous_filing_name ? (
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
                                        ) : null}
                                    </div>
                                )}
                                <FieldErrorV2 error={errors?.content} />
                            </div>
                        </>
                    )}
                </CardContent>
            </Card>
            {data === null
                ? null
                : PARTS.map((part) => {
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
                                          key={table.id}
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
            <Company onSaved={() => setReload((n) => n + 1)} />
        </div>
    );
}
