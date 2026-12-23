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

import React, { useCallback, useEffect, useMemo, useRef } from "react";
import { Link, useParams } from "react-router";
import { CircleX, Lock, Plus, Save, Trash, Upload, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, Input, Label } from "@/components/ui";
import { Alert, AlertDescription } from "@/components/ui/alert";
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Badge } from "@/components/ui/badge";
import { ButtonGroup } from "@/components/ui/button-group";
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
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { apiToCents, formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { formatDate } from "@/components/modules/accounting_shared/format";
import { OptionCombobox } from "@/components/modules/accounting_shared/OptionCombobox";
import { useSelectOptions } from "@/components/modules/accounting_shared/use_select_options";
import { select_list as selectAccounts } from "@/components/modules/accounts/lib/slice";
import { select_list as selectContacts } from "@/components/modules/customers/lib/slice";
import { entryRoute } from "@/components/modules/year_end/lib/route";
import {
    codeOfTitle,
    isBalanceSheetCode,
    emptyLine,
    type LineForm,
    lineProblems,
    linesToApi,
    isBlank,
    toLineForm,
    totals,
} from "./lib/lines";
import type {
    ImportError,
    OpeningBalance as Balance,
    OpeningErrors,
} from "./lib/schemas";
import { get, importCsv, post, remove, save } from "./lib/slice";
import type { CsvOptions } from "./lib/service";

const SELECT =
    "border-input bg-transparent h-9 rounded-md border px-3 text-sm shadow-xs";
import { Can } from "@/components/modules/access/Can";

type Confirm = "post" | "delete" | null;

/** The opening balance of the first fiscal year, typed in or from a CSV file. */
export default function OpeningBalance() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const id = useParams()["id"];
    const fileInput = useRef<HTMLInputElement>(null);
    const [data, setData] = React.useState<Balance | null>(null);
    const [lines, setLines] = React.useState<LineForm[]>([]);
    const [importErrors, setImportErrors] = React.useState<ImportError[]>([]);
    /** The last file read and how it was read, to read it again otherwise. */
    const [csv, setCsv] = React.useState<{
        file: File;
        separator: string;
        header: boolean;
    } | null>(null);
    const [dirty, setDirty] = React.useState(false);
    const [confirm, setConfirm] = React.useState<Confirm>(null);
    const [busy, setBusy] = React.useState(false);
    /** Server errors per line, by the key of the line on the screen. */
    const [lineErrors, setLineErrors] = React.useState<
        Record<string, string[]>
    >({});

    const accounts = useSelectOptions(
        useCallback(() => dispatch(selectAccounts({})).unwrap(), [dispatch]),
    );
    const contacts = useSelectOptions(
        useCallback(() => dispatch(selectContacts({})).unwrap(), [dispatch]),
    );
    // Only balance sheet accounts can be chosen.
    const balanceAccounts = useMemo(
        () =>
            accounts.filter((option) =>
                isBalanceSheetCode(codeOfTitle(option.title)),
            ),
        [accounts],
    );
    const accountTitles = useMemo(
        () => new Map(accounts.map((option) => [option.value, option.title])),
        [accounts],
    );
    const accountByCode = useMemo(
        () =>
            new Map(
                accounts.map((option) => [
                    codeOfTitle(option.title),
                    option.value,
                ]),
            ),
        [accounts],
    );

    const load = useCallback(async () => {
        if (typeof id !== "string") return;
        const result = await dispatch(get({ fiscal_year_id: id })).unwrap();
        handleApiResult(result, {
            onSuccess: ({ data }) => {
                setData(data);
                const loaded = (data.lines ?? []).map(toLineForm);
                setLines(loaded.length > 0 ? loaded : [emptyLine()]);
                setDirty(false);
            },
        });
    }, [dispatch, id]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    if (data === null || typeof id !== "string") return null;

    const posted = data.status === "posted";
    const allowed = data.allowed !== false;
    const editable = allowed && !posted;
    const sum = totals(lines);
    const filled = lines.filter((line) => !isBlank(line));
    const problems = filled.map(lineProblems);
    const hasProblems = problems.some((list) => list.length > 0);

    const update = (key: string, patch: Partial<LineForm>) => {
        setLines((previous) =>
            previous.map((line) =>
                line.key === key ? { ...line, ...patch } : line,
            ),
        );
        setDirty(true);
    };

    const setAccount = (key: string, accountId: string) =>
        update(key, {
            account_id: accountId,
            account_code: codeOfTitle(accountTitles.get(accountId) ?? ""),
        });

    const handleSave = async () => {
        setBusy(true);
        const sent = lines.filter((line) => !isBlank(line));
        const result = await dispatch(
            save({
                fiscal_year_id: id,
                updated_at: data.updated_at ?? "",
                lines: linesToApi(lines),
            }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: () => {
                setLineErrors({});
                toast.add({ type: "success", title: t("common.saved") });
                load().catch(() => undefined);
            },
            onFieldErrors: (errors: OpeningErrors) => {
                const byKey: Record<string, string[]> = {};
                for (const [index, fields] of Object.entries(
                    errors.lines ?? {},
                )) {
                    const line = sent[Number(index)];
                    if (!line) continue;
                    byKey[line.key] = Object.values(fields).filter(
                        (message): message is string => !!message,
                    );
                }
                setLineErrors(byKey);
            },
        });
    };

    const handlePost = async () => {
        setConfirm(null);
        setBusy(true);
        const result = await dispatch(
            post({ fiscal_year_id: id, updated_at: data.updated_at ?? "" }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({
                    type: "success",
                    title: t("opening_balance.posted_message"),
                });
                load().catch(() => undefined);
            },
        });
    };

    const handleDelete = async () => {
        setConfirm(null);
        setBusy(true);
        const result = await dispatch(remove({ fiscal_year_id: id })).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: () => {
                toast.add({
                    type: "success",
                    title: t("opening_balance.deleted_message"),
                });
                setImportErrors([]);
                load().catch(() => undefined);
            },
        });
    };

    const handleImport = async (file: File, options?: CsvOptions) => {
        setBusy(true);
        const result = await dispatch(
            importCsv({ fiscal_year_id: id, file, options }),
        ).unwrap();
        setBusy(false);
        handleApiResult(result, {
            onSuccess: ({ data: imported }) => {
                const read = imported.lines.map((line) => {
                    const form = toLineForm(line);
                    if (form.account_id === "" && form.account_code !== "")
                        form.account_id =
                            accountByCode.get(form.account_code) ?? "";
                    return form;
                });
                setLines(read.length > 0 ? read : [emptyLine()]);
                setImportErrors(imported.errors ?? []);
                setCsv({
                    file,
                    separator:
                        imported.separator === "\t"
                            ? "tab"
                            : (imported.separator ?? ";"),
                    header: imported.header ?? false,
                });
                setDirty(true);
                toast.add({
                    type: "success",
                    title: t("opening_balance.imported_message", {
                        count: read.length,
                    }),
                });
            },
        });
    };

    const amountText = (value: string) =>
        apiToCents(value) === 0 ? "" : formatAmount(value);

    return (
        <>
            <AlertDialog open={confirm !== null}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {confirm === "post"
                                ? t("opening_balance.post_confirm_title")
                                : t("opening_balance.delete_confirm_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {confirm === "post"
                                ? t("opening_balance.post_confirm_text")
                                : t("opening_balance.delete_confirm_text")}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setConfirm(null)}>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction
                            onClick={
                                confirm === "post" ? handlePost : handleDelete
                            }
                        >
                            {confirm === "post"
                                ? t("opening_balance.post")
                                : t("common.delete")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <Card>
                <CardHeader>
                    <CardTitle>{t("opening_balance.title")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex items-center gap-2">
                        <span>{t("common.status")}:</span>
                        <Badge variant={posted ? "default" : "secondary"}>
                            {posted
                                ? t("opening_balance.status_posted")
                                : data.status === "draft"
                                  ? t("opening_balance.status_draft")
                                  : t("opening_balance.status_none")}
                        </Badge>
                        {posted && data.entry_id ? (
                            <Link
                                className="underline"
                                to={entryRoute(data.entry_id)}
                            >
                                {data.entry_display_number ??
                                    t("opening_balance.entry")}
                            </Link>
                        ) : null}
                    </div>

                    {!allowed ? (
                        <Alert data-testid="opening-not-allowed">
                            <Lock />
                            <AlertDescription>
                                {data.reason ??
                                    t("opening_balance.not_allowed")}
                            </AlertDescription>
                        </Alert>
                    ) : null}

                    {editable ? (
                        <>
                            <p className="text-sm text-muted-foreground">
                                {t("opening_balance.hint")}
                            </p>
                            <ButtonGroup orientation="responsive">
                                <Can module="opening_balances" action="create">
                                    <Button
                                        variant="outline"
                                        disabled={busy}
                                        onClick={() =>
                                            fileInput.current?.click()
                                        }
                                    >
                                        {t("opening_balance.import")} <Upload />
                                    </Button>
                                </Can>
                                <Button
                                    variant="outline"
                                    disabled={busy}
                                    onClick={() => {
                                        setLines((previous) => [
                                            ...previous,
                                            emptyLine(),
                                        ]);
                                    }}
                                >
                                    {t("opening_balance.add_line")} <Plus />
                                </Button>
                            </ButtonGroup>
                            <input
                                ref={fileInput}
                                type="file"
                                accept=".csv,text/csv"
                                className="hidden"
                                data-testid="opening-csv"
                                onChange={(e) => {
                                    const file = e.target.files?.[0];
                                    e.target.value = "";
                                    if (file)
                                        handleImport(file).catch(
                                            () => undefined,
                                        );
                                }}
                            />
                            <p className="text-xs text-muted-foreground">
                                {t("opening_balance.csv_columns")}
                            </p>
                            {csv ? (
                                <div
                                    className="flex flex-wrap items-center gap-4 text-sm"
                                    data-testid="csv-options"
                                >
                                    <span className="text-muted-foreground">
                                        {t("opening_balance.csv_read_as")}
                                    </span>
                                    <Label className="gap-2">
                                        {t("opening_balance.csv_separator")}
                                        <select
                                            className={SELECT}
                                            value={csv.separator}
                                            disabled={busy}
                                            onChange={(e) => {
                                                handleImport(csv.file, {
                                                    separator: e.target.value,
                                                    header: csv.header,
                                                }).catch(() => undefined);
                                            }}
                                        >
                                            <option value=";">
                                                {t(
                                                    "opening_balance.csv_semicolon",
                                                )}
                                            </option>
                                            <option value=",">
                                                {t("opening_balance.csv_comma")}
                                            </option>
                                            <option value="tab">
                                                {t("opening_balance.csv_tab")}
                                            </option>
                                        </select>
                                    </Label>
                                    <Label className="gap-2">
                                        <input
                                            type="checkbox"
                                            checked={csv.header}
                                            disabled={busy}
                                            onChange={(e) => {
                                                handleImport(csv.file, {
                                                    separator: csv.separator,
                                                    header: e.target.checked,
                                                }).catch(() => undefined);
                                            }}
                                        />
                                        {t("opening_balance.csv_header")}
                                    </Label>
                                </div>
                            ) : null}
                        </>
                    ) : null}

                    {importErrors.length > 0 ? (
                        <Alert
                            variant="destructive"
                            data-testid="import-errors"
                        >
                            <CircleX />
                            <AlertDescription>
                                <p>{t("opening_balance.import_errors")}</p>
                                <ul>
                                    {importErrors.map((error) => (
                                        <li
                                            key={`${error.line}-${error.message}`}
                                        >
                                            {t("opening_balance.line_number", {
                                                line: error.line,
                                            })}
                                            : {error.message}
                                        </li>
                                    ))}
                                </ul>
                            </AlertDescription>
                        </Alert>
                    ) : null}

                    {/* The wide table scrolls inside the card: `contain` keeps
                        its width out of the page layout. */}
                    <div
                        className="w-full overflow-x-auto [contain:inline-size]"
                        data-testid="lines-scroll"
                    >
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead className="min-w-56">
                                        {t("opening_balance.account")}
                                    </TableHead>
                                    <TableHead className="min-w-48">
                                        {t("opening_balance.contact")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("opening_balance.debit")}
                                    </TableHead>
                                    <TableHead className="text-right">
                                        {t("opening_balance.credit")}
                                    </TableHead>
                                    <TableHead>
                                        {t("opening_balance.document_number")}
                                    </TableHead>
                                    <TableHead>
                                        {t("opening_balance.document_date")}
                                    </TableHead>
                                    <TableHead>
                                        {t("opening_balance.due_date")}
                                    </TableHead>
                                    <TableHead>
                                        {t("opening_balance.payment_reference")}
                                    </TableHead>
                                    {editable ? <TableHead /> : null}
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {editable
                                    ? lines.map((line, index) => {
                                          const lineNo = index + 1;
                                          const issues = isBlank(line)
                                              ? []
                                              : lineProblems(line);
                                          return (
                                              <TableRow
                                                  key={line.key}
                                                  data-invalid={
                                                      issues.length > 0
                                                  }
                                              >
                                                  <TableCell>
                                                      <OptionCombobox
                                                          id={`account-${line.key}`}
                                                          aria-label={t(
                                                              "opening_balance.account_of_line",
                                                              { line: lineNo },
                                                          )}
                                                          options={
                                                              balanceAccounts
                                                          }
                                                          value={
                                                              line.account_id
                                                          }
                                                          onChange={(value) =>
                                                              setAccount(
                                                                  line.key,
                                                                  value,
                                                              )
                                                          }
                                                          placeholder={
                                                              line.account_code ||
                                                              t(
                                                                  "invoicing_settings.choose_account",
                                                              )
                                                          }
                                                      />
                                                      {(
                                                          lineErrors[
                                                              line.key
                                                          ] ?? []
                                                      ).length > 0 ? (
                                                          <p className="text-xs text-destructive mt-1">
                                                              {lineErrors[
                                                                  line.key
                                                              ]?.join(" ")}
                                                          </p>
                                                      ) : null}
                                                      {issues.length > 0 &&
                                                      dirty ? (
                                                          <p className="text-xs text-destructive mt-1">
                                                              {issues
                                                                  .map((key) =>
                                                                      t(
                                                                          key as "opening_balance.problem_account",
                                                                      ),
                                                                  )
                                                                  .join(" ")}
                                                          </p>
                                                      ) : null}
                                                  </TableCell>
                                                  <TableCell>
                                                      <OptionCombobox
                                                          id={`contact-${line.key}`}
                                                          aria-label={t(
                                                              "opening_balance.contact_of_line",
                                                              { line: lineNo },
                                                          )}
                                                          options={contacts}
                                                          value={
                                                              line.contact_id
                                                          }
                                                          onChange={(value) =>
                                                              update(line.key, {
                                                                  contact_id:
                                                                      value,
                                                              })
                                                          }
                                                          placeholder={t(
                                                              "opening_balance.no_contact",
                                                          )}
                                                      />
                                                  </TableCell>
                                                  <TableCell>
                                                      <Input
                                                          aria-label={t(
                                                              "opening_balance.debit_of_line",
                                                              { line: lineNo },
                                                          )}
                                                          inputMode="decimal"
                                                          className="text-right w-28"
                                                          value={line.debit}
                                                          onChange={(e) =>
                                                              update(line.key, {
                                                                  debit: e
                                                                      .target
                                                                      .value,
                                                              })
                                                          }
                                                      />
                                                  </TableCell>
                                                  <TableCell>
                                                      <Input
                                                          aria-label={t(
                                                              "opening_balance.credit_of_line",
                                                              { line: lineNo },
                                                          )}
                                                          inputMode="decimal"
                                                          className="text-right w-28"
                                                          value={line.credit}
                                                          onChange={(e) =>
                                                              update(line.key, {
                                                                  credit: e
                                                                      .target
                                                                      .value,
                                                              })
                                                          }
                                                      />
                                                  </TableCell>
                                                  <TableCell>
                                                      <Input
                                                          aria-label={t(
                                                              "opening_balance.document_number",
                                                          )}
                                                          className="w-32"
                                                          value={
                                                              line.document_number
                                                          }
                                                          onChange={(e) =>
                                                              update(line.key, {
                                                                  document_number:
                                                                      e.target
                                                                          .value,
                                                              })
                                                          }
                                                      />
                                                  </TableCell>
                                                  <TableCell>
                                                      <Input
                                                          type="date"
                                                          aria-label={t(
                                                              "opening_balance.document_date",
                                                          )}
                                                          value={
                                                              line.document_date
                                                          }
                                                          onChange={(e) =>
                                                              update(line.key, {
                                                                  document_date:
                                                                      e.target
                                                                          .value,
                                                              })
                                                          }
                                                      />
                                                  </TableCell>
                                                  <TableCell>
                                                      <Input
                                                          type="date"
                                                          aria-label={t(
                                                              "opening_balance.due_date",
                                                          )}
                                                          value={line.due_date}
                                                          onChange={(e) =>
                                                              update(line.key, {
                                                                  due_date:
                                                                      e.target
                                                                          .value,
                                                              })
                                                          }
                                                      />
                                                  </TableCell>
                                                  <TableCell>
                                                      <Input
                                                          aria-label={t(
                                                              "opening_balance.payment_reference",
                                                          )}
                                                          className="w-44"
                                                          value={
                                                              line.payment_reference
                                                          }
                                                          onChange={(e) =>
                                                              update(line.key, {
                                                                  payment_reference:
                                                                      e.target
                                                                          .value,
                                                              })
                                                          }
                                                      />
                                                  </TableCell>
                                                  <TableCell>
                                                      <Button
                                                          variant="ghost"
                                                          className="h-8 w-8 p-0"
                                                          aria-label={t(
                                                              "opening_balance.remove_line",
                                                              { line: lineNo },
                                                          )}
                                                          onClick={() => {
                                                              setLines(
                                                                  (previous) =>
                                                                      previous.filter(
                                                                          (
                                                                              item,
                                                                          ) =>
                                                                              item.key !==
                                                                              line.key,
                                                                      ),
                                                              );
                                                              setDirty(true);
                                                          }}
                                                      >
                                                          <X />
                                                      </Button>
                                                  </TableCell>
                                              </TableRow>
                                          );
                                      })
                                    : (data.lines ?? []).map((line, index) => (
                                          <TableRow key={line.id ?? index}>
                                              <TableCell>
                                                  <span className="font-mono">
                                                      {line.account_code}
                                                  </span>{" "}
                                                  {line.account_name ?? ""}
                                              </TableCell>
                                              <TableCell>
                                                  {line.contact_name ?? ""}
                                              </TableCell>
                                              <TableCell className="text-right tabular-nums">
                                                  {amountText(line.debit)}
                                              </TableCell>
                                              <TableCell className="text-right tabular-nums">
                                                  {amountText(line.credit)}
                                              </TableCell>
                                              <TableCell>
                                                  {line.document_number ?? ""}
                                              </TableCell>
                                              <TableCell>
                                                  {formatDate(
                                                      line.document_date,
                                                  )}
                                              </TableCell>
                                              <TableCell>
                                                  {formatDate(line.due_date)}
                                              </TableCell>
                                              <TableCell>
                                                  {line.payment_reference ?? ""}
                                              </TableCell>
                                          </TableRow>
                                      ))}
                            </TableBody>
                            <TableFooter>
                                <TableRow>
                                    <TableCell colSpan={2}>
                                        {t("opening_balance.total")}
                                    </TableCell>
                                    <TableCell
                                        className="text-right tabular-nums"
                                        data-testid="total-debit"
                                    >
                                        {formatAmount(
                                            editable
                                                ? sum.debit
                                                : data.total_debit,
                                        )}
                                    </TableCell>
                                    <TableCell
                                        className="text-right tabular-nums"
                                        data-testid="total-credit"
                                    >
                                        {formatAmount(
                                            editable
                                                ? sum.credit
                                                : data.total_credit,
                                        )}
                                    </TableCell>
                                    <TableCell colSpan={editable ? 5 : 4} />
                                </TableRow>
                            </TableFooter>
                        </Table>
                    </div>

                    {editable && sum.difference !== 0 ? (
                        <p
                            className="text-sm text-destructive"
                            data-testid="difference"
                        >
                            {t("opening_balance.difference", {
                                amount: formatAmount(Math.abs(sum.difference)),
                                side:
                                    sum.difference > 0
                                        ? t("opening_balance.debit")
                                        : t("opening_balance.credit"),
                            })}
                        </p>
                    ) : null}

                    {editable ? (
                        <div className="flex flex-wrap justify-end gap-2">
                            {data.status === "draft" ? (
                                <Can module="opening_balances" action="delete">
                                    <Button
                                        variant="outline"
                                        disabled={busy}
                                        onClick={() => setConfirm("delete")}
                                    >
                                        {t("common.delete")} <Trash />
                                    </Button>
                                </Can>
                            ) : null}
                            <Can module="opening_balances" action="update">
                                <Button
                                    variant="outline"
                                    disabled={busy || hasProblems}
                                    onClick={() =>
                                        handleSave().catch(() => undefined)
                                    }
                                >
                                    {t("opening_balance.save")} <Save />
                                </Button>
                            </Can>
                            <Can module="opening_balances" action="post">
                                <Button
                                    style={{ color: "green" }}
                                    variant="outline"
                                    disabled={
                                        busy ||
                                        dirty ||
                                        data.status !== "draft" ||
                                        sum.difference !== 0 ||
                                        filled.length === 0
                                    }
                                    title={
                                        dirty
                                            ? t("opening_balance.save_first")
                                            : undefined
                                    }
                                    onClick={() => setConfirm("post")}
                                >
                                    {t("opening_balance.post")}{" "}
                                    <Lock color="green" />
                                </Button>
                            </Can>
                        </div>
                    ) : null}
                </CardContent>
            </Card>
        </>
    );
}
