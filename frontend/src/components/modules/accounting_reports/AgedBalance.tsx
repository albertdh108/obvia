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

import React, { useEffect } from "react";
import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { AlertTriangle, ChevronDown, ChevronRight } from "lucide-react";
import { Button, Input } from "@/components/ui";
import { Alert, AlertDescription } from "@/components/ui/alert";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table.tsx";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { formatAmount } from "@/lib/amount";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import {
    formatDate,
    today,
} from "@/components/modules/accounting_shared/format";
import { aged, sameTotals, type AgedReport, type Side } from "./lib/partner";
import { bucketLabels, exportReport, itemLabel } from "./lib/partner_helpers";

/**
 * Odoo's Aged Receivable / Aged Payable: the open items per partner on a
 * date, by days past the due date, with the items under each partner.
 */
export function AgedBalance({ side }: { side: Side }) {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canExport = useCan("accounting_reports", "export");
    const [asOf, setAsOf] = React.useState(today());
    const [applied, setApplied] = React.useState(today());
    const [report, setReport] = React.useState<AgedReport | null>(null);
    const [open, setOpen] = React.useState<Set<string>>(new Set());

    useEffect(() => {
        const request = dispatch(aged({ side, as_of: applied }));
        request
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setReport(data),
                }),
            )
            .catch(() => undefined);
        return () => request.abort();
    }, [dispatch, side, applied]);

    const labels = bucketLabels(t);
    const toggle = (key: string) =>
        setOpen((current) => {
            const next = new Set(current);
            if (next.has(key)) next.delete(key);
            else next.add(key);
            return next;
        });
    const query = { side, as_of: applied };

    return (
        <Card>
            <CardHeader className="flex flex-row items-center justify-between gap-2">
                <CardTitle>
                    {side === "receivable"
                        ? t("nav.aged_receivable")
                        : t("nav.aged_payable")}
                </CardTitle>
                {canExport ? (
                    <div className="flex gap-2">
                        <Button
                            variant="outline"
                            onClick={() =>
                                exportReport(dispatch, "aged", "csv", query)
                            }
                        >
                            CSV
                        </Button>
                        <Button
                            variant="outline"
                            onClick={() =>
                                exportReport(dispatch, "aged", "pdf", query)
                            }
                        >
                            PDF
                        </Button>
                    </div>
                ) : null}
            </CardHeader>
            <CardContent className="space-y-6">
                <FieldGroup className="grid items-end gap-4 md:grid-cols-3">
                    <Field>
                        <FieldLabel htmlFor="as_of">
                            {t("reports.as_of")}
                        </FieldLabel>
                        <Input
                            id="as_of"
                            type="date"
                            value={asOf}
                            onChange={(e) => setAsOf(e.target.value)}
                        />
                    </Field>
                    <Button
                        onClick={() => setApplied(asOf)}
                        disabled={asOf === ""}
                    >
                        {t("reports.show")}
                    </Button>
                </FieldGroup>
                {report !== null && !sameTotals(report) ? (
                    <Alert variant="destructive">
                        <AlertTriangle />
                        <AlertDescription>
                            {t("reports.ledger_differs", {
                                amount: formatAmount(report.ledger_total),
                            })}
                        </AlertDescription>
                    </Alert>
                ) : null}
                {report !== null && report.unexplained > 0 ? (
                    <Alert variant="destructive">
                        <AlertTriangle />
                        <AlertDescription>
                            {t("reports.unexplained", {
                                count: report.unexplained,
                            })}
                        </AlertDescription>
                    </Alert>
                ) : null}
                {report !== null && Number(report.other_total) !== 0 ? (
                    <p className="text-sm text-muted-foreground">
                        {t("reports.other_total", {
                            amount: formatAmount(report.other_total),
                        })}
                    </p>
                ) : null}
                {report !== null && report.partners.length === 0 ? (
                    <p className="text-muted-foreground">
                        {t("reports.no_open_items")}
                    </p>
                ) : null}
                {report !== null && report.partners.length > 0 ? (
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>{t("reports.partner")}</TableHead>
                                <TableHead>{t("reports.due_date")}</TableHead>
                                {labels.map((label) => (
                                    <TableHead
                                        key={label}
                                        className="text-right"
                                    >
                                        {label}
                                    </TableHead>
                                ))}
                                <TableHead className="text-right">
                                    {t("accounting.total")}
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {report.partners.map((partner) => {
                                const key = partner.customer_id ?? "none";
                                const expanded = open.has(key);
                                return (
                                    <React.Fragment key={key}>
                                        <TableRow className="font-medium">
                                            <TableCell>
                                                <button
                                                    type="button"
                                                    className="flex items-center gap-1"
                                                    aria-expanded={expanded}
                                                    onClick={() => toggle(key)}
                                                >
                                                    {expanded ? (
                                                        <ChevronDown className="size-4" />
                                                    ) : (
                                                        <ChevronRight className="size-4" />
                                                    )}
                                                    {partner.name}
                                                </button>
                                            </TableCell>
                                            <TableCell />
                                            {partner.buckets.map(
                                                (amount, index) => (
                                                    <TableCell
                                                        key={index}
                                                        className="text-right"
                                                    >
                                                        {Number(amount) === 0
                                                            ? ""
                                                            : formatAmount(
                                                                  amount,
                                                              )}
                                                    </TableCell>
                                                ),
                                            )}
                                            <TableCell className="text-right">
                                                {formatAmount(partner.total)}
                                            </TableCell>
                                        </TableRow>
                                        {expanded
                                            ? partner.items.map(
                                                  (item, index) => (
                                                      <TableRow
                                                          key={`${key}-${index}`}
                                                          className="text-sm text-muted-foreground"
                                                      >
                                                          <TableCell className="pl-8">
                                                              {item.kind ===
                                                                  "invoice" &&
                                                              item.id ? (
                                                                  <Link
                                                                      className="underline"
                                                                      to={`/szamla/reszletek/${item.id}`}
                                                                  >
                                                                      {itemLabel(
                                                                          item,
                                                                          t,
                                                                      )}
                                                                  </Link>
                                                              ) : item.kind ===
                                                                    "purchase_invoice" &&
                                                                item.id ? (
                                                                  <Link
                                                                      className="underline"
                                                                      to={`/bejovo-szamla/reszletek/${item.id}`}
                                                                  >
                                                                      {itemLabel(
                                                                          item,
                                                                          t,
                                                                      )}
                                                                  </Link>
                                                              ) : (
                                                                  itemLabel(
                                                                      item,
                                                                      t,
                                                                  )
                                                              )}
                                                          </TableCell>
                                                          <TableCell>
                                                              {formatDate(
                                                                  item.due_date,
                                                              )}
                                                          </TableCell>
                                                          {labels.map(
                                                              (
                                                                  label,
                                                                  bucket,
                                                              ) => (
                                                                  <TableCell
                                                                      key={
                                                                          label
                                                                      }
                                                                      className="text-right"
                                                                  >
                                                                      {bucket ===
                                                                      item.bucket
                                                                          ? formatAmount(
                                                                                item.amount,
                                                                            )
                                                                          : ""}
                                                                  </TableCell>
                                                              ),
                                                          )}
                                                          <TableCell className="text-right">
                                                              {formatAmount(
                                                                  item.amount,
                                                              )}
                                                          </TableCell>
                                                      </TableRow>
                                                  ),
                                              )
                                            : null}
                                    </React.Fragment>
                                );
                            })}
                        </TableBody>
                        <TableFooter>
                            <TableRow>
                                <TableCell colSpan={2}>
                                    {t("accounting.total")}
                                </TableCell>
                                {report.buckets.map((amount, index) => (
                                    <TableCell
                                        key={index}
                                        className="text-right"
                                    >
                                        {formatAmount(amount)}
                                    </TableCell>
                                ))}
                                <TableCell className="text-right">
                                    {formatAmount(report.total)}
                                </TableCell>
                            </TableRow>
                        </TableFooter>
                    </Table>
                ) : null}
            </CardContent>
        </Card>
    );
}

export function AgedReceivable() {
    return <AgedBalance side="receivable" />;
}

export function AgedPayable() {
    return <AgedBalance side="payable" />;
}
