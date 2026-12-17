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
import { TriangleAlert, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui";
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
import { formatDate } from "@/components/modules/accounting_shared/format";
import { PURCHASE_ROUTE } from "@/components/modules/purchases/lib/route";
import { DOCUMENT_ROUTE } from "@/components/modules/sales/document_helpers";
import type {
    Allocation,
    Statement,
    StatementLine,
    Suggestion,
} from "./lib/schemas";
import { BANK_ROUTE } from "./lib/route";
import { acceptSuggestion, get, post, remove, unallocate } from "./lib/slice";
import { MatchDialog } from "./MatchDialog";
import { StatementStatus } from "./StatementStatus";
import {
    formatStructuredReference,
    lineRest,
    statementNumber,
} from "./lib/helpers";
import { Can } from "@/components/modules/access/Can";

function allocationLink(allocation: Allocation): string | null {
    if (allocation.invoice_id)
        return `${DOCUMENT_ROUTE.invoice}/reszletek/${allocation.invoice_id}`;
    if (allocation.purchase_invoice_id)
        return `${PURCHASE_ROUTE}/reszletek/${allocation.purchase_invoice_id}`;
    return null;
}

/** Matched, partly matched or open. */
function LineState({ line }: { line: StatementLine }) {
    const { t } = useTranslation();
    const rest = lineRest(line);
    const allocated = (line.allocations ?? []).length > 0;
    if (rest === 0)
        return <Badge variant="default">{t("bank.line_matched")}</Badge>;
    if (allocated)
        return <Badge variant="secondary">{t("bank.line_partial")}</Badge>;
    return <Badge variant="outline">{t("bank.line_open")}</Badge>;
}

/** A bank statement with its lines, matching and posting. */
export default function View() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const navigate = useNavigate();
    const id = useParams()["id"];
    const [data, setData] = React.useState<Statement | null>(null);
    const [confirm, setConfirm] = React.useState(false);
    const [matching, setMatching] = React.useState<StatementLine | null>(null);

    const load = useCallback(async () => {
        if (typeof id !== "string") return;
        const result = await dispatch(get({ uuid: id })).unwrap();
        handleApiResult(result, { onSuccess: ({ data }) => setData(data) });
    }, [dispatch, id]);

    useEffect(() => {
        load().catch(() => undefined);
    }, [load]);

    if (data === null) return null;
    const draft = data.status === "draft";
    const lines = data.lines ?? [];
    const unmatched = lines.filter((line) => lineRest(line) !== 0).length;

    const handlePost = async () => {
        setConfirm(false);
        const result = await dispatch(
            post({ id: data.id, updated_at: data.updated_at ?? "" }),
        ).unwrap();
        if (result.kind === "success")
            toast.add({ type: "success", title: t("bank.posted") });
        // Errors (409 changed, 422 not possible) are shown by the thunk.
        if (result.kind !== "aborted") void load();
    };

    const handleDelete = async () => {
        const result = await dispatch(remove({ uuid: data.id })).unwrap();
        handleApiResult(result, {
            onSuccess: () => navigate(`${BANK_ROUTE}/lista`),
        });
    };

    const handleUnallocate = async (allocation: Allocation) => {
        const result = await dispatch(
            unallocate({ allocation_id: allocation.id }),
        ).unwrap();
        if (result.kind !== "aborted") void load();
    };

    const handleAccept = async (
        line: StatementLine,
        index: number,
        suggestion: Suggestion,
    ) => {
        const result = await dispatch(
            acceptSuggestion({ line_id: line.id, index, suggestion }),
        ).unwrap();
        if (result.kind !== "aborted") void load();
    };

    // An allocation can be undone while the statement is draft, or, after
    // posting, when it was matched afterwards (it has its own entry).
    const canUndo = (allocation: Allocation) =>
        draft || !!allocation.journal_entry_id;

    const info: [string, React.ReactNode][] = [
        [t("bank.number"), statementNumber(t, data)],
        [t("common.status"), <StatementStatus status={data.status} />],
        [t("bank.journal"), data.journal_code ?? ""],
        [
            t("bank.old_balance"),
            `${formatAmount(data.old_balance)} (${formatDate(data.old_balance_date)})`,
        ],
        [
            t("bank.new_balance"),
            `${formatAmount(data.new_balance)} (${formatDate(data.new_balance_date)})`,
        ],
    ];
    if (data.journal_entry_id)
        info.push([
            t("sales.journal_entry"),
            <Link
                className="underline font-mono"
                to={`/konyveles/reszletek/${data.journal_entry_id}`}
            >
                {data.journal_entry_display_number ?? t("common.details")}
            </Link>,
        ]);
    if (data.file_name) info.push([t("bank.file"), data.file_name]);

    return (
        <>
            {matching ? (
                <MatchDialog
                    line={matching}
                    onClose={() => setMatching(null)}
                    onDone={() => {
                        setMatching(null);
                        void load();
                    }}
                />
            ) : null}
            <AlertDialog open={confirm}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t("bank.post_confirm_title")}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {unmatched > 0
                                ? t("bank.post_confirm_unmatched", {
                                      count: unmatched,
                                  })
                                : t("bank.post_confirm_text")}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel onClick={() => setConfirm(false)}>
                            {t("common.cancel")}
                        </AlertDialogCancel>
                        <AlertDialogAction onClick={handlePost}>
                            {t("bank.post")}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
            <Card>
                <CardHeader>
                    <CardTitle>{t("breadcrumb.bank_statement.view")}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-6">
                    {data.previous_gap ? (
                        <p
                            className="flex items-center gap-2 text-sm text-amber-700 dark:text-amber-400"
                            data-testid="gap-warning"
                        >
                            <TriangleAlert className="size-4" />
                            {t("bank.gap_warning")}
                        </p>
                    ) : null}
                    <Table>
                        <TableBody>
                            {info.map(([label, value]) => (
                                <TableRow key={label}>
                                    <TableCell className="w-56">
                                        {label}
                                    </TableCell>
                                    <TableCell>{value}</TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("bank.date")}</TableHead>
                                <TableHead>{t("bank.counterparty")}</TableHead>
                                <TableHead>{t("bank.communication")}</TableHead>
                                <TableHead className="text-right">
                                    {t("bank.amount")}
                                </TableHead>
                                <TableHead>{t("bank.matching")}</TableHead>
                                <TableHead />
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {lines.map((line) => {
                                const rest = lineRest(line);
                                const suggestions = (
                                    line.suggestions ?? []
                                ).filter((suggestion) => !suggestion.auto);
                                return (
                                    <TableRow
                                        key={line.id}
                                        data-testid="statement-line"
                                        className="align-top"
                                    >
                                        <TableCell>
                                            {formatDate(line.entry_date)}
                                        </TableCell>
                                        <TableCell>
                                            {line.counterparty_name ?? ""}
                                            {line.counterparty_iban ? (
                                                <div className="font-mono text-xs text-muted-foreground">
                                                    {line.counterparty_iban}
                                                </div>
                                            ) : null}
                                        </TableCell>
                                        <TableCell className="max-w-72 whitespace-normal break-words">
                                            {line.structured_reference ? (
                                                <span className="font-mono">
                                                    {formatStructuredReference(
                                                        line.structured_reference,
                                                    )}
                                                </span>
                                            ) : (
                                                (line.communication ?? "")
                                            )}
                                        </TableCell>
                                        <TableCell
                                            className={
                                                line.amount.startsWith("-")
                                                    ? "text-right text-red-700 dark:text-red-400"
                                                    : "text-right"
                                            }
                                        >
                                            {formatAmount(line.amount)}
                                        </TableCell>
                                        <TableCell className="space-y-1">
                                            <LineState line={line} />
                                            {(line.allocations ?? []).map(
                                                (allocation) => {
                                                    const to =
                                                        allocationLink(
                                                            allocation,
                                                        );
                                                    const label =
                                                        allocation.document_display_number ??
                                                        allocation.account_label ??
                                                        "";
                                                    return (
                                                        <div
                                                            key={allocation.id}
                                                            className="flex items-center gap-2 text-sm"
                                                            data-testid="allocation"
                                                        >
                                                            {to ? (
                                                                <Link
                                                                    className="underline font-mono"
                                                                    to={to}
                                                                >
                                                                    {label}
                                                                </Link>
                                                            ) : (
                                                                <span>
                                                                    {label}
                                                                </span>
                                                            )}
                                                            <span>
                                                                {formatAmount(
                                                                    allocation.amount,
                                                                )}
                                                            </span>
                                                            {allocation.auto ? (
                                                                <Badge variant="outline">
                                                                    {t(
                                                                        "bank.auto",
                                                                    )}
                                                                </Badge>
                                                            ) : null}
                                                            {canUndo(
                                                                allocation,
                                                            ) ? (
                                                                <Can
                                                                    module="bank"
                                                                    action="update"
                                                                >
                                                                    <Button
                                                                        variant="ghost"
                                                                        size="icon"
                                                                        className="size-6"
                                                                        onClick={() => {
                                                                            void handleUnallocate(
                                                                                allocation,
                                                                            );
                                                                        }}
                                                                    >
                                                                        <X />
                                                                        <span className="sr-only">
                                                                            {t(
                                                                                "bank.unmatch",
                                                                            )}
                                                                        </span>
                                                                    </Button>
                                                                </Can>
                                                            ) : null}
                                                        </div>
                                                    );
                                                },
                                            )}
                                            {rest !== 0
                                                ? suggestions.map(
                                                      (suggestion) => {
                                                          const index = (
                                                              line.suggestions ??
                                                              []
                                                          ).indexOf(suggestion);
                                                          return (
                                                              <div
                                                                  key={index}
                                                                  className="flex items-center gap-2 text-sm text-muted-foreground"
                                                                  data-testid="suggestion"
                                                              >
                                                                  <span>
                                                                      {t(
                                                                          "bank.suggestion",
                                                                      )}
                                                                      :{" "}
                                                                      {suggestion.label ??
                                                                          ""}{" "}
                                                                      {formatAmount(
                                                                          suggestion.amount,
                                                                      )}
                                                                  </span>
                                                                  <Can
                                                                      module="bank"
                                                                      action="update"
                                                                  >
                                                                      <Button
                                                                          variant="link"
                                                                          className="h-auto p-0"
                                                                          onClick={() => {
                                                                              void handleAccept(
                                                                                  line,
                                                                                  index,
                                                                                  suggestion,
                                                                              );
                                                                          }}
                                                                      >
                                                                          {t(
                                                                              "bank.accept",
                                                                          )}
                                                                      </Button>
                                                                  </Can>
                                                              </div>
                                                          );
                                                      },
                                                  )
                                                : null}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {rest !== 0 ? (
                                                <Can
                                                    module="bank"
                                                    action="update"
                                                >
                                                    <Button
                                                        variant="outline"
                                                        size="sm"
                                                        onClick={() =>
                                                            setMatching(line)
                                                        }
                                                    >
                                                        {t("bank.match")}
                                                    </Button>
                                                </Can>
                                            ) : null}
                                        </TableCell>
                                    </TableRow>
                                );
                            })}
                        </TableBody>
                    </Table>
                    <div className="flex flex-wrap justify-end gap-3">
                        <Button variant="outline" onClick={() => navigate(-1)}>
                            {t("common.back")}
                        </Button>
                        {draft ? (
                            <>
                                <Can module="bank" action="delete">
                                    <Button
                                        variant="outline"
                                        onClick={handleDelete}
                                    >
                                        {t("common.delete")}
                                    </Button>
                                </Can>
                                <Can module="bank" action="post">
                                    <Button onClick={() => setConfirm(true)}>
                                        {t("bank.post")}
                                    </Button>
                                </Can>
                            </>
                        ) : null}
                    </div>
                </CardContent>
            </Card>
        </>
    );
}
